//! A live voice talk (docs/messages.md, 「The live talk」): a part kept as the person's voice message and handed to
//! the room's agents with no answer waited on, who spoke it, and a voice claimed by its speaker.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt;

use bmo_receiver::chat::live;
use bmo_receiver::chat::talk_report::{self, Sending};
use bmo_receiver::now_ms;
use bmo_receiver::receiver::rows;
use bmo_receiver::roads::providers;
use room_calls::sends::Asker;

use crate::integration::common::helpers::until;
use crate::integration::common::queue::{Front, TOKEN, get, post, put, remove, stood_on};
use crate::integration::common::units::{AGENT, OWNERS_ACCOUNT, StandInChat, registration};
use crate::integration::common::{Scratch, kept_private_to};

const ROOM: i64 = -600;
const OTHER: i64 = -601;

// A front whose `ROOM` is the default answerer's own room.
async fn front() -> (Scratch, Front) {
  let scratch = Scratch::new().await;
  let front = stood_on(&scratch, 0, vec![Arc::new(StandInChat::new("road-a").holding(&[OTHER]))]).await;

  for (sql, values) in [
    (
      r#"INSERT INTO "provider_users" ("provider", "user_id", "sender_id") VALUES ('record', $1, -91) ON CONFLICT DO NOTHING"#,
      vec![AGENT.into()],
    ),
    (
      r#"INSERT INTO "provider_rooms" ("provider", "room_id", "chat_id", "title") VALUES ('record', $2, $1, 'own')"#,
      vec![ROOM.into(), AGENT.into()],
    ),
  ] {
    scratch.run(sql, values).await;
  }

  for room in [ROOM, OTHER] {
    rows::allow_chat(scratch.db(), room).await.unwrap();
    scratch
      .run(
        r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES ($1, 'a room')"#,
        vec![room.into()],
      )
      .await;
  }

  front
    .standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![AGENT], None)]);

  (scratch, front)
}

async fn deleted(front: &Front, room: i64, account: i64, since: i64) -> StatusCode {
  let request = Request::builder()
    .method(Method::DELETE)
    .uri(format!("/rooms/{room}/live-talks"))
    .header("authorization", format!("Bearer {TOKEN}"))
    .header("content-type", "application/json")
    .body(Body::from(json!({ "account": account, "since": since }).to_string()))
    .unwrap();

  front.routes.clone().oneshot(request).await.unwrap().status()
}

async fn opened(front: &Front, room: i64) -> (StatusCode, Value) {
  let body = json!({ "account": OWNERS_ACCOUNT, "name": "Someone", "since": 0 });

  post(front, &format!("/rooms/{room}/live-talks"), body).await
}

// A voice as the engine tells it, sure of and done with a recognised one and an unrecognised one.
fn speaker(key: Option<&str>, unknown: Option<i64>, number: i64, utterance: u64) -> Value {
  json!({
    "key": key, "unknown": unknown, "number": number, "voices": 1, "utterance": utterance,
    "settled": true, "sure": key.is_some(),
  })
}

fn said(text: &str, speaker: Option<Value>) -> Value {
  json!({ "type": "part", "id": 1, "text": text, "from": 0, "to": 33_600, "more": false, "timings": {}, "speaker": speaker })
}

// A part posted to a talk of the room with these further form fields.
async fn sent(
  front: &Front,
  room: i64,
  talk: &str,
  heard: &Value,
  fields: &[(&str, &str)],
) -> (StatusCode, Value) {
  let heard = heard.to_string();
  let mut all = vec![("part", heard.as_str())];

  all.extend_from_slice(fields);
  posted(front, room, "live-parts", talk, &all).await
}

