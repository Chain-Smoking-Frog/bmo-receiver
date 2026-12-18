//! What a chat service says happened to a message on its platform (docs/messages.md): its reactions, each listed
//! person's taking what the change gives them and, where the change is the whole set, the rest taken off; its
//! deletion there, which marks the message and keeps its words; and how many have read it, each service's newest
//! count standing and every service's counted together.

use std::sync::Arc;

use axum::http::StatusCode;
use bmo_chat_client::{
  ChatCapability, ChatReceiver, Deletion, ErrorCode, MessageReads, PersonReactions, ReactionChange,
  ReadChange,
};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::Room;
use bmo_receiver::roads::Road;
use serde_json::{Value, json};

use super::inbound;
use crate::integration::common::Scratch;
use crate::integration::common::queue::{Front, get, put, stood_on};
use crate::integration::common::units::{OWNER, StandInChat, Standing, standing};

const ROOM: i64 = -121;

async fn stood() -> (Scratch, tempfile::TempDir, Standing) {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").holding(&[ROOM]));
  let standing = standing(scratch.db(), DataRoot::new(data.path()), vec![chat]);

  (scratch, data, standing)
}

async fn said(standing: &Standing, message_id: i64, text: &str) {
  standing
    .receiver
    .message(&inbound(ROOM, message_id, 55, text), &Default::default(), Room::default())
    .await
    .unwrap();
}

fn change(message_id: i64, reactions: &[(Option<i64>, &[&str])], whole: bool) -> ReactionChange {
  ReactionChange {
    via: "road-a".into(),
    room_id: ROOM,
    message_id,
    stamp: None,
    reactions: reactions
      .iter()
      .map(|(person, emojis)| PersonReactions {
        person_id: *person,
        emojis: emojis.iter().map(|emoji| (*emoji).to_owned()).collect(),
      })
      .collect(),
    whole,
  }
}

async fn reactions(scratch: &Scratch, message_id: i64) -> Vec<String> {
  scratch
    .texts(&format!(
      r#"SELECT "by" || ' ' || "emoji" FROM "message_reactions" WHERE "chat_id" = {ROOM} AND "message_id" = {message_id} ORDER BY "by""#
    ))
    .await
}

#[tokio::test]
async fn a_reaction_change_sets_each_listed_persons_reaction_and_a_whole_one_takes_the_rest_off() {
  let (scratch, _data, standing) = stood().await;

  said(&standing, 1, "words").await;
  standing
    .receiver
    .reactions_changed(change(1, &[(Some(7), &["👍"]), (Some(8), &["❤"])], false))
    .await
    .unwrap();

  assert_eq!(reactions(&scratch, 1).await, ["7 👍", "8 ❤"]);

  // A person taking theirs off, and the account itself reacting under the provider's key.
  standing
    .receiver
    .reactions_changed(change(1, &[(Some(8), &[]), (None, &["🔥"])], false))
    .await
    .unwrap();

  assert_eq!(reactions(&scratch, 1).await, ["7 👍", "road-a 🔥"]);

  // The whole set: whoever it does not list has none.
  standing
    .receiver
    .reactions_changed(change(1, &[(Some(9), &["😂"])], true))
    .await
    .unwrap();

  assert_eq!(reactions(&scratch, 1).await, ["9 😂"]);

  let refused = standing
    .receiver
    .reactions_changed(change(99, &[(Some(7), &["👍"])], false))
    .await
    .unwrap_err();

  assert_eq!(refused.code, ErrorCode::NotFound);
}

#[tokio::test]
async fn a_message_deleted_on_the_platform_is_marked_and_keeps_its_words() {
  let (scratch, _data, standing) = stood().await;

  said(&standing, 2, "the words that went").await;
  standing
    .receiver
    .deleted(Deletion {
      via: "road-a".into(),
      room_id: ROOM,
      message_ids: vec![2, 404],
      stamps: vec![],
    })
    .await
    .unwrap();

  assert_eq!(
    scratch
      .texts(&format!(
        r#"SELECT "text" || ' ' || ("deleted_at" IS NOT NULL)::text FROM "messages" WHERE "chat_id" = {ROOM} AND "message_id" = 2"#
      ))
      .await,
    ["the words that went true"]
  );
}

#[tokio::test]
async fn a_message_known_by_another_number_is_found_by_who_sent_it_and_when() {
  let (scratch, _data, standing) = stood().await;
  let sent = inbound(ROOM, 3, 55, "said once");

  said(&standing, 3, "said once").await;
  standing
    .receiver
    .deleted(Deletion {
      via: "road-a".into(),
      room_id: ROOM,
      message_ids: vec![],
      stamps: vec![bmo_chat_client::MessageStamp {
        sender_id: 55,
        sent_at: sent.sent_at,
      }],
    })
    .await
    .unwrap();

  assert_eq!(
    scratch
      .texts(&format!(
        r#"SELECT ("deleted_at" IS NOT NULL)::text FROM "messages" WHERE "chat_id" = {ROOM} AND "message_id" = 3"#
      ))
      .await,
    ["true"]
  );
}

