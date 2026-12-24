//! A room's avatar switch (docs/receiver.md, 「A room's avatar switch」): off for a room never set, set by whoever
//! governs the room and read back in the room; with it off nothing speaks in a person's account there and with it on
//! the avatar voice answers as before; the wake, a send's refusal and the room's answerers say the same.

use std::sync::Arc;

use axum::http::StatusCode;
use bmo_chat_client::{ChatModeStanding, ChatVoice};
use bmo_receiver::chat::reply::{OutgoingReply, Speaking, Voiceless, send_reply, speaking};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::listings::Asked;
use bmo_receiver::receiver::figures::answerers;
use bmo_receiver::receiver::listening::listens;
use bmo_receiver::receiver::{Context, Inbound, Room, rows};
use serde_json::json;

use crate::integration::common::Scratch;
use crate::integration::common::helpers::voices;
use crate::integration::common::queue::{Front, added_room_by, get, post, put, stood_on, stood_waking};
use crate::integration::common::units::{
  AGENT, OWNER, OWNERS_ACCOUNT, StandInChat, owned_by, registration, standing, woken,
};

// A room the service reads through a person's account alone, and one it reads with an account of its own.
const ROOM: i64 = -100;
const BOT_ROOM: i64 = -200;
// The administrator's account, which governs a room it added.
const ADMIN: &str = "90";

// The service, holding both rooms, stating the voices each is read by.
fn road() -> Arc<StandInChat> {
  let road = Arc::new(
    StandInChat::new("road-a")
      .holding(&[ROOM, BOT_ROOM])
      .owners(OWNER)
      .room_moding(ROOM, &[ChatVoice::HumanReader, ChatVoice::HumanAvatar])
      .room_moding(BOT_ROOM, &[ChatVoice::BotAccount, ChatVoice::HumanReader, ChatVoice::HumanAvatar]),
  );

  road.moding(ChatVoice::BotAccount, ChatModeStanding::Active);
  road.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);
  road
}

#[tokio::test]
async fn the_switch_is_off_until_someone_who_governs_the_room_turns_it_on() {
  let scratch = Scratch::new().await;
  let front = stood_on(&scratch, OWNER, vec![road()]).await;

  front.standing.web.admin(ADMIN.to_owned());

  let (status, added) =
    added_room_by(&front, ADMIN.parse().unwrap(), json!({ "provider": "road-a", "roomId": ROOM })).await;

  assert_eq!(status, StatusCode::CREATED, "{added}");
  assert_eq!(added["avatarMode"], json!(false), "a room added starts with it off");
  assert_eq!(get(&front, &format!("/rooms/{ROOM}")).await.1["avatarMode"], json!(false));

  let path = format!("/rooms/{ROOM}/avatar-mode");
  let (status, set) = put(&front, &format!("{path}?by={ADMIN}"), json!({ "avatarMode": true })).await;

  assert_eq!((status, set), (StatusCode::OK, json!({ "avatarMode": true })));
  assert_eq!(get(&front, &format!("/rooms/{ROOM}")).await.1["avatarMode"], json!(true));

  let (status, _) = put(&front, &format!("{path}?by={ADMIN}"), json!({ "avatarMode": "on" })).await;

  assert_eq!(status, StatusCode::BAD_REQUEST, "a switch that is no boolean is refused");

  let (status, refused) = put(&front, &format!("{path}?by=7"), json!({ "avatarMode": false })).await;

  assert_eq!(
    (status, refused["code"].as_str()),
    (StatusCode::FORBIDDEN, Some("not-room-leader")),
    "{refused}"
  );
  assert_eq!(
    get(&front, &format!("/rooms/{ROOM}")).await.1["avatarMode"],
    json!(true),
    "left as it was"
  );

  put(&front, &format!("{path}?by={ADMIN}"), json!({ "avatarMode": false })).await;
  assert_eq!(get(&front, &format!("/rooms/{ROOM}")).await.1["avatarMode"], json!(false));
}

