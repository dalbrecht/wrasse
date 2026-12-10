// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading a request body without trusting its `Content-Length`. A chunked body declares no
//! length, so the Worker counts the bytes as they arrive and stops at the limit instead of
//! buffering whatever a client sends.

use wrasse_server::error::ServerError;

/// A body being read under a byte limit.
#[derive(Debug)]
pub struct LimitedBody {
    what: &'static str,
    limit: u64,
    bytes: Vec<u8>,
}

impl LimitedBody {
    /// An empty body that refuses to grow past `limit` bytes; `what` names it in the error.
    #[must_use]
    pub fn new(what: &'static str, limit: u64) -> Self {
        Self {
            what,
            limit,
            bytes: Vec::new(),
        }
    }

    /// Refuses a declared `Content-Length` over the limit before anything is read.
    ///
    /// # Errors
    /// [`ServerError::PayloadTooLarge`] when the declared length is over the limit.
    pub fn check_declared(&self, content_length: Option<&str>) -> Result<(), ServerError> {
        match content_length.and_then(|length| length.trim().parse::<u64>().ok()) {
            Some(declared) if declared > self.limit => Err(self.too_large(declared)),
            _ => Ok(()),
        }
    }

    /// Adds the next chunk.
    ///
    /// # Errors
    /// [`ServerError::PayloadTooLarge`] as soon as the bytes read pass the limit; the error
    /// gives the count read so far, a lower bound on the body's size.
    pub fn push(&mut self, chunk: &[u8]) -> Result<(), ServerError> {
        let total = (self.bytes.len() as u64).saturating_add(chunk.len() as u64);
        if total > self.limit {
            return Err(self.too_large(total));
        }
        self.bytes.extend_from_slice(chunk);
        Ok(())
    }

    /// The whole body.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    fn too_large(&self, actual: u64) -> ServerError {
        ServerError::PayloadTooLarge {
            what: self.what,
            actual,
            limit: self.limit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_collect_chunks_up_to_the_limit() {
        let mut body = LimitedBody::new("report", 6);
        body.check_declared(Some("6")).unwrap();
        body.push(b"abc").unwrap();
        body.push(b"def").unwrap();
        assert_eq!(body.into_bytes(), b"abcdef");
    }

    #[test]
    fn should_stop_at_the_first_chunk_past_the_limit_without_a_declared_length() {
        let mut body = LimitedBody::new("report", 6);
        body.check_declared(None).unwrap();
        body.push(b"abcd").unwrap();
        let error = body.push(b"efg").unwrap_err();
        assert_eq!(
            error,
            ServerError::PayloadTooLarge {
                what: "report",
                actual: 7,
                limit: 6
            }
        );
        assert_eq!(error.status(), 413);
    }

    #[test]
    fn should_refuse_a_declared_length_over_the_limit_and_ignore_a_garbled_one() {
        let body = LimitedBody::new("attachment", 10);
        let error = body.check_declared(Some(" 11 ")).unwrap_err();
        assert_eq!(
            error,
            ServerError::PayloadTooLarge {
                what: "attachment",
                actual: 11,
                limit: 10
            }
        );
        body.check_declared(Some("ten")).unwrap();
    }
}
