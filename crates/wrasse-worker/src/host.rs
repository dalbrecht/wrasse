// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Workers runtime's clock and randomness behind the server's `Clock` and `IdSource`.

use std::cell::RefCell;

use jiff::Timestamp;
use worker::js_sys::{Function, Reflect, Uint8Array, global};
use worker::wasm_bindgen::{JsCast, JsValue};
use wrasse_server::ports::{Clock, IdSource};

use crate::ids::{ID_BYTES, TOKEN_BYTES, id, token};

/// `Date.now()`, which Workers advances only between I/O calls; good enough for timestamps.
pub struct WorkerClock;

impl Clock for WorkerClock {
    fn now(&self) -> Timestamp {
        let millis = i64::try_from(worker::Date::now().as_millis()).unwrap_or(i64::MAX);
        Timestamp::from_millisecond(millis).unwrap_or(Timestamp::MAX)
    }
}

/// `crypto.getRandomValues`, looked up once per request.
pub struct CryptoIds {
    crypto: JsValue,
    get_random_values: Function,
    // One draw serves every id and token a request makes (a tester enrolment takes one of each),
    // so a request calls into JavaScript once in the common case.
    pool: RefCell<Vec<u8>>,
}

const POOL_BYTES: usize = 4 * ID_BYTES + 2 * TOKEN_BYTES;

impl CryptoIds {
    /// Finds `crypto.getRandomValues` and draws the first pool of bytes.
    ///
    /// # Errors
    /// The JavaScript error when the runtime has no Web Crypto.
    pub fn new() -> Result<Self, JsValue> {
        let crypto = Reflect::get(&global(), &JsValue::from_str("crypto"))?;
        let get_random_values: Function =
            Reflect::get(&crypto, &JsValue::from_str("getRandomValues"))?.dyn_into()?;
        let ids = Self {
            crypto,
            get_random_values,
            pool: RefCell::new(Vec::new()),
        };
        ids.refill()?;
        Ok(ids)
    }

    fn refill(&self) -> Result<(), JsValue> {
        let array = Uint8Array::new_with_length(u32::try_from(POOL_BYTES).unwrap_or(u32::MAX));
        self.get_random_values.call1(&self.crypto, &array)?;
        self.pool.borrow_mut().extend(array.to_vec());
        Ok(())
    }

    fn take<const N: usize>(&self) -> [u8; N] {
        if self.pool.borrow().len() < N {
            // `new` proved getRandomValues works, and it fails only on a request over 64 KiB,
            // so a failure here is a broken runtime. Stopping the request is safer than
            // minting a guessable token.
            #[allow(clippy::panic)]
            if let Err(error) = self.refill() {
                panic!("crypto.getRandomValues failed after it had worked: {error:?}");
            }
        }
        let mut bytes = [0_u8; N];
        let mut pool = self.pool.borrow_mut();
        let rest = pool.split_off(N);
        bytes.copy_from_slice(&pool);
        *pool = rest;
        bytes
    }
}

impl IdSource for CryptoIds {
    fn new_id(&self, prefix: &str) -> String {
        id(prefix, &self.take::<ID_BYTES>())
    }

    fn new_token(&self) -> String {
        token(&self.take::<TOKEN_BYTES>())
    }
}