#[tokio::test]
async fn a_room_read_through_a_persons_account_is_answered_in_it_only_with_the_switch_on() {
  let scratch = Scratch::new().await;
  let road = road();
  let front = stood_on(&scratch, OWNER, vec![road.clone()]).await;
  let receiver = front.receiver();
  let answer = || OutgoingReply {
    agent: Some("agent-b".to_owned()),
    chat_id: ROOM,
    text: "hello".to_owned(),
    via: Some("road-a".to_owned()),
    ..OutgoingReply::default()
  };

  front
    .standing
    .agency
    .registering(vec![owned_by(registration("agent-b", "Agent B", vec!["agent-b"], None), 88)]);

  // Off: the agent has no voice in the room, and a line of the receiver's own goes in no person's voice.
  let unsent = send_reply(&receiver, &answer()).await.unwrap_err();

  assert!(!unsent.may_have_gone && unsent.reason.contains("avatar switch off"), "{unsent:?}");
  receiver.speech().kept(ROOM, "the receiver's own line", None, None, None).await.unwrap();
  assert_eq!(voices(&road), vec![None], "nothing went in the avatar voice");

  // On: the agent answers in its owner's account, and the receiver's line in the avatar voice.
  bmo_receiver::roads::avatar::set(receiver.db(), ROOM, true, 1).await.unwrap();

  assert!(send_reply(&receiver, &answer()).await.is_ok());
  receiver.speech().kept(ROOM, "the receiver's own line", None, None, None).await.unwrap();

  let sent: Vec<(Option<ChatVoice>, Option<i64>)> =
    road.sent().iter().map(|held| (held.mode, held.account_id)).collect();

  assert_eq!(sent[1], (Some(ChatVoice::HumanAvatar), Some(88)), "{sent:?}");
  assert_eq!(sent[2].0, Some(ChatVoice::HumanAvatar), "{sent:?}");
}

// The service holding a room it reads through a person's account alone, naming the room's agent as an account it
// holds, and an owned agent that is none of the room's accounts.
fn room_agent_road() -> Arc<StandInChat> {
  let road = Arc::new(
    StandInChat::new("road-a")
      .holding(&[ROOM])
      .agent_in(ROOM, 6_161)
      .room_moding(ROOM, &[ChatVoice::HumanReader, ChatVoice::HumanAvatar]),
  );

  road.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);
  road
}

fn inbound(chat_id: i64, message_id: i64, text: &str) -> Inbound {
  Inbound {
    chat_id,
    message_id,
    sender_id: Some(OWNER),
    sender_name: "tester".into(),
    sent_at: 1_760_000_000,
    text: text.into(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via: "road-a".into(),
    mode: Some("bot-account".into()),
    via_reader: None,
    agents_own: None,
    reader_account: None,
    album: None,
  }
}

#[tokio::test]
async fn an_agent_named_in_a_room_is_woken_there_only_with_the_switch_on() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let standing = woken(standing(scratch.db(), DataRoot::new(data.path()), vec![room_agent_road()]));
  let room = Room {
    identity: Some(7),
    private_to: None,
    sealed: false,
  };

  rows::allow_chat(scratch.db(), ROOM).await.unwrap();
  standing
    .agency
    .registering(vec![owned_by(registration("agent-d", "Agent D", vec!["dee"], None), OWNERS_ACCOUNT)]);
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, 'agent-d')"#,
      vec![ROOM.into()],
    )
    .await;

  standing
    .receiver
    .message(&inbound(ROOM, 1, "dee, look"), &Context::default(), room)
    .await
    .unwrap();
  assert!(standing.taken.handed().is_empty(), "off: no round: {:?}", standing.taken.handed());

  bmo_receiver::roads::avatar::set(scratch.db(), ROOM, true, 1).await.unwrap();
  standing
    .receiver
    .message(&inbound(ROOM, 2, "dee, look again"), &Context::default(), room)
    .await
    .unwrap();

  let handed: Vec<(String, i64)> = standing
    .taken
    .handed()
    .into_iter()
    .map(|round| (round.agent, round.message_id))
    .collect();

  assert_eq!(handed, [("agent-d".to_owned(), 2)], "on: the call is handed");
}

