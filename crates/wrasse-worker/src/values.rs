// SPDX-License-Identifier: MIT OR Apache-2.0
//! Conversions between what the Workers runtime hands back and what the server's ports take.

use serde_json::{Map, Number, Value};
use wrasse_server::ports::StoreError;

/// The largest integer a JavaScript number holds exactly (`Number.MAX_SAFE_INTEGER`).
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// A D1 row with whole-number floats turned back into integers. D1 returns every number as a
/// JavaScript number, so `1` can arrive as `1.0`; the SQL store decodes integer columns as
/// integers (ADR 0011). Fractional and out-of-range numbers are kept as they are, so the row
/// decode reports them.
#[must_use]
pub fn integers_from_floats(row: Map<String, Value>) -> Map<String, Value> {
    row.into_iter()
        .map(|(column, value)| (column, integer_from_float(value)))
        .collect()
}

fn integer_from_float(value: Value) -> Value {
    let Value::Number(number) = &value else {
        return value;
    };
    match number.as_f64() {
        // The range check makes the cast exact: a whole number within ±2^53 fits an i64.
        #[allow(clippy::cast_possible_truncation)]
        Some(float)
            if float.fract() == 0.0
                && float.abs() <= MAX_SAFE_INTEGER
                && !number.is_i64()
                && !number.is_u64() =>
        {
            Value::Number(Number::from(float as i64))
        }
        _ => value,
    }
}

/// A store failure from a runtime error, keeping the runtime's own message for the log.
#[must_use]
pub fn store_error(store: &'static str, error: &impl std::fmt::Display) -> StoreError {
    StoreError::Unavailable {
        store,
        reason: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn row(value: Value) -> Map<String, Value> {
        match value {
            Value::Object(map) => map,
            other => panic!("{other} is not a row"),
        }
    }

    #[test]
    fn should_turn_whole_number_floats_back_into_integers() {
        let converted = integers_from_floats(row(json!({
            "bytes": 2048.0,
            "annotated": 1.0,
            "negative": -3.0,
            "already": 7,
            "name": "a",
            "missing": null,
        })));
        assert_eq!(
            Value::Object(converted),
            json!({"bytes": 2048, "annotated": 1, "negative": -3, "already": 7, "name": "a", "missing": null})
        );
    }

    #[test]
    fn should_keep_fractions_and_numbers_too_large_to_be_exact() {
        let converted = integers_from_floats(row(json!({"half": 1.5, "huge": 1e300})));
        assert_eq!(
            Value::Object(converted),
            json!({"half": 1.5, "huge": 1e300})
        );
    }

    #[test]
    fn should_keep_the_runtime_message_in_a_store_error() {
        let error = store_error("blob", &"R2 bucket not bound");
        assert_eq!(
            error,
            StoreError::Unavailable {
                store: "blob",
                reason: "R2 bucket not bound".into()
            }
        );
    }
}
