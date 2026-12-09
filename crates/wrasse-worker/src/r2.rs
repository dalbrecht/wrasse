// SPDX-License-Identifier: MIT OR Apache-2.0
//! R2 as the blob store. The bucket is private; files are read only through the server.

use worker::{Bucket, HttpMetadata};
use wrasse_server::ports::{Blob, BlobStore, StoreError};

use crate::values::store_error;

/// R2 deletes at most this many keys per call.
const DELETE_BATCH: usize = 1000;

/// The `BLOBS` binding.
pub struct R2Blobs(pub Bucket);

fn failed(error: &worker::Error) -> StoreError {
    store_error("blob", error)
}

impl BlobStore for R2Blobs {
    async fn put(&self, key: &str, blob: Blob) -> Result<(), StoreError> {
        let metadata = HttpMetadata {
            content_type: Some(blob.mime),
            ..HttpMetadata::default()
        };
        self.0
            .put(key, blob.bytes)
            .http_metadata(metadata)
            .execute()
            .await
            .map(|_| ())
            .map_err(|error| failed(&error))
    }

    async fn get(&self, key: &str) -> Result<Option<Blob>, StoreError> {
        let object = self.0.get(key).execute().await;
        let Some(object) = object.map_err(|error| failed(&error))? else {
            return Ok(None);
        };
        let mime = object
            .http_metadata()
            .content_type
            .unwrap_or_else(|| "application/octet-stream".to_owned());
        let bytes = match object.body() {
            Some(body) => body.bytes().await.map_err(|error| failed(&error))?,
            None => Vec::new(),
        };
        Ok(Some(Blob { bytes, mime }))
    }

    async fn delete(&self, keys: &[String]) -> Result<(), StoreError> {
        for batch in keys.chunks(DELETE_BATCH) {
            let batch: Vec<&str> = batch.iter().map(String::as_str).collect();
            self.0
                .delete_multiple(batch)
                .await
                .map_err(|error| failed(&error))?;
        }
        Ok(())
    }
}