// A recording posted to a talk of the room with these form fields.
async fn posted(
  front: &Front,
  room: i64,
  route: &str,
  talk: &str,
  fields: &[(&str, &str)],
) -> (StatusCode, Value) {
  let part = |name: &str, value: &str| {
    format!("--line\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
  };
  let fields: String = fields.iter().map(|(name, value)| part(name, value)).collect();
  let body = format!(
    "{}{fields}--line\r\ncontent-disposition: form-data; name=\"file\"; filename=\"part.wav\"\r\n\
     content-type: audio/wav\r\n\r\nRIFF-sound\r\n--line--\r\n",
    part("talk", talk),
  );
  let request = Request::post(format!("/rooms/{room}/{route}"))
    .header("authorization", format!("Bearer {TOKEN}"))
    .header("content-type", "multipart/form-data; boundary=line")
    .body(Body::from(body))
    .unwrap();
  let answer = front.routes.clone().oneshot(request).await.unwrap();
  let status = answer.status();
  let bytes = axum::body::to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

// One part kept in the room's talk, its message's number.
async fn part(front: &Front, room: i64, heard: Value) -> i64 {
  assert_eq!(opened(front, room).await.0, StatusCode::OK);

  let (status, answer) = sent(front, room, &format!("{room}-0"), &heard, &[]).await;

  assert_eq!(status, StatusCode::OK, "{answer}");

  answer["messageId"].as_i64().expect("a kept part")
}

async fn claim_as(front: &Front, agent: &str, message: i64, name: Option<&str>) -> (StatusCode, Value) {
  let asker = Asker {
    room: Some(ROOM),
    agent_name: Some(agent.to_owned()),
    by: Some(format!("chat:{ROOM}")),
    ..Asker::default()
  };

  put(
    front,
    &format!("/rooms/{ROOM}/live-parts/{message}/claim"),
    json!({ "asker": asker, "name": name }),
  )
  .await
}

async fn claim(front: &Front, message: i64, name: Option<&str>) -> (StatusCode, Value) {
  claim_as(front, AGENT, message, name).await
}

// The room's standing lines in order: their words or what was heard, and the kind each stands under.
async fn lines(scratch: &Scratch) -> Vec<String> {
  scratch
    .texts(
      r#"SELECT concat_ws('|', COALESCE("transcript", "text"), "kind") FROM "messages"
         WHERE "chat_id" = -600 AND "deleted_at" IS NULL ORDER BY "sent_at", "message_id""#,
    )
    .await
}

async fn session_line(front: &Front, message: i64) -> String {
  let message = rows::message(front.receiver().db(), ROOM, message, "record").await.unwrap().unwrap();
  let receiver = front.receiver();
  let lines = bmo_receiver::chat::shape::Reading {
    receiver: &receiver,
  }
  .lines(&[message])
  .await
  .unwrap();

  lines[0].clone()
}

// An account other than the sender's, shown as `Mina`.
async fn another_account(scratch: &Scratch) {
  scratch
    .run(
      r#"INSERT INTO "provider_users" ("provider", "user_id", "sender_id") VALUES ('record', 'account:7', 777)"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "people_names" ("sender_id", "name", "named_at") VALUES (777, 'Mina', 0)"#,
      vec![],
    )
    .await;
}

async fn shown(scratch: &Scratch) -> Vec<String> {
  scratch
    .texts(
      r#"SELECT concat_ws('|', "sender_id", "sender_name", COALESCE("heard_speaker", '-'), COALESCE("heard_unknown"::text, '-'))
         FROM "messages" WHERE "chat_id" = -600 AND "transcript" IS NOT NULL"#,
    )
    .await
}

fn learned(front: &Front) -> Vec<(String, Vec<u64>, bool)> {
  front
    .standing
    .voice
    .learnings
    .lock()
    .unwrap()
    .iter()
    .map(|(key, talk, numbers, consent)| {
      assert_eq!(talk, &format!("{ROOM}-0"));

      (key.clone(), numbers.clone(), consent.is_some())
    })
    .collect()
}

async fn links(scratch: &Scratch) -> Vec<String> {
  scratch
    .texts(
      r#"SELECT concat_ws('|', "print_key", "account", "agent") FROM "voice_links" ORDER BY "print_key""#,
    )
    .await
}

#[tokio::test]
async fn a_part_is_kept_as_said_and_wakes_the_room_and_its_line_says_how_it_was_said() {
  let (scratch, front) = front().await;
  let first = part(&front, ROOM, said("what time is it", None)).await;
  let mut heard = said("and the date", None);

  heard["more"] = json!(true);
  heard["afterMs"] = json!(700);

  let cut = json!({ "messageId": 4, "seconds": 1.25 }).to_string();
  let (status, answer) = sent(&front, ROOM, &format!("{ROOM}-0"), &heard, &[("cut", &cut)]).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(lines(&scratch).await, ["what time is it|live", "and the date|live"]);
  assert_eq!(front.standing.waking.woken().len(), 2);
  assert!(front.standing.hearing.asked.lock().unwrap().is_empty(), "a part is not heard again");

  let line = session_line(&front, first).await;

  assert!(line.starts_with(&format!("[chat:{ROOM}][voice][user:")), "{line}");
  assert!(line.contains("[audio:2.1s][live][time:"), "{line}");

  let line = session_line(&front, answer["messageId"].as_i64().unwrap()).await;

  assert!(line.contains("[audio:2.1s][live][after:0.7s][more][time:"), "{line}");
  assert!(
    line.ends_with(": and the date\ncut: he spoke over your message 4 after 1.2s of it"),
    "{line}"
  );
}

// A sound of these names posted to the room's talk, its message's number.
async fn heard_sound(front: &Front, names: &[&str]) -> i64 {
  let labels: Vec<Value> =
    names.iter().map(|name| json!({ "name": name, "code": "dog", "score": 0.5 })).collect();
  let sound = json!({ "type": "sound", "id": 1, "from": 0, "to": 16_000, "sounds": labels }).to_string();
  let talk = format!("{ROOM}-0");
  let (status, answer) = posted(front, ROOM, "live-sounds", &talk, &[("sound", &sound)]).await;

  assert_eq!(status, StatusCode::OK, "{answer}");

  answer["messageId"].as_i64().expect("a kept sound")
}

#[tokio::test]
async fn a_sound_soon_after_a_part_wakes_the_room_and_is_never_transcribed() {
  let (scratch, front) = front().await;

  part(&front, ROOM, said("listen to this", None)).await;

  let sound = heard_sound(&front, &["Dog", "Bark"]).await;

  assert_eq!(front.standing.waking.woken().len(), 2);
  assert!(front.standing.hearing.asked.lock().unwrap().is_empty(), "a sound is not heard as words");
  assert_eq!(lines(&scratch).await, ["listen to this|live", "sound: Dog, Bark|live-sound"]);

  let line = session_line(&front, sound).await;

  assert!(line.ends_with(": sound: Dog, Bark"), "{line}");

  let (status, message) = get(&front, &format!("/rooms/{ROOM}/messages/{sound}")).await;

  assert_eq!(status, StatusCode::OK, "{message}");
  assert_eq!(
    message["sounds"][1],
    json!({ "name": "Bark", "code": "dog", "score": 0.5 }),
    "{message}"
  );
}

#[tokio::test]
async fn a_sound_long_after_his_words_wakes_nobody_and_goes_once_under_the_next_part() {
  let (scratch, front) = front().await;
  assert_eq!(opened(&front, ROOM).await.0, StatusCode::OK);

  let early = heard_sound(&front, &["Knock"]).await;
  let first = part(&front, ROOM, said("one", None)).await;

  assert!(
    session_line(&front, first)
      .await
      .contains(&format!("sound heard before it: Knock (message {early})"))
  );
  let aged =
    r#"UPDATE "messages" SET "sent_at" = "sent_at" - 60000, "live" = ("live"::jsonb - 'endedAt')::text"#;

  scratch.run(aged, vec![]).await;

  let late = heard_sound(&front, &["Dog"]).await;

  assert_eq!(front.standing.waking.woken().len(), 1, "neither sound woke the room");

  // The talk opened again by the same name keeps what waits.
  let next = part(&front, ROOM, said("two", None)).await;
  let after = part(&front, ROOM, said("three", None)).await;
  let line = session_line(&front, next).await;

  assert!(line.ends_with(&format!(": two\nsound heard before it: Dog (message {late})")), "{line}");
  assert!(!line.contains(&format!("(message {early})")), "{line}");
  assert!(!session_line(&front, after).await.contains("sound heard"));
}

#[tokio::test]
async fn silence_and_passing_words_leave_nothing() {
  let (scratch, front) = front().await;

  assert_eq!(opened(&front, ROOM).await.0, StatusCode::OK);

  for text in ["  ", "Mhm, yeah."] {
    let (status, answer) =
      sent(&front, ROOM, &format!("{ROOM}-0"), &said(text, None), &[("passing", "mhm,yeah")]).await;

    assert_eq!((status, &answer["messageId"]), (StatusCode::OK, &Value::Null), "{answer}");
  }

  assert!(lines(&scratch).await.is_empty());
  assert!(front.standing.waking.woken().is_empty());
}

#[tokio::test]
async fn only_the_held_talk_of_the_speakers_own_room_takes_a_part() {
  let (scratch, front) = front().await;
  let talk = format!("{ROOM}-0");

  kept_private_to(&front.receiver(), OTHER, OWNERS_ACCOUNT + 1).await;
  assert_ne!(opened(&front, OTHER).await.0, StatusCode::OK);
  assert_eq!(sent(&front, ROOM, &talk, &said("unopened", None), &[]).await.1["code"], "no-talk");
  assert_eq!(opened(&front, ROOM).await.0, StatusCode::OK);

  // Another room's talk is named in vain, and another account lets go of nothing.
  let (status, _) = sent(&front, OTHER, &talk, &said("elsewhere", None), &[]).await;

  assert_ne!(status, StatusCode::OK);
  assert_eq!(
    sent(&front, ROOM, &talk, &said("another's", None), &[("account", "99")]).await.0,
    StatusCode::OK,
    "the talk's own account speaks its parts"
  );
  deleted(&front, ROOM, OWNERS_ACCOUNT + 1, 0).await;
  assert_eq!(sent(&front, ROOM, &talk, &said("still held", None), &[]).await.0, StatusCode::OK);
  assert_eq!(deleted(&front, ROOM, OWNERS_ACCOUNT, 0).await, StatusCode::OK);
  assert_eq!(sent(&front, ROOM, &talk, &said("let go", None), &[]).await.1["code"], "no-talk");
  assert_eq!(lines(&scratch).await, ["another's|live", "still held|live"]);
}

#[tokio::test]
async fn a_recognised_voice_is_learned_at_once_and_an_unknown_one_only_when_claimed() {
  let (scratch, front) = front().await;
  let owner = OWNERS_ACCOUNT.to_string();

  another_account(&scratch).await;

  let unknown = part(&front, ROOM, said("first", Some(speaker(None, Some(1), 1, 1)))).await;

  part(&front, ROOM, said("second", Some(speaker(Some("7"), None, 2, 2)))).await;
  until("the recognised voice learned", || !learned(&front).is_empty()).await;
  tokio::time::sleep(Duration::from_millis(20)).await;

  assert_eq!(learned(&front), [("7".to_owned(), vec![2], false)]);
  assert_eq!(shown(&scratch).await.iter().filter(|row| row.ends_with("|Someone|Mina|-")).count(), 1);
  assert!(session_line(&front, unknown).await.contains(": first\nunknown voice 1;"));

  let (status, answer) = claim(&front, unknown, None).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(learned(&front)[1], (owner.clone(), vec![1], true));
  assert_eq!(links(&scratch).await, [format!("{owner}|{owner}|{AGENT}")]);
}

#[tokio::test]
async fn a_talk_answers_the_agents_call_names_then_the_known_voices_names() {
  let (scratch, front) = front().await;
  let (_, talk) = opened(&front, ROOM).await;

  // The account has no shown name yet, so its own voice gives nothing to hear.
  assert_eq!(talk["names"], json!(["Agent A", AGENT]));

  another_account(&scratch).await;

  let message = part(&front, ROOM, said("one", Some(speaker(None, Some(1), 1, 1)))).await;

  assert_eq!(claim(&front, message, Some("Jun")).await.0, StatusCode::OK);
  assert_eq!(opened(&front, ROOM).await.1["names"], json!(["Agent A", AGENT, "Jun"]));

  *front.standing.agency.unlisted.lock().unwrap() = true;
  front.standing.receiver.forget_agents();

  let (status, talk) = opened(&front, ROOM).await;

  assert_eq!(status, StatusCode::OK, "{talk}");
  assert_eq!(talk["names"], json!(["Jun"]));
}

#[tokio::test]
async fn a_talk_outside_its_room_never_listens_for_a_supervisor_of_one_room() {
  let (_scratch, front) = front().await;
  let mut bound = registration("agent-b", "Agent B", vec!["bee"], None);

  bound.row.insert("boundRoom".to_owned(), json!(OTHER));
  front
    .standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![AGENT], None), bound]);
  front.standing.receiver.forget_agents();

  let (status, talk) = opened(&front, ROOM).await;

  assert_eq!(status, StatusCode::OK, "{talk}");
  assert_eq!(talk["names"], json!(["Agent A", AGENT]));
}

