//! The private rooms of the accounts the relation store names platform administrators, found the way anyone's is:
//! a room the record keeps private to an account and the store says it owns; no room is marked theirs, none is
//! found where an account keeps none, and the command stands one up once on the record.

use std::sync::Arc;

use bmo_chat_client::ChatVoice;
use tempfile::tempdir;

use bmo_receiver::accounts::{keep_private, private_room_found, private_to_administrator};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::owner_room::stand_up;
use bmo_receiver::private_rooms::at_start;
use bmo_receiver::receiver::Receiver;
use bmo_receiver::relations::room_synced;
use bmo_receiver::store::settings;

use crate::integration::common::Scratch;
use crate::integration::common::units::{AGENT, OWNER, OWNERS_ACCOUNT, StandInChat, deployment, unrun};

const PRIVATE: i64 = -9_000_000_000_010;

// A room kept private to an account, as a registration keeps it: on the record, and its owner tuple in the store.
async fn kept_private_to(receiver: &Receiver, room: i64, account: i64) {
  keep_private(receiver.db(), room, Some(account)).await.unwrap();
  room_synced(receiver, room).await.unwrap();
}

#[tokio::test]
async fn an_administrators_room_is_his_accounts_private_room_found_as_anyones() {
  let scratch = Scratch::unseeded().await;
  let data = tempdir().unwrap();
  let road = || vec![Arc::new(StandInChat::new("road-a").holding(&[OWNER]).owners(OWNER))];
  let found = unrun(scratch.db(), DataRoot::new(data.path()), road(), deployment());
  let receiver = found.receiver.clone();

  found.web.linking(OWNER, OWNERS_ACCOUNT.to_string());
  kept_private_to(&receiver, PRIVATE, OWNERS_ACCOUNT).await;

  assert_eq!(
    receiver.administrators_private_rooms().await.first().copied(),
    Some(PRIVATE),
    "his account's private room"
  );

  let other = Scratch::unseeded().await;
  let none = unrun(
    other.db(),
    DataRoot::new(data.path()),
    vec![Arc::new(StandInChat::new("road-a"))],
    deployment(),
  );

  none.web.linking(OWNER, OWNERS_ACCOUNT.to_string());

  assert_eq!(
    none.receiver.administrators_private_rooms().await.first().copied(),
    None,
    "no room is made up where he keeps none and no service holds a one-to-one with him"
  );

  let third = Scratch::unseeded().await;
  let asked = unrun(third.db(), DataRoot::new(data.path()), road(), deployment());

  asked.web.linking(OWNER, OWNERS_ACCOUNT.to_string());

  assert_eq!(
    asked.receiver.administrators_private_rooms().await.first().copied(),
    Some(OWNER),
    "where the record keeps none, the service's one-to-one with his sender is found"
  );
  assert_eq!(
    third.texts(r#"SELECT "chat_id" || ' ' || "account" FROM "private_rooms""#).await,
    [format!("{OWNER} {OWNERS_ACCOUNT}")],
    "and kept as his account's"
  );
}

// A room a chat service reads and answers in the person's own account alone, numbered below his one-to-one.
const READ_ALONE: i64 = -9_000_000_000_011;

#[tokio::test]
async fn a_private_room_no_service_speaks_in_with_its_own_voice_is_passed_over_while_another_is_kept() {
  let scratch = Scratch::unseeded().await;
  let data = tempdir().unwrap();
  let roads = vec![
    Arc::new(
      StandInChat::new("road-a")
        .holding(&[OWNER])
        .owners(OWNER)
        .room_moding(OWNER, &[ChatVoice::BotAccount, ChatVoice::HumanReader]),
    ),
    Arc::new(
      StandInChat::new("road-b")
        .holding(&[READ_ALONE])
        .privating(READ_ALONE, OWNER)
        .room_moding(READ_ALONE, &[ChatVoice::HumanAvatar, ChatVoice::HumanReader]),
    ),
  ];
  let found = unrun(scratch.db(), DataRoot::new(data.path()), roads, deployment());
  let receiver = found.receiver.clone();

  found.web.linking(OWNER, OWNERS_ACCOUNT.to_string());
  kept_private_to(&receiver, READ_ALONE, OWNERS_ACCOUNT).await;

  assert_eq!(
    receiver.administrators_private_rooms().await.first().copied(),
    Some(READ_ALONE),
    "the one private room kept stands, though no service speaks there with its own voice"
  );

  kept_private_to(&receiver, OWNER, OWNERS_ACCOUNT).await;

  assert_eq!(
    receiver.administrators_private_rooms().await.first().copied(),
    Some(OWNER),
    "the room a service speaks in with its own voice comes first, though its number is higher"
  );
}

#[tokio::test]
async fn the_command_stands_the_room_up_once_on_the_record_alone() {
  let scratch = Scratch::unseeded().await;
  let (room, made) = stand_up(scratch.db(), AGENT, "the owner's room").await.unwrap();

  assert!(made && room < 0, "a room numbered below every room: {room}");

  let providers = scratch
    .texts(&format!(r#"SELECT "provider" FROM "room_providers" WHERE "chat_id" = {room}"#))
    .await;
  let answerers = scratch
    .texts(&format!(r#"SELECT "supervisor" FROM "room_supervisors" WHERE "chat_id" = {room}"#))
    .await;
  let title = scratch
    .texts(&format!(r#"SELECT "title" FROM "chat_titles" WHERE "chat_id" = {room}"#))
    .await;
  let numbered = scratch
    .texts(&format!(
      r#"SELECT "sender_id"::text FROM "provider_users" WHERE "provider" = 'record' AND "user_id" = '{AGENT}'"#
    ))
    .await;

  assert_eq!(providers, vec!["record".to_owned()], "the record is its one provider");
  assert!(answerers.is_empty(), "the room names no supervisor, so the default answerer answers it");
  assert_eq!(title, vec!["the owner's room".to_owned()]);
  assert_eq!(numbered.len(), 1, "the configured agent holds a number of the console's own");
  assert!(numbered[0].parse::<i64>().unwrap() < 0);

  let (again, made) = stand_up(scratch.db(), AGENT, "another title").await.unwrap();

  assert_eq!((again, made), (room, false), "a second run stands up nothing");
  assert_eq!(settings::get(scratch.db(), "owner_room_made").await.unwrap(), Some(room.to_string()));
}

#[tokio::test]
async fn a_room_number_once_given_is_never_given_again_and_stays_below_every_room_the_store_holds() {
  use bmo_receiver::roads::record::next_room;

  let scratch = Scratch::unseeded().await;

  // A room another provider numbered stands only in the messages: the next number goes below it.
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-9000000000004, 1, 5, 'someone', 1, 'hello', 'road-a')"#,
      vec![],
    )
    .await;

  let first = next_room(scratch.db()).await.unwrap();

  assert_eq!(first, -9_000_000_000_005);

  // The room given that number is retired, every row of it gone: its number stays retired.
  scratch.run(r#"DELETE FROM "messages""#, vec![]).await;

  assert_eq!(
    next_room(scratch.db()).await.unwrap(),
    first - 1,
    "a retired room's number is never given again"
  );

  // A room another chat service numbered in its own range moves nothing of the record's.
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES (-9001000000000, 1, 5, 'someone', 1, 'hello', 'road-a')"#,
      vec![],
    )
    .await;
  assert_eq!(
    next_room(scratch.db()).await.unwrap(),
    first - 2,
    "the record numbers within its own range"
  );
}

#[tokio::test]
async fn the_records_first_room_is_the_top_of_its_range() {
  let scratch = Scratch::unseeded().await;

  assert_eq!(bmo_receiver::roads::record::next_room(scratch.db()).await.unwrap(), -9_000_000_000_001);
}

#[tokio::test]
async fn the_room_the_command_stood_up_is_found_at_start_linked_or_not() {
  let scratch = Scratch::unseeded().await;
  let data = tempdir().unwrap();
  let (room, _) = stand_up(scratch.db(), AGENT, "the owner's room").await.unwrap();
  let start = || async {
    unrun(
      scratch.db(),
      DataRoot::new(data.path()),
      vec![Arc::new(StandInChat::new("road-a"))],
      deployment(),
    )
  };

  // While no account is linked to the deployment's sender, the stood-up room is nobody's and no one's room is found.
  let unnamed = start().await;

  unnamed.web.unlinking(OWNER);
  at_start(&unnamed.receiver).await.unwrap();
  bmo_receiver::relations::at_start(&unnamed.receiver).await;
  assert_eq!(
    unnamed.receiver.administrators_private_rooms().await.first().copied(),
    None,
    "no room stands in for an account no sender is linked to"
  );

  // Once his sender is linked, the start keeps the room as his account's and finds it as anyone's.
  let linked = start().await;

  linked.web.linking(OWNER, OWNERS_ACCOUNT.to_string());
  at_start(&linked.receiver).await.unwrap();
  bmo_receiver::relations::at_start(&linked.receiver).await;
  assert_eq!(
    linked.receiver.administrators_private_rooms().await.first().copied(),
    Some(room),
    "his account's private room"
  );
  assert_eq!(
    scratch.texts(r#"SELECT "chat_id" || ' ' || "account" FROM "private_rooms""#).await,
    [format!("{room} {OWNERS_ACCOUNT}")],
  );
}

// The start's one carry-over (docs/wake.md): the administrator's room as found is put on the listen list once,
// a denied one is left denied, and none found leaves the carry-over to the next start.
#[tokio::test]
async fn the_start_puts_the_administrators_room_on_the_listen_list_once_and_never_a_denied_one() {
  use bmo_receiver::private_rooms::{LISTED, administrators_room_listed};
  use bmo_receiver::receiver::listening::Standing;
  use bmo_receiver::receiver::rows::deny_chat;

  let data = tempdir().unwrap();
  let stand = |scratch: &Scratch, chats: Vec<Arc<StandInChat>>| {
    let standing = unrun(scratch.db(), DataRoot::new(data.path()), chats, deployment());

    standing.web.linking(OWNER, OWNERS_ACCOUNT.to_string());
    standing
  };

  let nothing = Scratch::unseeded().await;
  let none = stand(&nothing, vec![Arc::new(StandInChat::new("road-a"))]);

  assert_eq!(administrators_room_listed(&none.receiver).await.unwrap(), None);
  assert_eq!(
    settings::get(nothing.db(), LISTED).await.unwrap(),
    None,
    "no room found, so asked again"
  );

  let held = Scratch::unseeded().await;
  let found = stand(&held, vec![Arc::new(StandInChat::new("road-a").holding(&[OWNER]).owners(OWNER))]);

  assert_eq!(administrators_room_listed(&found.receiver).await.unwrap(), Some(OWNER));
  assert!(Standing::of(held.db(), OWNER).await.unwrap().allowed);
  assert_eq!(administrators_room_listed(&found.receiver).await.unwrap(), None, "carried once");

  let refused = Scratch::unseeded().await;
  let denied = stand(&refused, vec![Arc::new(StandInChat::new("road-a").holding(&[OWNER]).owners(OWNER))]);

  deny_chat(refused.db(), OWNER).await.unwrap();
  assert_eq!(administrators_room_listed(&denied.receiver).await.unwrap(), None);
  assert!(!Standing::of(refused.db(), OWNER).await.unwrap().allowed, "a denied room stays denied");
  assert!(settings::get(refused.db(), LISTED).await.unwrap().is_some());
}

#[tokio::test]
async fn every_account_the_store_names_an_administrator_is_reached_in_its_own_private_room() {
  const SECOND_ACCOUNT: i64 = 4_242;
  const SECOND_ROOM: i64 = -9_000_000_000_020;
  const OTHER_ACCOUNT: i64 = 4_343;
  const OTHER_ROOM: i64 = -9_000_000_000_030;

  let scratch = Scratch::unseeded().await;
  let data = tempdir().unwrap();
  let found = unrun(
    scratch.db(),
    DataRoot::new(data.path()),
    vec![Arc::new(StandInChat::new("road-a"))],
    deployment(),
  );
  let receiver = found.receiver.clone();

  found.web.admin(SECOND_ACCOUNT.to_string());
  kept_private_to(&receiver, PRIVATE, OWNERS_ACCOUNT).await;
  kept_private_to(&receiver, SECOND_ROOM, SECOND_ACCOUNT).await;
  kept_private_to(&receiver, OTHER_ROOM, OTHER_ACCOUNT).await;

  let mut rooms = receiver.administrators_private_rooms().await;

  rooms.sort_unstable();
  assert_eq!(rooms, vec![SECOND_ROOM, PRIVATE], "each administrator's room, and no other account's");
  assert!(private_to_administrator(&receiver, SECOND_ROOM).await, "read off the store's tuple");
  assert!(
    !private_to_administrator(&receiver, OTHER_ROOM).await,
    "an account the store names no administrator"
  );

  *found.web.down.lock().unwrap() = true;

  assert_eq!(
    receiver.administrators_private_rooms().await,
    Vec::<i64>::new(),
    "a store that does not answer names no one, and no room stands in for its answer"
  );
  assert!(!private_to_administrator(&receiver, SECOND_ROOM).await);
}

// Where the receiver reads strictly, a chat service that does not answer leaves a person's private room unread
// rather than none, unless another of their senders has one or the record keeps a single one.
#[tokio::test]
async fn a_private_room_a_silent_service_may_hold_is_unread_to_a_strict_receiver() {
  const ACCOUNT: i64 = 81;
  const FIRST: i64 = 8_101;
  const SECOND: i64 = 8_102;
  const ROOM: i64 = -8_102;

  let scratch = Scratch::unseeded().await;
  let data = tempdir().unwrap();
  let down = Arc::new(StandInChat::new("road-a").down());
  let other = Arc::new(StandInChat::new("road-b").privating(ROOM, SECOND));
  let found = unrun(scratch.db(), DataRoot::new(data.path()), vec![down, other], deployment());
  let receiver = found.receiver.clone();
  let strict = receiver.strictly();

  found.web.linking(FIRST, ACCOUNT.to_string());

  assert!(private_room_found(&strict, ACCOUNT).await.is_err());
  assert_eq!(private_room_found(&receiver, ACCOUNT).await.unwrap(), None);

  found.web.linking(SECOND, ACCOUNT.to_string());

  assert_eq!(
    private_room_found(&strict, ACCOUNT).await.unwrap(),
    Some(ROOM),
    "another sender's one-to-one is found past the one not read"
  );

  let (one, two) = (PRIVATE, PRIVATE - 1);
  let kept = Scratch::unseeded().await;
  let down = Arc::new(StandInChat::new("road-a").down());
  let standing = unrun(kept.db(), DataRoot::new(data.path()), vec![down], deployment());
  let strict = standing.receiver.strictly();

  kept_private_to(&standing.receiver, one, ACCOUNT).await;
  assert_eq!(
    private_room_found(&strict, ACCOUNT).await.unwrap(),
    Some(one),
    "the only room kept stands"
  );

  kept_private_to(&standing.receiver, two, ACCOUNT).await;
  assert!(
    private_room_found(&strict, ACCOUNT).await.is_err(),
    "which of two stands turns on whether a service speaks there"
  );
}