#[tokio::test]
async fn an_agent_holding_the_account_a_room_is_read_through_speaks_in_it_only_with_the_switch_on() {
  let scratch = Scratch::new().await;
  let front = stood_on(&scratch, OWNER, vec![room_agent_road()]).await;
  let receiver = front.receiver();
  let mut holder = registration("agent-c", "Agent C", vec!["agent-c"], None);

  holder.row.insert(
    "accounts".to_owned(),
    json!([{ "service": "road-a", "number": "6161", "secret": "a-bot" }]),
  );
  front.standing.agency.registering(vec![holder]);

  assert_eq!(
    speaking(&receiver, "road-a", "agent-c", ROOM, Asked::Send).await.unwrap(),
    Speaking::Voiceless(Voiceless::AvatarOff)
  );

  bmo_receiver::roads::avatar::set(receiver.db(), ROOM, true, 1).await.unwrap();

  assert_eq!(
    speaking(&receiver, "road-a", "agent-c", ROOM, Asked::Send).await.unwrap(),
    Speaking::Service(Some(ChatVoice::HumanAvatar))
  );
}

#[tokio::test]
async fn an_agents_send_to_a_room_with_the_switch_off_is_refused_and_nothing_reaches_the_service() {
  let scratch = Scratch::new().await;
  let road = road();
  let front = stood_on(&scratch, OWNER, vec![road.clone()]).await;
  let mut agent = owned_by(registration("agent-b", "Agent B", vec!["agent-b"], None), 88);

  agent.row.insert("role".to_owned(), json!("chat"));
  front.standing.agency.registering(vec![agent]);
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, 'agent-b')"#,
      vec![ROOM.into()],
    )
    .await;

  let (status, answer) = post(
    &front,
    "/sends",
    json!({
      "asker": { "room": ROOM, "agentName": "agent-b", "by": format!("chat:{ROOM}") },
      "tool": "pin",
      "input": { "chat": ROOM, "message": 1, "unpin": false },
    }),
  )
  .await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert!(
    answer["refusal"].as_str().is_some_and(|refusal| refusal.contains("avatar switch off")),
    "{answer}"
  );
  assert!(road.sent().is_empty(), "nothing went: {:?}", road.sent());
}

#[tokio::test]
async fn the_answerers_say_the_switch_when_it_is_what_keeps_the_owners_account_from_a_room() {
  let scratch = Scratch::new().await;
  let front = stood_on(&scratch, OWNER, vec![road()]).await;
  let path = format!("/rooms/{ROOM}/answerers");

  front.standing.web.admin(ADMIN.to_owned());
  added_room_by(&front, ADMIN.parse().unwrap(), json!({ "provider": "road-a", "roomId": ROOM })).await;
  front
    .standing
    .agency
    .registering(vec![owned_by(registration("agent-b", "Agent B", vec!["agent-b"], None), 88)]);
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, 'agent-b')"#,
      vec![ROOM.into()],
    )
    .await;

  let (status, off) = get(&front, &path).await;
  let agent = &off["items"][0];

  assert_eq!(status, StatusCode::OK, "{off}");
  assert_eq!(
    (
      off["ownerVoice"]["code"].as_str(),
      off["ownerVoice"]["provider"].as_str(),
      off["ownerVoice"]["reason"].clone()
    ),
    (Some("avatar-off"), Some("road-a"), json!(null)),
    "{off}"
  );
  assert_eq!(
    (agent["voice"].as_str(), agent["voiceless"].as_str()),
    (Some("none"), Some("avatar-off")),
    "{off}"
  );

  bmo_receiver::roads::avatar::set(scratch.db(), ROOM, true, 1).await.unwrap();

  let (_, on) = get(&front, &path).await;

  assert_eq!(on["ownerVoice"], json!(null), "{on}");
  assert_eq!(on["items"][0]["voice"], "owner-account", "{on}");
}