// The room's lines in order, each as the speaker and the unrecognised number it carries.
async fn labels(scratch: &Scratch) -> Vec<String> {
  scratch
    .texts(
      r#"SELECT concat_ws('|', COALESCE("heard_speaker", '-'), COALESCE("heard_unknown"::text, '-'))
         FROM "messages" WHERE "chat_id" = -600 AND "transcript" IS NOT NULL ORDER BY "message_id" DESC"#,
    )
    .await
}

#[tokio::test]
async fn every_voice_is_labelled_the_accounts_own_and_one_not_yet_told_apart_included() {
  let (scratch, front) = front().await;
  let owner = OWNERS_ACCOUNT.to_string();
  let (status, talk) = opened(&front, ROOM).await;

  assert_eq!(status, StatusCode::OK, "{talk}");

  let name = bmo_receiver::chat::voices::name_of(&front.receiver(), OWNERS_ACCOUNT).await;

  assert_eq!(talk["voices"], json!([{ "key": owner, "name": name }]));

  let mut telling = speaker(None, Some(2), 2, 3);

  telling["settled"] = json!(false);

  let mut unsure = speaker(Some(&owner), None, 1, 1);

  unsure["sure"] = json!(false);

  let mut messages = vec![];
  let mut answers = vec![];

  for heard in [unsure, speaker(None, Some(1), 3, 2), telling, speaker(Some(&owner), None, 1, 4)] {
    let (status, answer) = sent(&front, ROOM, &format!("{ROOM}-0"), &said("words", Some(heard)), &[]).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    messages.push(answer["messageId"].as_i64().unwrap());
    answers.push((answer["speaker"].clone(), answer["unknown"].clone()));
  }

  assert_eq!(answers[0], (json!(name), Value::Null));
  assert_eq!(answers[1], (Value::Null, json!(1)));
  assert_eq!(
    labels(&scratch).await,
    [format!("{name}|-"), "-|1".to_owned(), "-|2".to_owned(), format!("{name}|-")]
  );
  assert!(session_line(&front, messages[0]).await.contains(&format!("voice sounds like {name};")));
  assert!(
    session_line(&front, messages[1])
      .await
      .contains("\nunknown voice 1; it may be whoever opened")
  );
  assert!(session_line(&front, messages[2]).await.contains("\nvoice 2, still being told apart;"));

  // A line kept before the engine told whether it was done is not said to be still told apart.
  scratch
    .run(
      r#"UPDATE "messages" SET "live" = '{"afterMs":null,"more":false,"cut":null}' WHERE "message_id" = $1"#,
      vec![messages[2].into()],
    )
    .await;
  assert!(session_line(&front, messages[2]).await.contains("\nunknown voice 2;"));

  // Only the utterance the engine was sure of goes into the print.
  until("the sure voice learned", || !learned(&front).is_empty()).await;
  assert_eq!(learned(&front), [(owner, vec![4], false)]);
}

