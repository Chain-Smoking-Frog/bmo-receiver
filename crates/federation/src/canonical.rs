//! Canonical JSON, the bytes that are hashed and signed: object keys sorted, no white space, integers alone.

use serde::Serialize;
use serde_json::{Map, Value};

use crate::Error;

pub fn to_vec<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, Error> {
  let value = serde_json::to_value(value).map_err(|_| Error::Malformed("JSON value"))?;
  serde_json::to_vec(&sorted(value)?).map_err(|_| Error::Malformed("JSON value"))
}

// Sorted by hand so that a dependency turning on serde_json's `preserve_order` cannot change the bytes.
fn sorted(value: Value) -> Result<Value, Error> {
  Ok(match value {
    Value::Object(map) => {
      let mut entries: Vec<(String, Value)> = map.into_iter().collect();
      entries.sort_by(|left, right| left.0.cmp(&right.0));
      let entries = entries.into_iter().map(|(key, value)| Ok((key, sorted(value)?)));
      Value::Object(entries.collect::<Result<Map<_, _>, Error>>()?)
    }
    Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect::<Result<_, _>>()?),
    Value::Number(number) if number.is_f64() => return Err(Error::Fraction),
    other => other,
  })
}
