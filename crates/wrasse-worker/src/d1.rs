// SPDX-License-Identifier: MIT OR Apache-2.0
//! D1 as the SQL store's database (ADR 0011). Values convert to and from JavaScript; the SQL
//! lives in `wrasse_server::sql`.

use serde_json::Value;
use worker::wasm_bindgen::JsValue;
use worker::{D1Database, D1PreparedStatement};
use wrasse_server::ports::StoreError;
use wrasse_server::sql::{SqlDatabase, SqlRow};

use crate::values::{integers_from_floats, store_error};

/// The `DB` binding.
pub struct D1Sql(pub D1Database);

fn failed(error: &worker::Error) -> StoreError {
    store_error("meta", error)
}

fn js_value(value: &Value) -> JsValue {
    match value {
        Value::Null => JsValue::NULL,
        Value::Number(number) => JsValue::from_f64(number.as_f64().unwrap_or(f64::NAN)),
        Value::String(text) => JsValue::from_str(text),
        Value::Bool(flag) => JsValue::from_bool(*flag),
        other => JsValue::from_str(&other.to_string()),
    }
}

impl D1Sql {
    fn statement(&self, sql: &str, params: &[Value]) -> Result<D1PreparedStatement, StoreError> {
        let params: Vec<JsValue> = params.iter().map(js_value).collect();
        self.0
            .prepare(sql)
            .bind(&params)
            .map_err(|error| failed(&error))
    }
}

impl SqlDatabase for D1Sql {
    async fn query(&self, sql: &str, params: &[Value]) -> Result<Vec<SqlRow>, StoreError> {
        let result = self.statement(sql, params)?.all().await;
        let rows: Vec<SqlRow> = result
            .and_then(|result| result.results())
            .map_err(|error| failed(&error))?;
        Ok(rows.into_iter().map(integers_from_floats).collect())
    }

    async fn execute(&self, sql: &str, params: &[Value]) -> Result<u64, StoreError> {
        let result = self.statement(sql, params)?.run().await;
        let meta = result
            .and_then(|result| result.meta())
            .map_err(|error| failed(&error))?;
        let changes = meta.and_then(|meta| meta.changes).unwrap_or(0);
        Ok(u64::try_from(changes).unwrap_or(u64::MAX))
    }

    async fn execute_batch(&self, statements: &[(&str, Vec<Value>)]) -> Result<(), StoreError> {
        let prepared = statements
            .iter()
            .map(|(sql, params)| self.statement(sql, params))
            .collect::<Result<Vec<_>, _>>()?;
        // D1 runs a batch as one transaction: a failed statement rolls back the others.
        self.0
            .batch(prepared)
            .await
            .map(|_| ())
            .map_err(|error| failed(&error))
    }
}