#[tokio::test]
async fn a_name_learned_later_is_put_on_the_earlier_lines_of_that_voice_alone() {
  let (scratch, front) = front().await;

  another_account(&scratch).await;
  part(&front, ROOM, said("one", Some(speaker(None, Some(1), 1, 1)))).await;

  let other = part(&front, ROOM, said("other", Some(speaker(None, Some(2), 2, 2)))).await;

  part(&front, ROOM, said("two", Some(speaker(Some("7"), None, 1, 3)))).await;
  assert_eq!(labels(&scratch).await, ["Mina|-", "-|2", "Mina|-"]);

  assert_eq!(claim(&front, other, Some("Jun")).await.0, StatusCode::OK);
  assert_eq!(labels(&scratch).await, ["Mina|-", "Jun|-", "Mina|-"]);
}

#[tokio::test]
async fn a_voice_recognised_by_a_later_part_is_claimed_as_nobody_elses() {
  let (scratch, front) = front().await;

  another_account(&scratch).await;

  let early = part(&front, ROOM, said("one", Some(speaker(None, Some(1), 1, 1)))).await;

  part(&front, ROOM, said("two", Some(speaker(Some("7"), None, 1, 2)))).await;
  assert_eq!(claim(&front, early, None).await.1["code"], "not-saved");
  assert!(links(&scratch).await.is_empty());
}

