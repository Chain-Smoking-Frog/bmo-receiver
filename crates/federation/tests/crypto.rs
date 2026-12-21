use std::collections::BTreeMap;

use federation::Error;
use federation::crypto::{
  FileRef, MessageContent, Plaintext, RoomKey, decrypt_file, decrypt_message, encrypt_file,
  encrypt_message, new_epoch, open_epoch,
};
use federation::events::{EpochKeyContent, Kind};
use federation::ids::{EventId, UserId};
use serde_json::json;

use crate::room::{Room, ann, bob, cat, gathered, keys_of, owner, same_in_any_order, user};

/// The keys one server has opened.
type Held = BTreeMap<EventId, RoomKey>;

/// The next epoch as `by` draws it in the room as it stands, with the key `[number; 32]`.
fn drawn(room: &Room, held: &Held, number: u8) -> EpochKeyContent {
  let mut drawn = number;
  let mut ephemeral = || {
    drawn = drawn.wrapping_add(37);
    [drawn; 32]
  };
  new_epoch(&room.resolve().state, &RoomKey([number; 32]), held, &mut ephemeral).unwrap()
}

fn send_after(room: &mut Room, prev: &[EventId], by: &UserId, content: &EpochKeyContent) -> EventId {
  room.after(prev, by, Kind::EpochKey, serde_json::to_value(content).unwrap())
}

fn rotate(room: &mut Room, by: &UserId, held: &Held, number: u8) -> (EventId, EpochKeyContent) {
  let content = drawn(room, held, number);
  let head = room.head;
  room.head = send_after(room, &[head], by, &content);
  (room.head, content)
}

fn opened(room: &Room, epoch: &(EventId, EpochKeyContent), by: &UserId) -> Held {
  open_epoch(room.id, epoch.0, &epoch.1, by.server(), &keys_of(by)).unwrap()
}

fn written(room: &Room, by: &UserId, epoch: EventId, key: &RoomKey, text: &str) -> MessageContent {
  let plaintext = Plaintext {
    text: text.to_owned(),
    reply_to: None,
    file: None,
  };
  encrypt_message(room.id, by, epoch, key, &plaintext, [3; 24]).unwrap()
}

#[test]
fn a_removed_server_opens_no_later_epoch() {
  let mut room = gathered(&[], &[ann(), bob()]);
  assert!(room.resolve().state.needs_epoch());
  let first = rotate(&mut room, &owner(), &Held::new(), 1);
  assert!(!room.resolve().state.needs_epoch());
  assert_eq!(opened(&room, &first, &bob())[&first.0], RoomKey([1; 32]));

  let stale = drawn(&room, &Held::new(), 2);
  room.then(&owner(), Kind::Kick, user(&bob()));
  assert!(room.resolve().state.needs_epoch());
  let head = room.head;
  let listed = send_after(&mut room, &[head], &owner(), &stale);
  assert!(!room.resolve().is_valid(&listed));

  let held = opened(&room, &first, &owner());
  let next = rotate(&mut room, &owner(), &held, 3);
  assert!(room.resolve().is_valid(&next.0));
  assert!(opened(&room, &next, &bob()).is_empty());
  assert_eq!(opened(&room, &next, &ann())[&next.0], RoomKey([3; 32]));
}

#[test]
fn a_newcomer_reads_earlier_messages_where_history_is_shown() {
  let mut room = gathered(&[], &[ann()]);
  let first = rotate(&mut room, &owner(), &Held::new(), 1);
  let held = opened(&room, &first, &owner());
  let old = written(&room, &owner(), first.0, &held[&first.0], "before you came");
  room.join(&cat(), 8);

  // The newcomer draws an epoch before anyone hands it the old one: it stays owed.
  let own = rotate(&mut room, &cat(), &Held::new(), 2);
  assert!(own.1.history.is_empty());
  assert!(!room.resolve().state.needs_epoch());
  assert_eq!(room.resolve().state.owed_history()[cat().server()], [first.0].into());

  let handed = rotate(&mut room, &owner(), &held, 3);
  assert!(room.resolve().is_valid(&handed.0));
  assert!(room.resolve().state.owed_history().is_empty());
  let theirs = opened(&room, &handed, &cat());
  let read = decrypt_message(room.id, &owner(), &old, &theirs[&first.0]).unwrap();
  assert_eq!(read.text, "before you came");

  // A server that left is owed the keys anew.
  room.then(&cat(), Kind::Leave, json!({}));
  room.join(&cat(), 9);
  assert_eq!(room.resolve().state.owed_history()[cat().server()].len(), 3);
}

