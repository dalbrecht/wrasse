// SPDX-License-Identifier: MIT OR Apache-2.0
//! A crash-safe, file-backed [`QueueStore`].
//!
//! Layout under the queue directory:
//!
//! ```text
//! entries/{report_id}.json      one queue entry
//! blobs/{report_id}/{att_id}    one attachment's bytes
//! halted_until                  the queue-wide cooldown, when one is set
//! ```
//!
//! Every file is written to a `.tmp` sibling, flushed to disk and renamed into place, so a
//! crash leaves either the old file or the new one, never half of one. A new entry's
//! attachments are written before the entry itself: an entry that exists always has its bytes,
//! and a crash in between leaves only an orphaned blob directory, which [`FileQueueStore::open`]
//! removes along with any stray `.tmp` file.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use wrasse_core::queue::{QueueEntry, QueueStore, StoreError};

const ENTRIES: &str = "entries";
const BLOBS: &str = "blobs";
const HALTED_UNTIL: &str = "halted_until";
const TEMPORARY_SUFFIX: &str = ".tmp";
const ENTRY_SUFFIX: &str = ".json";

/// A [`QueueStore`] in one directory on the device's disk.
#[derive(Debug, Clone)]
pub struct FileQueueStore {
    root: PathBuf,
}

impl FileQueueStore {
    /// Opens the queue in `root`, creating it when absent, and removes what an interrupted
    /// write left behind: `.tmp` files and attachment directories with no entry.
    ///
    /// # Errors
    /// [`StoreError`] when the directory cannot be created or read.
    ///
    /// # Examples
    /// ```
    /// # let directory = tempfile::tempdir().unwrap();
    /// use wrasse_core::queue::QueueStore;
    /// use wrasse_runtime::FileQueueStore;
    ///
    /// let store = FileQueueStore::open(directory.path()).unwrap();
    /// assert!(store.entries().unwrap().is_empty());
    /// ```
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let store = Self { root: root.into() };
        for directory in [ENTRIES, BLOBS] {
            let path = store.root.join(directory);
            create_directory(&path)?;
            sync_directory(&path)?;
        }
        store.sweep()?;
        Ok(store)
    }

    /// The queue directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn sweep(&self) -> Result<(), StoreError> {
        for path in list(&self.root.join(ENTRIES))? {
            if has_suffix(&path, TEMPORARY_SUFFIX) {
                remove_file(&path)?;
            }
        }
        let halted = self.root.join(format!("{HALTED_UNTIL}{TEMPORARY_SUFFIX}"));
        remove_file(&halted)?;
        for directory in list(&self.root.join(BLOBS))? {
            let report_id = file_name(&directory);
            if !self.entry_path(&report_id).is_file() {
                remove_directory(&directory)?;
                continue;
            }
            for path in list(&directory)? {
                if has_suffix(&path, TEMPORARY_SUFFIX) {
                    remove_file(&path)?;
                }
            }
        }
        Ok(())
    }

    fn entry_path(&self, report_id: &str) -> PathBuf {
        self.root
            .join(ENTRIES)
            .join(format!("{report_id}{ENTRY_SUFFIX}"))
    }

    fn blob_directory(&self, report_id: &str) -> PathBuf {
        self.root.join(BLOBS).join(report_id)
    }
}

impl QueueStore for FileQueueStore {
    fn entries(&self) -> Result<Vec<QueueEntry>, StoreError> {
        let mut entries = Vec::new();
        for path in list(&self.root.join(ENTRIES))? {
            if !has_suffix(&path, ENTRY_SUFFIX) {
                continue;
            }
            let text = fs::read_to_string(&path).map_err(|error| io_error(&path, &error))?;
            let entry = serde_json::from_str(&text).map_err(|error| {
                StoreError(format!(
                    "{} is not a queue entry ({error}); delete the file to drop that report",
                    path.display()
                ))
            })?;
            entries.push(entry);
        }
        Ok(entries)
    }

