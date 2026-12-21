use federation::Error;
use federation::keys::{DOCUMENT_LIFE_MS, DocumentBody, FormerKey, KeyDocument, KeyRotation};

use crate::common::{NOW, secret, server};

fn document() -> KeyDocument {
  let current = secret(1);
  let former = vec![FormerKey {
    signing: secret(9).public().signing,
    replaced_at: NOW - 1,
  }];
  let body = DocumentBody {
    server: server("a.example/bmo"),
    keys: current.public(),
    former,
    valid_until: NOW + DOCUMENT_LIFE_MS,
  };
  KeyDocument::signed(body, &current).expect("signed")
}

#[test]
fn a_key_document_verifies_for_its_server_while_it_stands() {
  let written = serde_json::to_string(&document()).unwrap();
  let read: KeyDocument = serde_json::from_str(&written).unwrap();
  let name = server("a.example/bmo");
  assert_eq!(read.verify(&name, NOW), Ok(()));
  assert_eq!(read.verify(&server("b.example"), NOW), Err(Error::Server));
  assert_eq!(read.verify(&name, NOW + DOCUMENT_LIFE_MS), Err(Error::Expired));
  assert_eq!(read.verify(&name, NOW - 1), Err(Error::ValidTooLong));
}

#[test]
fn a_forged_key_document_is_refused() {
  let name = server("a.example/bmo");
  let mut swapped = document();
  swapped.body.keys = secret(2).public();
  assert_eq!(swapped.verify(&name, NOW), Err(Error::Signature));
  let mut resealed = document();
  resealed.body.keys.sealing = secret(2).public().sealing;
  assert_eq!(resealed.verify(&name, NOW), Err(Error::Signature));
  assert_eq!(KeyDocument::signed(document().body, &secret(2)), Err(Error::Key));
}

#[test]
fn a_change_of_keys_is_taken_only_under_the_key_it_replaces() {
  let name = server("a.example/bmo");
  let (old, new, other) = (secret(1), secret(2), secret(3));
  let current = old.public().signing;
  let change = KeyRotation::signed(&name, &old, new.public()).unwrap();
  assert_eq!(change.verify(&name, &current), Ok(()));
  assert_eq!(change.verify(&server("b.example"), &current), Err(Error::Signature));

  for signer in [&new, &other] {
    let forged = KeyRotation::signed(&name, signer, new.public()).unwrap();
    assert_eq!(forged.verify(&name, &current), Err(Error::Signature));
  }
}