#[test]
fn a_newcomer_reads_nothing_earlier_where_history_is_kept() {
  let mut room = gathered(&[], &[ann()]);
  let first = rotate(&mut room, &owner(), &Held::new(), 1);
  let held = opened(&room, &first, &owner());
  room.join(&cat(), 8);
  // Drawn while history was still shown, sent once it no longer is.
  let shown = drawn(&room, &held, 2);
  room.then(&owner(), Kind::Settings, json!({ "history_visible": false }));
  let head = room.head;
  let refused = send_after(&mut room, &[head], &owner(), &shown);
  assert!(!room.resolve().is_valid(&refused));

  assert!(room.resolve().state.owed_history().is_empty());
  let next = rotate(&mut room, &owner(), &held, 3);
  assert!(next.1.history.is_empty());
  assert_eq!(opened(&room, &next, &cat()).keys().collect::<Vec<_>>(), [&next.0]);
}

#[test]
fn what_was_tampered_with_or_moved_does_not_open() {
  let mut room = gathered(&[], &[ann()]);
  let (epoch, content) = rotate(&mut room, &owner(), &Held::new(), 1);
  let key = RoomKey([1; 32]);
  let message = written(&room, &ann(), epoch, &key, "as written");
  assert_eq!(decrypt_message(room.id, &ann(), &message, &key).unwrap().text, "as written");

  let mut altered = message.clone();
  altered.ciphertext.0[0] ^= 1;
  assert_eq!(decrypt_message(room.id, &ann(), &altered, &key), Err(Error::Cipher));
  assert_eq!(decrypt_message(room.id, &owner(), &message, &key), Err(Error::Cipher));
  let other = Room::created(1);
  assert_eq!(decrypt_message(other.id, &ann(), &message, &key), Err(Error::Cipher));
  let mut moved = message.clone();
  moved.epoch = room.head;
  moved.epoch.0[0] ^= 1;
  assert_eq!(decrypt_message(room.id, &ann(), &moved, &key), Err(Error::Cipher));

  let server = ann().server().clone();
  let open = |content: &EpochKeyContent| open_epoch(room.id, epoch, content, &server, &keys_of(&ann()));
  let mut swapped = content.clone();
  swapped.keys.insert(server.clone(), content.keys[owner().server()].clone());
  assert_eq!(open(&swapped), Err(Error::Cipher));
  let mut widened = content.clone();
  widened.servers.insert(cat().server().clone());
  assert_eq!(open(&widened), Err(Error::Cipher));
}

#[test]
fn a_file_opens_under_its_own_key_and_name_alone() {
  let room = gathered(&[], &[ann()]);
  let file_key = RoomKey([5; 32]);
  let (hash, blob) = encrypt_file(&file_key, b"a picture", [6; 24]).unwrap();
  let plaintext = Plaintext {
    text: String::new(),
    reply_to: Some(room.head),
    file: Some(FileRef {
      hash,
      key: file_key.clone(),
      name: "picture.png".to_owned(),
      mime: "image/png".to_owned(),
    }),
  };
  let key = RoomKey([1; 32]);
  let message = encrypt_message(room.id, &ann(), room.head, &key, &plaintext, [3; 24]).unwrap();
  assert_eq!(decrypt_message(room.id, &ann(), &message, &key), Ok(plaintext));

  assert_eq!(decrypt_file(hash, &file_key, &blob).unwrap(), b"a picture");
  assert_eq!(decrypt_file(hash, &key, &blob), Err(Error::Cipher));
  let mut altered = blob;
  altered[30] ^= 1;
  assert_eq!(decrypt_file(hash, &file_key, &altered), Err(Error::Cipher));
}

#[test]
fn epochs_drawn_at_once_both_stand_and_open() {
  let mut room = gathered(&[], &[ann(), bob()]);
  let fork = room.head;
  let (mine, theirs) = (drawn(&room, &Held::new(), 1), drawn(&room, &Held::new(), 2));
  let first = (send_after(&mut room, &[fork], &owner(), &mine), mine);
  let second = (send_after(&mut room, &[fork], &ann(), &theirs), theirs);
  // Removing the one who drew a key leaves it standing, as others may have written under it.
  room.after(&[fork], &owner(), Kind::Kick, user(&ann()));
  let came = room.resolve();
  assert!(came.is_valid(&first.0) && came.is_valid(&second.0));
  assert!(came.state.needs_epoch());

  for (number, epoch) in [(1, &first), (2, &second)] {
    let key = &opened(&room, epoch, &bob())[&epoch.0];
    assert_eq!(*key, RoomKey([number; 32]));
    let message = written(&room, &owner(), epoch.0, key, "under either");
    assert!(decrypt_message(room.id, &owner(), &message, key).is_ok());
  }
  same_in_any_order(&room, 20);
}