// The account a room is added through, other than the administrator who adds it and turns its switch on.
const THROUGH: i64 = 91;

async fn added_through_and_switched_on(front: &Front) {
  front.standing.web.admin(ADMIN.to_owned());

  let body = json!({ "provider": "road-a", "roomId": ROOM, "accountId": THROUGH });
  let (status, added) = added_room_by(front, ADMIN.parse().unwrap(), body).await;

  assert_eq!(status, StatusCode::CREATED, "{added}");
  rows::deny_chat(front.receiver().db(), ROOM).await.unwrap();
  assert!(!listens(front.receiver().db(), ROOM).await.unwrap());

  let path = format!("/rooms/{ROOM}/avatar-mode?by={ADMIN}");
  let (status, set) = put(front, &path, json!({ "avatarMode": true })).await;

  assert_eq!((status, set), (StatusCode::OK, json!({ "avatarMode": true })));
}

#[tokio::test]
async fn turning_the_switch_on_names_the_adding_accounts_supervisor_and_a_call_by_name_reaches_it() {
  let scratch = Scratch::new().await;
  let front = stood_waking(&scratch, vec![room_agent_road()]).await;

  front.standing.agency.registering(vec![
    owned_by(registration("agent-b", "Agent B", vec!["bee"], None), ADMIN.parse().unwrap()),
    owned_by(registration("agent-d", "Agent D", vec!["dee"], None), THROUGH),
  ]);
  added_through_and_switched_on(&front).await;

  let db = scratch.db();

  assert_eq!(answerers(db, ROOM).await.unwrap(), ["agent-d"]);
  assert!(listens(db, ROOM).await.unwrap());

  let room = Room {
    identity: Some(7),
    private_to: None,
    sealed: false,
  };

  front
    .receiver()
    .message(&inbound(ROOM, 1, "dee, look"), &Context::default(), room)
    .await
    .unwrap();

  let handed: Vec<String> = front.standing.taken.handed().into_iter().map(|round| round.agent).collect();

  assert_eq!(handed, ["agent-d"]);
}

#[tokio::test]
async fn turning_the_switch_on_leaves_the_supervisors_a_room_already_names() {
  let scratch = Scratch::new().await;
  let front = stood_on(&scratch, OWNER, vec![room_agent_road()]).await;

  front.standing.agency.registering(vec![
    owned_by(registration("agent-b", "Agent B", vec!["bee"], None), 88),
    owned_by(registration("agent-d", "Agent D", vec!["dee"], None), THROUGH),
  ]);
  rows::add_supervisor(scratch.db(), ROOM, "agent-b").await.unwrap();
  added_through_and_switched_on(&front).await;

  assert_eq!(answerers(scratch.db(), ROOM).await.unwrap(), ["agent-b"]);
  assert!(listens(scratch.db(), ROOM).await.unwrap());
}

#[tokio::test]
async fn turning_the_switch_on_never_names_another_accounts_default_answerer() {
  let scratch = Scratch::new().await;
  let front = stood_on(&scratch, OWNER, vec![room_agent_road()]).await;

  front
    .standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![AGENT], None)]);
  added_through_and_switched_on(&front).await;

  assert!(answerers(scratch.db(), ROOM).await.unwrap().is_empty());
  assert!(listens(scratch.db(), ROOM).await.unwrap());
}

#[tokio::test]
async fn turning_the_switch_on_names_nobody_where_the_service_takes_no_owners_account() {
  let scratch = Scratch::new().await;
  let road = Arc::new(StandInChat::new("road-a").holding(&[ROOM]).agent_in(ROOM, 6_161));
  let front = stood_on(&scratch, OWNER, vec![road]).await;

  front
    .standing
    .agency
    .registering(vec![owned_by(registration("agent-d", "Agent D", vec!["dee"], None), THROUGH)]);
  added_through_and_switched_on(&front).await;

  assert!(answerers(scratch.db(), ROOM).await.unwrap().is_empty());
  assert!(!listens(scratch.db(), ROOM).await.unwrap());
}