    fn put(
        &mut self,
        entry: &QueueEntry,
        attachments: &[(String, Vec<u8>)],
    ) -> Result<(), StoreError> {
        let report_id = safe_name(entry.id())?;
        if !attachments.is_empty() {
            let directory = self.blob_directory(report_id);
            create_directory(&directory)?;
            // The new directory's name lives in `blobs`: flush that too, or a power cut could
            // keep the entry written below and lose the directory holding its bytes.
            sync_directory(&directory)?;
            for (attachment_id, bytes) in attachments {
                write_atomically(&directory.join(safe_name(attachment_id)?), bytes)?;
            }
        }
        let json = serde_json::to_vec(entry)
            .map_err(|error| StoreError(format!("could not encode entry {report_id}: {error}")))?;
        write_atomically(&self.entry_path(report_id), &json)
    }

    fn attachment(&self, report_id: &str, attachment_id: &str) -> Result<Vec<u8>, StoreError> {
        let path = self
            .blob_directory(safe_name(report_id)?)
            .join(safe_name(attachment_id)?);
        fs::read(&path).map_err(|error| io_error(&path, &error))
    }

    fn remove(&mut self, report_id: &str) -> Result<(), StoreError> {
        let report_id = safe_name(report_id)?;
        // The entry goes first, durably: a crash before the blobs go leaves an orphan that
        // open() sweeps, and never an entry whose bytes are gone.
        let entry = self.entry_path(report_id);
        remove_file(&entry)?;
        sync_directory(&entry)?;
        remove_directory(&self.blob_directory(report_id))
    }

    fn halted_until(&self) -> Result<Option<String>, StoreError> {
        let path = self.root.join(HALTED_UNTIL);
        match fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(io_error(&path, &error)),
        }
    }

    fn set_halted_until(&mut self, until: Option<&str>) -> Result<(), StoreError> {
        let path = self.root.join(HALTED_UNTIL);
        match until {
            Some(text) => write_atomically(&path, text.as_bytes()),
            None => remove_file(&path),
        }
    }
}

/// Accepts only names that are a single path component of letters, digits, `_` and `-`, so a
/// report or attachment id can never point outside the queue directory.
fn safe_name(name: &str) -> Result<&str, StoreError> {
    let is_safe = !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    if is_safe {
        Ok(name)
    } else {
        Err(StoreError(format!(
            "{name:?} is not a usable report or attachment id; only letters, digits, _ and - are allowed"
        )))
    }
}

fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(TEMPORARY_SUFFIX);
    let temporary = PathBuf::from(temporary);
    let mut file = fs::File::create(&temporary).map_err(|error| io_error(&temporary, &error))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| io_error(&temporary, &error))?;
    drop(file);
    fs::rename(&temporary, path).map_err(|error| io_error(path, &error))?;
    sync_directory(path)
}

/// Makes a new or renamed name durable on Unix by flushing the directory that holds it. Windows has no
/// directory handle to flush, and its rename is already journaled by NTFS.
///
/// A failure is returned, not swallowed: callers order their writes on this flush (an entry is
/// gone for good before its blobs are deleted, a blob directory exists before its entry), and
/// continuing past a failed flush would break that ordering across a power cut.
fn sync_directory(path: &Path) -> Result<(), StoreError> {
    #[cfg(unix)]
    if let Some(parent) = path.parent() {
        fs::File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|error| io_error(parent, &error))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn list(directory: &Path) -> Result<Vec<PathBuf>, StoreError> {
    let reader = fs::read_dir(directory).map_err(|error| io_error(directory, &error))?;
    let mut paths = Vec::new();
    for item in reader {
        paths.push(item.map_err(|error| io_error(directory, &error))?.path());
    }
    Ok(paths)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn has_suffix(path: &Path, suffix: &str) -> bool {
    file_name(path).ends_with(suffix)
}

fn create_directory(path: &Path) -> Result<(), StoreError> {
    fs::create_dir_all(path).map_err(|error| io_error(path, &error))
}

fn remove_file(path: &Path) -> Result<(), StoreError> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(io_error(path, &error)),
        _ => Ok(()),
    }
}

fn remove_directory(path: &Path) -> Result<(), StoreError> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(io_error(path, &error)),
        _ => Ok(()),
    }
}

fn io_error(path: &Path, error: &io::Error) -> StoreError {
    StoreError(format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn should_report_a_directory_flush_that_fails_instead_of_continuing() {
        let directory = tempfile::tempdir().unwrap();
        let missing = directory.path().join("gone");
        let error = sync_directory(&missing.join("entry.json")).unwrap_err();
        assert!(error.0.contains("gone"), "{error}");
    }
}