#[tokio::test]
async fn a_talk_numbered_afresh_joins_no_voice_to_the_one_that_held_its_number() {
  let (scratch, front) = front().await;
  let owner = OWNERS_ACCOUNT.to_string();

  another_account(&scratch).await;
  let before = part(&front, ROOM, said("before", Some(speaker(None, Some(2), 1, 1)))).await;

  let after = part(&front, ROOM, said("after", Some(speaker(None, Some(1), 1, 2)))).await;

  assert_eq!(claim(&front, after, None).await.0, StatusCode::OK);
  assert_eq!(learned(&front), [(owner, vec![2], true)]);
  assert_eq!(labels(&scratch).await[0], "-|2");

  // The voice from before is still claimed with what it said.
  front.standing.voice.learnings.lock().unwrap().clear();
  assert_eq!(claim(&front, before, Some("Jun")).await.0, StatusCode::OK);
  assert_eq!(learned(&front)[0].1, [1]);
}

#[tokio::test]
async fn a_claim_is_taken_from_the_parts_own_supervisor_in_its_own_round_alone() {
  let (scratch, front) = front().await;
  let message = part(&front, ROOM, said("this is me", Some(speaker(None, Some(1), 1, 1)))).await;

  assert_eq!(claim(&front, message + 100, None).await.1["code"], "no-part");
  assert_eq!(claim_as(&front, "agent-b", message, None).await.1["code"], "not-their-part");
  front.standing.taken.standing_idle();
  assert_eq!(claim(&front, message, None).await.1["code"], "not-own-round");
  assert!(learned(&front).is_empty());
  assert!(links(&scratch).await.is_empty());
}