fn reads(via: &str, counts: &[(i64, u32)]) -> ReadChange {
  ReadChange {
    via: via.into(),
    room_id: ROOM,
    reads: counts
      .iter()
      .map(|(message_id, readers)| MessageReads {
        message_id: *message_id,
        stamp: None,
        readers: *readers,
      })
      .collect(),
  }
}

async fn read_count(standing: &Standing, telling: &[&str], message_id: i64) -> Option<i64> {
  let telling: Vec<String> = telling.iter().map(|key| (*key).to_owned()).collect();

  bmo_receiver::receiver::reads::readers(standing.receiver.db(), ROOM, message_id, &telling)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_read_count_stands_newest_per_service_and_every_services_are_counted_together() {
  let (scratch, _data, standing) = stood().await;

  let telling = ["road-a", "road-b"];

  said(&standing, 1, "read by some").await;
  said(&standing, 2, "read by none told").await;
  assert_eq!(read_count(&standing, &telling, 1).await, None, "no service told a count");

  standing.receiver.reads_changed(reads("road-a", &[(1, 1), (99, 4)])).await.unwrap();
  assert_eq!(read_count(&standing, &telling, 1).await, Some(1));
  standing.receiver.reads_changed(reads("road-a", &[(1, 3)])).await.unwrap();
  assert_eq!(
    read_count(&standing, &telling, 1).await,
    Some(3),
    "the newest count of a service stands"
  );
  standing.receiver.reads_changed(reads("road-b", &[(1, 2), (2, 0)])).await.unwrap();

  assert_eq!(
    read_count(&standing, &telling, 1).await,
    Some(5),
    "every service's count is counted together"
  );
  assert_eq!(
    read_count(&standing, &telling, 2).await,
    Some(0),
    "nought told stands apart from none told"
  );
  assert_eq!(
    scratch
      .texts(&format!(r#"SELECT "message_id"::text FROM "message_read_counts" WHERE "chat_id" = {ROOM} AND "message_id" = 99"#))
      .await,
    Vec::<String>::new(),
    "a message the room does not hold keeps nothing"
  );
}

#[tokio::test]
async fn a_private_rooms_message_counts_the_records_own_mark_and_none_of_its_services() {
  let scratch = Scratch::new().await;
  // The owner's one-to-one, kept his by the seed: the one who reads there is the account himself, so the room is
  // counted on the record's own mark alone and no service's tell of it counts (`docs/messages.md`, 「Read counts」).
  let road = Arc::new(StandInChat::new("road-a").canning(&[ChatCapability::ReadCounts]).holding(&[OWNER]));
  let front = stood_on(&scratch, OWNER, vec![road]).await;
  let receiver = front.receiver();

  handed(&front, "road-a", OWNER, 1).await;
  receiver
    .reads_changed(ReadChange {
      via: "road-a".into(),
      room_id: OWNER,
      reads: vec![MessageReads {
        message_id: 1,
        stamp: None,
        readers: 3,
      }],
    })
    .await
    .unwrap();

  assert_eq!(
    shown(&front, OWNER, 1).await,
    Value::Null,
    "the service's tell is not the private room's count"
  );

  bmo_receiver::receiver::platform::read_count(receiver.db(), OWNER, 1, Road::Record.key(), 1)
    .await
    .unwrap();

  assert_eq!(
    shown(&front, OWNER, 1).await,
    json!(1),
    "the record's own mark stands, the service's counted for nothing"
  );
}

#[tokio::test]
async fn a_read_count_named_by_the_number_a_service_gave_its_copy_counts_the_kept_message() {
  let (scratch, _data, standing) = stood().await;

  said(&standing, 5, "carried there").await;
  scratch
    .run(
      r#"INSERT INTO "room_deliveries" ("chat_id", "message_id", "provider", "provider_message_id", "delivered_at")
         VALUES ($1, 5, 'road-b', 7005, 1)"#,
      vec![ROOM.into()],
    )
    .await;
  standing.receiver.reads_changed(reads("road-b", &[(7005, 2)])).await.unwrap();

  assert_eq!(read_count(&standing, &["road-b"], 5).await, Some(2));
}

/// The room the Teams service holds: a number a chat service's room space gives, outside the record's own.
const TEAMS_ROOM: i64 = -8_000_000_000_012;
/// The room the KakaoTalk service holds, and a line's number there: the service's own log number, which the
/// receiver keeps the line under.
const KAKAO_ROOM: i64 = -9_000_000_000_001;
const KAKAO_LOG: i64 = 7_340_259_981_351;

// A line handed over on the service `via`, kept under its number there.
async fn handed(front: &Front, via: &str, room: i64, message: i64) {
  let mut said = inbound(room, message, 55, "words");
  said.via = via.to_owned();
  front.receiver().message(&said, &Default::default(), Room::default()).await.unwrap();
}

async fn shown(front: &Front, room: i64, message: i64) -> Value {
  let (status, read) = get(front, &format!("/rooms/{room}/messages/{message}")).await;

  assert_eq!(status, StatusCode::OK, "{read}");

  read["readCount"].clone()
}

#[tokio::test]
async fn a_service_that_no_longer_tells_reads_counts_for_nothing_on_the_console() {
  let scratch = Scratch::new().await;
  // Teams told counts from its members' consumption horizons until it stopped: what it told last stays beside the
  // message, and the service declares no read counts now (`docs/messages.md`, 「Read counts」).
  let teams = Arc::new(StandInChat::new("teams").holding(&[TEAMS_ROOM]));
  let front = stood_on(&scratch, OWNER, vec![teams]).await;
  let receiver = front.receiver();

  handed(&front, "teams", TEAMS_ROOM, 1195).await;
  receiver
    .reads_changed(ReadChange {
      via: "teams".into(),
      room_id: TEAMS_ROOM,
      reads: vec![MessageReads {
        message_id: 1195,
        stamp: None,
        readers: 3,
      }],
    })
    .await
    .unwrap();

  assert_eq!(
    bmo_receiver::receiver::reads::readers(receiver.db(), TEAMS_ROOM, 1195, &["teams".to_owned()])
      .await
      .unwrap(),
    Some(3),
    "what the service told last still stands beside the message"
  );
  assert_eq!(shown(&front, TEAMS_ROOM, 1195).await, Value::Null, "no service of the room tells reads");
}

#[tokio::test]
async fn a_line_under_its_kakao_log_number_shows_its_newest_count_and_every_telling_services_together() {
  let scratch = Scratch::new().await;
  let kakao = Arc::new(
    StandInChat::new("kakaotalk")
      .canning(&[ChatCapability::ReadCounts])
      .holding(&[KAKAO_ROOM]),
  );
  let other =
    Arc::new(StandInChat::new("road-b").canning(&[ChatCapability::ReadCounts]).holding(&[KAKAO_ROOM]));
  let front = stood_on(&scratch, OWNER, vec![kakao, other]).await;
  let receiver = front.receiver();

  handed(&front, "kakaotalk", KAKAO_ROOM, KAKAO_LOG).await;
  assert_eq!(shown(&front, KAKAO_ROOM, KAKAO_LOG).await, Value::Null, "no service told a count");

  let change = |via: &str, readers: u32| ReadChange {
    via: via.into(),
    room_id: KAKAO_ROOM,
    reads: vec![MessageReads {
      message_id: KAKAO_LOG,
      stamp: None,
      readers,
    }],
  };

  receiver.reads_changed(change("kakaotalk", 2)).await.unwrap();
  assert_eq!(shown(&front, KAKAO_ROOM, KAKAO_LOG).await, json!(2));

  receiver.reads_changed(change("kakaotalk", 3)).await.unwrap();
  assert_eq!(
    shown(&front, KAKAO_ROOM, KAKAO_LOG).await,
    json!(3),
    "the newest count of a service stands"
  );

  receiver.reads_changed(change("road-b", 1)).await.unwrap();
  assert_eq!(
    shown(&front, KAKAO_ROOM, KAKAO_LOG).await,
    json!(4),
    "every telling service of the room counts together"
  );

  // A service the room no longer chooses is no longer one of its roads, so its count is not the room's.
  put(&front, &format!("/rooms/{KAKAO_ROOM}/providers"), json!({ "providers": ["kakaotalk"] })).await;

  assert_eq!(
    shown(&front, KAKAO_ROOM, KAKAO_LOG).await,
    json!(3),
    "a service the room does not choose counts for nothing"
  );
}

#[tokio::test]
async fn a_count_named_by_the_kakao_number_of_a_kept_sends_copy_shows_on_the_kept_message() {
  let scratch = Scratch::new().await;
  let kakao = Arc::new(
    StandInChat::new("kakaotalk")
      .canning(&[ChatCapability::ReadCounts])
      .holding(&[KAKAO_ROOM]),
  );
  let front = stood_on(&scratch, OWNER, vec![kakao]).await;

  scratch.message(KAKAO_ROOM, -1, 55).await;
  scratch
    .run(
      r#"INSERT INTO "room_deliveries" ("chat_id", "message_id", "provider", "provider_message_id", "delivered_at")
         VALUES ($1, -1, 'kakaotalk', $2, 1)"#,
      vec![KAKAO_ROOM.into(), KAKAO_LOG.into()],
    )
    .await;
  front
    .receiver()
    .reads_changed(ReadChange {
      via: "kakaotalk".into(),
      room_id: KAKAO_ROOM,
      reads: vec![MessageReads {
        message_id: KAKAO_LOG,
        stamp: None,
        readers: 2,
      }],
    })
    .await
    .unwrap();

  assert_eq!(shown(&front, KAKAO_ROOM, -1).await, json!(2));
}
