// SPDX-License-Identifier: MIT OR Apache-2.0
//! The exported boundary. A panic here would abort the host app, so `unwrap`, `expect`,
//! `panic!` and indexing are compile errors in this module (`clippy.toml`).
//!
//! It only maps [`crate::facade`] to JavaScript: errors become an `Error` named `WrasseError`
//! with `kind`, `code` and `field`. The web package's vitest suite exercises it through the
//! built module (`packages/web/tests`).
#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used
)]

use js_sys::Reflect;
use wasm_bindgen::prelude::*;

use crate::facade::FacadeError;

impl From<FacadeError> for JsValue {
    fn from(error: FacadeError) -> Self {
        let js_error = js_sys::Error::new(&error.reason);
        js_error.set_name("WrasseError");
        let field = error.field.map_or(JsValue::NULL, JsValue::from);
        // Setting a property on a fresh, unfrozen Error cannot fail; if it somehow did, the
        // error still carries its message, so the result is ignored rather than unwrapped.
        for (key, value) in [
            ("kind", JsValue::from(error.kind.as_str())),
            ("code", JsValue::from(error.code)),
            ("field", field),
        ] {
            let _ = Reflect::set(&js_error, &JsValue::from(key), &value);
        }
        js_error.into()
    }
}

/// The exported classes. wasm-bindgen's generated glue holds `panic!` for a re-entrant borrow
/// of an exported object (JavaScript calling back into it while one of its methods runs), which
/// these methods never allow: none calls into JavaScript. The glue sits beside each item, so the
/// allowance covers this module; every method in it is a one-line delegation to
/// `crate::facade`, and the other denies above still apply.
mod exported {
    #![allow(clippy::disallowed_macros)]

    use js_sys::Uint8Array;
    use wasm_bindgen::prelude::*;

    use crate::facade::{Facade, Prepared};

    /// A redacted, validated report ready for the web queue.
    #[wasm_bindgen]
    #[derive(Debug)]
    pub struct PreparedReport {
        inner: Prepared,
    }

    #[wasm_bindgen]
    impl PreparedReport {
        /// The report's id (a ULID).
        #[wasm_bindgen(getter, js_name = reportId)]
        pub fn report_id(&self) -> String {
            self.inner.report_id.clone()
        }

        /// The report as JSON, ready to send.
        #[wasm_bindgen(getter, js_name = reportJson)]
        pub fn report_json(&self) -> String {
            self.inner.report_json.clone()
        }

        /// The attachment ids, in the report's order.
        #[wasm_bindgen(getter, js_name = attachmentIds)]
        pub fn attachment_ids(&self) -> Vec<String> {
            self.inner
                .attachments
                .iter()
                .map(|attachment| attachment.id.clone())
                .collect()
        }

        /// The bytes of one attachment, or `undefined` for an id the report does not have.
        #[wasm_bindgen(js_name = attachmentBytes)]
        pub fn attachment_bytes(&self, id: &str) -> Option<Uint8Array> {
            self.inner
                .attachments
                .iter()
                .find(|attachment| attachment.id == id)
                .map(|attachment| Uint8Array::from(attachment.bytes.as_slice()))
        }
    }

    /// One web app's recorder: logs, breadcrumbs and open drafts.
    #[wasm_bindgen]
    #[derive(Debug)]
    pub struct Wrasse {
        facade: Facade,
    }

    #[wasm_bindgen]
    impl Wrasse {
        /// Checks the config JSON (`WrasseConfig`).
        ///
        /// # Errors
        /// A `WrasseError` of kind `config` naming the field at fault.
        #[wasm_bindgen(constructor)]
        pub fn new(config_json: &str) -> Result<Wrasse, JsValue> {
            Ok(Self {
                facade: Facade::new(config_json)?,
            })
        }

        /// Records a navigation.
        #[wasm_bindgen(js_name = screenChanged)]
        pub fn screen_changed(&mut self, route: &str) {
            self.facade.screen_changed(route);
        }

        /// Adds a line to the log buffer.
        ///
        /// # Errors
        /// `invalid_level` for a level other than trace, debug, info, warn or error.
        #[wasm_bindgen(js_name = logLine)]
        pub fn log_line(&mut self, level: &str, message: &str) -> Result<(), JsValue> {
            Ok(self.facade.log_line(level, message)?)
        }

        /// Opens a draft as the trigger fires and returns its id.
        ///
        /// # Errors
        /// `invalid_trigger` when the trigger JSON is not usable.
        #[wasm_bindgen(js_name = beginReport)]
        pub fn begin_report(&mut self, trigger_json: &str) -> Result<u64, JsValue> {
            Ok(self.facade.begin_report(trigger_json)?)
        }

        /// Adds a `screenshot`, `recording` or `file` to an open draft.
        ///
        /// # Errors
        /// The facade's draft errors.
        pub fn attach(
            &mut self,
            draft: u64,
            kind: &str,
            mime: &str,
            bytes: Vec<u8>,
            annotated: Option<bool>,
        ) -> Result<(), JsValue> {
            Ok(self.facade.attach(draft, kind, mime, bytes, annotated)?)
        }

        /// Closes a draft without sending it.
        pub fn discard(&mut self, draft: u64) {
            self.facade.discard(draft);
        }

        /// How many drafts are open.
        #[wasm_bindgen(getter, js_name = openDrafts)]
        pub fn open_drafts(&self) -> usize {
            self.facade.open_drafts()
        }

        /// Builds, redacts and validates the report; the draft stays open until `discard`.
        ///
        /// # Errors
        /// `invalid_form` or the core's draft errors.
        pub fn prepare(&self, draft: u64, form_json: &str) -> Result<PreparedReport, JsValue> {
            Ok(PreparedReport {
                inner: self.facade.prepare(draft, form_json)?,
            })
        }
    }
}