#[tokio::test]
async fn the_accounts_claim_learns_all_its_voice_said_and_links_it() {
  let (scratch, front) = front().await;
  let owner = OWNERS_ACCOUNT.to_string();

  part(&front, ROOM, said("one", Some(speaker(None, Some(1), 1, 1)))).await;
  part(&front, ROOM, said("other", Some(speaker(None, Some(2), 2, 2)))).await;

  let last = part(&front, ROOM, said("two", Some(speaker(None, Some(1), 1, 3)))).await;

  // The talk's own name of the account is no other person.
  assert_eq!(claim(&front, last, Some("Someone")).await.0, StatusCode::OK);
  assert_eq!(learned(&front), [(owner.clone(), vec![1, 3], true)]);
  assert_eq!(links(&scratch).await, [format!("{owner}|{owner}|{AGENT}")]);

  let person = bmo_receiver::accounts::identity(front.receiver().db(), OWNERS_ACCOUNT).await.unwrap();
  let written = front.standing.brain.voice_links.lock().unwrap().clone();

  assert_eq!(written.len(), 1);
  assert_eq!(
    (&written[0].0, &written[0].1, &written[0].2),
    (&AGENT.to_owned(), &person.to_string(), &owner)
  );
  assert!(front.standing.brain.voice_names.lock().unwrap().is_empty());

  // A number the engine let go costs the older words alone.
  front.standing.voice.learnings.lock().unwrap().clear();
  front.standing.voice.letting_go.store(true, Ordering::SeqCst);
  assert_eq!(claim(&front, last, None).await.0, StatusCode::OK);
  assert_eq!(learned(&front), [(owner.clone(), vec![1, 3], true), (owner, vec![3], true)]);
}

#[tokio::test]
async fn a_named_claim_makes_a_person_of_their_own_and_another_persons_voice_is_never_taken() {
  let (scratch, front) = front().await;

  another_account(&scratch).await;

  // A voice recognised as another account's is claimed neither by this account nor under a name.
  let theirs = part(&front, ROOM, said("not yours", Some(speaker(Some("7"), None, 1, 1)))).await;

  until("the recognised voice learned", || !learned(&front).is_empty()).await;
  front.standing.voice.learnings.lock().unwrap().clear();

  for name in [None, Some("Jun")] {
    assert_eq!(claim(&front, theirs, name).await.1["code"], "not-saved");
  }

  assert!(learned(&front).is_empty());
  assert!(links(&scratch).await.is_empty());

  let message = part(&front, ROOM, said("it is Jun", Some(speaker(None, Some(1), 2, 3)))).await;

  assert_eq!(claim(&front, message, Some("Jun")).await.0, StatusCode::OK);

  let taught = learned(&front);
  let key = taught[0].0.clone();
  let sender = key.strip_prefix("sender:").expect("a guest's key");

  assert_eq!(taught, [(key.clone(), vec![3], true)]);
  assert_eq!(links(&scratch).await, [format!("{key}|{OWNERS_ACCOUNT}|{AGENT}")]);
  assert_eq!(
    *front.standing.brain.voice_names.lock().unwrap(),
    [(sender.to_owned(), "Jun".to_owned())]
  );
  assert_eq!(front.standing.brain.voice_links.lock().unwrap()[0].1, sender);

  // From then on the guest is shown by name.
  let shown_as = part(&front, ROOM, said("again", Some(speaker(Some(&key), None, 3, 4)))).await;

  assert!(session_line(&front, shown_as).await.contains("Jun"));
}

