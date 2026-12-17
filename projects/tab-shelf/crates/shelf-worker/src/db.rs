//! Runs `shelf_core::sql` statements on D1.

use serde::de::DeserializeOwned;
use shelf_core::sql::{Stmt, Value};
use wasm_bindgen::JsValue;
use worker::{D1Database, D1PreparedStatement, Result};

/// The D1 binding name from `wrangler.toml`.
pub const BINDING: &str = "DB";

/// All rows of a query.
pub async fn all<T: DeserializeOwned>(db: &D1Database, stmt: &Stmt) -> Result<Vec<T>> {
    prepare(db, stmt)?.all().await?.results()
}

/// The first row of a query, if any.
pub async fn first<T: DeserializeOwned>(db: &D1Database, stmt: &Stmt) -> Result<Option<T>> {
    prepare(db, stmt)?.first(None).await
}

/// Runs one write.
pub async fn run(db: &D1Database, stmt: &Stmt) -> Result<()> {
    prepare(db, stmt)?.run().await.map(|_| ())
}

/// Runs statements as one D1 batch: a single transaction, all or nothing.
pub async fn batch(db: &D1Database, stmts: &[Stmt]) -> Result<()> {
    let prepared = stmts
        .iter()
        .map(|stmt| prepare(db, stmt))
        .collect::<Result<Vec<_>>>()?;
    db.batch(prepared).await.map(|_| ())
}

/// Binds parameters as plain JS values. That skips the workers-rs `D1Type`
/// enum, whose integers are `i32`.
fn prepare(db: &D1Database, stmt: &Stmt) -> Result<D1PreparedStatement> {
    let params: Vec<JsValue> = stmt.params.iter().map(to_js).collect();
    db.prepare(stmt.sql).bind(&params)
}

fn to_js(value: &Value) -> JsValue {
    match value {
        Value::Null => JsValue::NULL,
        // Every integer the shelf binds (versions, limits) is far below 2^53.
        Value::Int(n) => JsValue::from_f64(*n as f64),
        Value::Real(x) => JsValue::from_f64(*x),
        Value::Text(s) => JsValue::from_str(s),
    }
}
