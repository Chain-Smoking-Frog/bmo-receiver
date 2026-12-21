use federation::{Error, canonical};
use serde_json::{Value, json};

#[test]
fn key_order_and_spacing_do_not_change_the_bytes() {
  let one: Value =
    serde_json::from_str(r#"{"b": 1, "a": {"d": [2, {"f": 3, "e": 4}], "c": null}}"#).unwrap();
  let two: Value = serde_json::from_str(r#"{"a":{"c":null,"d":[2,{"e":4,"f":3}]},"b":1}"#).unwrap();
  let bytes = canonical::to_vec(&one).unwrap();
  assert_eq!(bytes, canonical::to_vec(&two).unwrap());
  assert_eq!(bytes, br#"{"a":{"c":null,"d":[2,{"e":4,"f":3}]},"b":1}"#);
}

#[test]
fn a_fraction_has_no_canonical_form() {
  assert_eq!(canonical::to_vec(&json!({ "a": [1.5] })), Err(Error::Fraction));
}