#[tokio::test]
async fn an_accounts_saved_voices_are_listed_and_deleted_with_their_brain_links() {
  let (scratch, front) = front().await;
  let owner = OWNERS_ACCOUNT.to_string();
  let message = part(&front, ROOM, said("something said", Some(speaker(None, Some(1), 1, 1)))).await;

  assert_eq!(claim(&front, message, Some("Jun")).await.0, StatusCode::OK);

  let guest = learned(&front)[0].0.clone();
  let keeping = |key: &str, seconds: f64| {
    front.standing.voice.prints.lock().unwrap().insert(key.to_owned(), (seconds, 7));
  };
  let listed = format!("/accounts/{owner}/voices");
  let named = |answer: Value| -> Vec<(String, String)> {
    answer["voices"]
      .as_array()
      .unwrap()
      .iter()
      .map(|voice| (voice["key"].as_str().unwrap().to_owned(), voice["name"].as_str().unwrap().to_owned()))
      .collect()
  };

  keeping(&guest, 2.5);
  // The account's own print stands in the list with no claim of it on record.
  keeping(&owner, 30.0);
  keeping("7", 9.0);

  let (status, answer) = get(&front, &listed).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(
    answer["voices"][1],
    json!({ "key": guest, "name": "Jun", "seconds": 2.5, "consentedAt": 7 })
  );
  assert_eq!(named(answer).iter().map(|(key, _)| key).collect::<Vec<_>>(), [&owner, &guest]);

  // Another account's voice is neither listed nor deleted here.
  for path in [format!("{listed}/7"), format!("/accounts/7/voices/{guest}")] {
    assert_eq!(remove(&front, &path).await.0, StatusCode::NOT_FOUND, "{path}");
  }

  assert!(front.standing.brain.voice_unlinks.lock().unwrap().is_empty());
  assert_eq!(remove(&front, &format!("{listed}/{guest}")).await.0, StatusCode::NO_CONTENT);
  assert_eq!(*front.standing.brain.voice_unlinks.lock().unwrap(), [(AGENT.to_owned(), guest.clone())]);
  assert!(links(&scratch).await.is_empty());
  assert_eq!(remove(&front, &format!("{listed}/{owner}")).await.0, StatusCode::NO_CONTENT);
  assert!(named(get(&front, &listed).await.1).is_empty());
  assert_eq!(remove(&front, &format!("{listed}/{owner}")).await.0, StatusCode::NOT_FOUND);
  assert_eq!(front.standing.voice.prints.lock().unwrap().keys().collect::<Vec<_>>(), ["7"]);
}

async fn sent_at(front: &Front, message: i64) -> i64 {
  rows::message(front.receiver().db(), ROOM, message, "record")
    .await
    .unwrap()
    .unwrap()
    .sent_at
}

#[tokio::test]
async fn a_part_is_timed_by_its_sound_and_read_by_when_it_was_written() {
  let (_scratch, front) = front().await;
  let receiver = front.receiver();
  let db = receiver.db();
  let first = part(&front, ROOM, said("one", None)).await;

  rows::set_last_read(db, ROOM, first).await.unwrap();

  let mut heard = said("two", None);

  heard["beganMs"] = json!(60_000);
  heard["quietMs"] = json!(50_000);

  let before = now_ms();
  let (status, answer) = sent(&front, ROOM, &format!("{ROOM}-0"), &heard, &[("lag", "2000")]).await;
  let after = now_ms();

  assert_eq!(status, StatusCode::OK, "{answer}");

  let second = answer["messageId"].as_i64().unwrap();
  let began = sent_at(&front, second).await;

  assert!((before - 62_000..=after - 62_000).contains(&began), "{began}");

  let line = rows::message(db, ROOM, second, "record").await.unwrap().unwrap();

  assert_eq!(live::asked_at(db, std::slice::from_ref(&line)).await, Some(began + 10_000));

  // Earlier in time than the line read, and still unread; once it is the mark, neither reads as new.
  assert!(!rows::is_read(db, ROOM, second).await.unwrap());

  let unread = rows::messages_after(db, ROOM, first, "record").await.unwrap();

  assert_eq!(unread.iter().map(|one| one.message_id).collect::<Vec<_>>(), [second]);

  let mark = rows::mark_of(db, ROOM, None).await.unwrap().unwrap();

  assert_eq!(mark, second);
  assert!(rows::messages_after(db, ROOM, mark, "record").await.unwrap().is_empty());
}

#[tokio::test]
async fn a_sound_over_before_the_speech_and_told_after_it_waits_for_the_next_part() {
  let (_scratch, front) = front().await;

  part(&front, ROOM, said("one", None)).await;

  let sound = json!({ "sounds": [{ "name": "Knock", "code": "knock", "score": 0.5 }], "beganMs": 31_000, "quietMs": 30_000 });
  let (status, answer) =
    posted(&front, ROOM, "live-sounds", &format!("{ROOM}-0"), &[("sound", &sound.to_string())]).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(front.standing.waking.woken().len(), 1, "the part alone woke the room");

  let next = part(&front, ROOM, said("two", None)).await;

  assert!(session_line(&front, next).await.contains("sound heard before it: Knock"));
}

#[tokio::test]
async fn a_bare_call_followed_by_quiet_is_kept_as_finished() {
  let (_scratch, front) = front().await;

  for (text, speaks_on, finished) in [
    (format!("{AGENT}."), Some(false), true),
    ("Mina.".to_owned(), Some(false), false),
    (format!("{AGENT},"), Some(true), false),
    (format!("{AGENT} and"), Some(false), false),
    (format!("{AGENT}."), None, false),
  ] {
    let mut heard = said(&text, None);

    heard["more"] = json!(true);

    if let Some(speaks_on) = speaks_on {
      heard["speaksOn"] = json!(speaks_on);
    }

    let message = part(&front, ROOM, heard).await;
    let line = session_line(&front, message).await;

    assert_eq!(!line.contains("[more]"), finished, "{text} {speaks_on:?}: {line}");
  }
}

#[tokio::test]
async fn words_filed_after_the_answer_wait_for_the_report_their_own_answer_is_in() {
  let (scratch, front) = front().await;
  let receiver = front.receiver();
  let start = now_ms();
  let line = async |id: i64, at: i64, words: &str, agent: Option<&str>, live: Option<&str>| {
    scratch
      .run(
        r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "agent_name", "kind", "live")
           VALUES ($1, $2, 1, 'Someone', $3, $4, $5, $6, $7)"#,
        vec![
          ROOM.into(),
          id.into(),
          (start + at).into(),
          words.into(),
          agent.into(),
          live.map(|_| "live").into(),
          live.into(),
        ],
      )
      .await;
  };
  let gathered = async || {
    talk_report::report(&receiver, ROOM, AGENT, Sending::Gather).await.unwrap();

    scratch
      .texts(r#"SELECT "text" FROM "instructions" WHERE "delivered_at" IS NULL"#)
      .await
      .join("\n")
  };
  let part = r#"{"more":false,"cut":null,"afterMs":null}"#;

  line(1, 0, "the first question", None, None).await;
  line(2, 100, "the first answer", Some(AGENT), None).await;
  line(3, 101, "words not answered yet", None, Some(part)).await;
  line(4, 99, "words told late", None, Some(part)).await;

  let first = gathered().await;

  assert!(first.contains("the first answer"), "{first}");
  assert!(!first.contains("not answered yet") && !first.contains("told late"), "{first}");
  scratch.run(r#"UPDATE "instructions" SET "delivered_at" = 1"#, vec![]).await;
  line(5, 200, "the second answer", Some(AGENT), None).await;

  let second = gathered().await;

  assert_eq!(second.matches("words not answered yet").count(), 1, "{second}");
  assert_eq!(second.matches("words told late").count(), 1, "{second}");
  assert!(!second.contains("the first question"), "{second}");
}

// The live line was written after the typed one and timed before it, and both are read.
#[tokio::test]
async fn folding_a_read_copy_leaves_a_live_line_read() {
  let (scratch, _front) = front().await;
  let db = scratch.db();

  for (number, at, via, live) in
    [(1, 5000, "record", None), (2, 2000, "record", Some("{}")), (3, 6000, "road-a", None)]
  {
    scratch
      .run(
        r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via", "live")
           VALUES ($1, $2, 55, 'Mina', $3, 'words', $4, $5)"#,
        vec![ROOM.into(), number.into(), at.into(), via.into(), live.into()],
      )
      .await;
  }

  scratch
    .run(
      r#"INSERT INTO "room_deliveries" ("chat_id", "message_id", "provider", "provider_message_id", "delivered_at")
         VALUES ($1, 1, 'road-a', 3, 6000)"#,
      vec![ROOM.into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "chat_reads" ("chat_id", "last_read_message_id") VALUES ($1, 3)"#,
      vec![ROOM.into()],
    )
    .await;

  assert!(providers::fold_copy(db, ROOM, "road-a", 3).await.unwrap());

  let read = format!(r#"SELECT "last_read_message_id"::text FROM "chat_reads" WHERE "chat_id" = {ROOM}"#);

  assert_eq!(scratch.texts(&read).await, ["2"]);
}
