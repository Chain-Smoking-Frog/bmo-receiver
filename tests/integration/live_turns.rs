//! A live voice talk's turns (docs/messages.md, 「The live talk」): a recording heard once and kept as the person's
//! voice message, the answer told as it is written and kept, a round opened only for what is handed on, and the
//! answer cut down to what was heard.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use serde_json::{Value, json};
use sse_stream::SseStream;
use tokio::sync::mpsc;
use tower::ServiceExt;

use bmo_receiver::chat::prompt::{Round, compose};
use bmo_receiver::receiver::rows;
use receiver_ports::agency::{LiveEvent, LiveLine};
use receiver_ports::http::{PortFailure, WireError};
use receiver_ports::voice::{Heard, Service, Speaker};

use crate::integration::common::queue::{Front, TOKEN, get, remove, stood_on};
use crate::integration::common::session::StandInSession;
use crate::integration::common::units::{AGENT, OWNERS_ACCOUNT, StandInChat, Woken, registration};
use crate::integration::common::{Scratch, kept_private_to};

const ROOM: i64 = -600;
const OTHER: i64 = -601;

// A front whose `ROOM` is the default answerer's own room, its engine hearing `heard` in every recording.
async fn front(heard: &str) -> (Scratch, Front) {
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
  hearing(&front, heard);

  (scratch, front)
}

fn hearing(front: &Front, text: &str) {
  *front.standing.voice.hearing.lock().unwrap() = Some(Heard {
    text: text.to_owned(),
    seconds: Some(1.5),
    timings: Value::Null,
    speaker: None,
  });
}

// The next live turn's events, as the test sends them.
fn scripted(front: &Front) -> mpsc::UnboundedSender<LiveEvent> {
  let (tell, events) = mpsc::unbounded_channel();

  front.standing.agency.live.lock().unwrap().push_back(Ok(events));

  tell
}

// The next live turn answered whole with these events.
fn answering(front: &Front, events: &[LiveEvent]) {
  let tell = scripted(front);

  for event in events {
    tell.send(event.clone()).unwrap();
  }
}

fn words(text: &str) -> LiveEvent {
  LiveEvent::Words(text.to_owned())
}

type Frames = BoxStream<'static, (String, Value)>;

async fn turn(front: &Front, room: i64, since: i64) -> (StatusCode, Frames) {
  turn_passing(front, room, since, None).await
}

async fn turn_passing(front: &Front, room: i64, since: i64, passing: Option<&str>) -> (StatusCode, Frames) {
  turn_formed(front, room, since, passing, Some("en")).await
}

async fn turn_formed(
  front: &Front,
  room: i64,
  since: i64,
  passing: Option<&str>,
  language: Option<&str>,
) -> (StatusCode, Frames) {
  let fields: Vec<(&str, &str)> = [("passing", passing), ("language", language)]
    .into_iter()
    .filter_map(|(name, value)| Some((name, value?)))
    .collect();

  turn_with(front, room, since, &fields).await
}

async fn turn_with(front: &Front, room: i64, since: i64, fields: &[(&str, &str)]) -> (StatusCode, Frames) {
  let part = |name: &str, value: &str| {
    format!("--line\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
  };
  let fields: String = fields.iter().map(|(name, value)| part(name, value)).collect();
  let body = format!(
    "{fields}{}{}{}--line\r\ncontent-disposition: form-data; name=\"file\"; filename=\"turn.wav\"\r\n\
     content-type: audio/wav\r\n\r\nRIFF-sound\r\n--line--\r\n",
    part("account", &OWNERS_ACCOUNT.to_string()),
    part("name", "Someone"),
    part("since", &since.to_string()),
  );
  let answer = front
    .routes
    .clone()
    .oneshot(
      Request::post(format!("/rooms/{room}/live-turns"))
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("content-type", "multipart/form-data; boundary=line")
        .body(Body::from(body))
        .unwrap(),
    )
    .await
    .unwrap();
  let status = answer.status();
  let frames = SseStream::from_bytes_stream(answer.into_body().into_data_stream())
    .filter_map(|read| {
      std::future::ready(
        read
          .ok()
          .and_then(|frame| Some((frame.event?, serde_json::from_str(&frame.data?).ok()?))),
      )
    })
    .boxed();

  (status, frames)
}

async fn told(frames: Frames) -> Vec<(String, Value)> {
  frames.collect().await
}

// The next frame, which must be of `name`.
async fn next(frames: &mut Frames, name: &str) -> Value {
  let (event, data) = frames.next().await.expect("a frame");

  assert_eq!(event, name, "{data}");

  data
}

async fn said(front: &Front, message: i64, text: &str) -> (StatusCode, Value) {
  let answer = front
    .routes
    .clone()
    .oneshot(
      Request::put(format!("/rooms/{ROOM}/live-turns/{message}/said"))
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({ "account": OWNERS_ACCOUNT, "text": text }).to_string()))
        .unwrap(),
    )
    .await
    .unwrap();
  let status = answer.status();
  let bytes = axum::body::to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

// The room's standing lines in order: their words or what was heard, and the kind each stands under.
async fn lines(scratch: &Scratch) -> Vec<String> {
  scratch
    .texts(
      r#"SELECT concat_ws('|', COALESCE("agent_name", 'person'), COALESCE("transcript", "text"), "kind") FROM "messages"
         WHERE "chat_id" = -600 AND "deleted_at" IS NULL ORDER BY "sent_at", "message_id" DESC"#,
    )
    .await
}

#[tokio::test]
async fn a_turn_is_heard_once_told_as_it_is_written_and_kept_without_opening_a_round() {
  let (scratch, front) = front("what time is it").await;

  answering(&front, &[words("It is "), words("noon."), LiveEvent::Ended]);

  let (status, frames) = turn(&front, ROOM, 0).await;
  let frames = told(frames).await;
  let names: Vec<&str> = frames.iter().map(|(name, _)| name.as_str()).collect();

  assert_eq!(status, StatusCode::OK);
  assert_eq!(names, ["heard", "words", "words", "ended"], "{frames:?}");
  assert_eq!(frames[0].1["text"], "what time is it");
  assert!(frames[3].1["answerId"].is_i64() && frames[3].1["firstWordMs"].is_i64());
  assert_eq!(lines(&scratch).await, ["person|what time is it|live", "agent-a|It is noon.|live"]);
  let recordings = front.standing.voice.recordings.lock().unwrap().clone();

  assert_eq!(recordings.len(), 1, "a turn is heard once");
  assert_eq!(recordings[0].1.as_deref(), Some("en"));
  assert!(front.standing.hearing.asked.lock().unwrap().is_empty(), "a turn is heard once");
  assert_eq!(
    front.standing.waking.woken().len(),
    1,
    "an answered turn is told to the room's round too"
  );
}

#[tokio::test]
async fn a_turn_naming_no_language_is_heard_in_the_rooms_language() {
  let (_scratch, front) = front("what time is it").await;

  answering(&front, &[words("Noon."), LiveEvent::Ended]);
  told(turn_formed(&front, ROOM, 0, None, None).await.1).await;

  let recordings = front.standing.voice.recordings.lock().unwrap().clone();

  assert_eq!(recordings[0].1.as_deref(), Some(front.receiver().deployment().language.as_str()));
}

#[tokio::test]
async fn a_turn_asks_with_the_talk_since_it_was_switched_on_and_the_other_lines_beside_it() {
  let (scratch, front) = front("and now").await;
  let now = bmo_receiver::now_ms();

  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via", "kind", "agent_name")
         VALUES ($1, -1, 5, 'p', $2, 'an earlier talk', 'record', 'live', NULL),
                ($1, -2, 5, 'p', $3, 'typed words', 'record', NULL, NULL),
                ($1, -3, -91, 'a', $4, 'said aloud before', 'record', 'live', $5),
                ($1, -4, -91, 'a', $6, 'a typed line of its own', 'record', NULL, $5)"#,
      vec![
        ROOM.into(),
        (now - 60_000).into(),
        (now - 3_000).into(),
        (now - 2_000).into(),
        AGENT.into(),
        (now - 1_000).into(),
      ],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "message_number_marks" ("chat_id", "lowest") VALUES ($1, -4)"#,
      vec![ROOM.into()],
    )
    .await;
  answering(&front, &[words("Yes."), LiveEvent::Ended]);

  told(turn(&front, ROOM, now - 10_000).await.1).await;

  let asked = front.standing.agency.live_asked.lock().unwrap().clone();
  let line = |own, text: &str| LiveLine {
    own,
    text: text.to_owned(),
  };

  assert_eq!(asked[0].0, AGENT);
  assert_eq!(asked[0].1.said, "and now");
  assert_eq!(
    asked[0].1.talk,
    [
      line(false, "typed words"),
      line(true, "said aloud before"),
      line(true, "a typed line of its own")
    ]
  );
  assert_eq!(asked[0].1.recent, [line(false, "an earlier talk")]);
}

#[tokio::test]
async fn what_is_handed_on_or_could_not_be_answered_wakes_the_round_after_the_answer_is_kept() {
  let (scratch, front) = front("look it up").await;

  answering(&front, &[words("I will look."), LiveEvent::Handed("look".to_owned()), LiveEvent::Ended]);

  let frames = told(turn(&front, ROOM, 0).await.1).await;

  assert_eq!(
    frames.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
    ["heard", "words", "handed", "ended"]
  );
  assert_eq!(front.standing.waking.woken().len(), 1);

  answering(&front, &[LiveEvent::Failed("full".to_owned())]);

  let frames = told(turn(&front, ROOM, 0).await.1).await;

  assert_eq!(frames.last().unwrap().1["code"], "full");

  front.standing.agency.live.lock().unwrap().push_back(Err(PortFailure::Answered {
    url: "http://agency/live-answers".to_owned(),
    status: 409,
    answer: Some(WireError {
      code: "live-off".to_owned(),
      error: "off".to_owned(),
    }),
  }));

  let frames = told(turn(&front, ROOM, 0).await.1).await;

  assert_eq!(frames.last().unwrap().1["code"], "live-off");
  assert_eq!(front.standing.waking.woken().len(), 3);
  assert_eq!(
    lines(&scratch).await,
    [
      "person|look it up|live-handed",
      "agent-a|I will look.|live",
      "person|look it up|live-handed",
      "person|look it up|live-handed",
    ]
  );
}

#[tokio::test]
async fn silence_leaves_nothing_and_a_room_that_is_not_the_speakers_takes_no_turn() {
  let (scratch, front) = front("  ").await;
  let frames = told(turn(&front, ROOM, 0).await.1).await;

  assert_eq!(frames[0].1["messageId"], Value::Null);
  assert_eq!(frames[1].0, "ended");
  assert!(lines(&scratch).await.is_empty());

  hearing(&front, "hello");

  let (status, _) = turn(&front, OTHER, 0).await;

  assert_eq!(status, StatusCode::FORBIDDEN);
  assert!(front.standing.agency.live_asked.lock().unwrap().is_empty());

  // The speaker's own private room on a chat service is answered by the agent that speaks there.
  kept_private_to(&front.receiver(), OTHER, OWNERS_ACCOUNT).await;
  answering(&front, &[words("Hello."), LiveEvent::Ended]);
  told(turn(&front, OTHER, 0).await.1).await;

  assert_eq!(front.standing.agency.live_asked.lock().unwrap()[0].0, AGENT);
}

#[tokio::test]
async fn a_room_of_the_speaker_and_one_supervisor_takes_a_turn_until_a_second_person_is_in_it() {
  const SHARED: i64 = -602;

  let (scratch, front) = front("hello").await;

  rows::allow_chat(scratch.db(), SHARED).await.unwrap();
  scratch
    .run(
      r#"INSERT INTO "provider_rooms" ("provider", "room_id", "chat_id", "title") VALUES ('record', $1, $2, 'project')"#,
      vec![SHARED.to_string().into(), SHARED.into()],
    )
    .await;

  scratch
    .run(
      r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES ($1, 'project')"#,
      vec![SHARED.into()],
    )
    .await;

  let join =
    r#"INSERT INTO "room_accounts" ("chat_id", "account", "added_by", "added_at") VALUES ($1, $2, $2, 1)"#;

  scratch.run(join, vec![SHARED.into(), OWNERS_ACCOUNT.into()]).await;
  answering(&front, &[words("Hello."), LiveEvent::Ended]);

  let (status, frames) = turn(&front, SHARED, 0).await;

  told(frames).await;
  assert_eq!(status, StatusCode::OK);
  assert_eq!(front.standing.agency.live_asked.lock().unwrap()[0].0, AGENT);

  scratch.run(join, vec![SHARED.into(), (OWNERS_ACCOUNT + 1).into()]).await;

  assert_eq!(turn(&front, SHARED, 0).await.0, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_recording_of_passing_words_alone_leaves_nothing() {
  let (scratch, front) = front("Uh-huh, yeah.").await;
  let passing = Some("yeah, uh-huh, mm");
  let frames = told(turn_passing(&front, ROOM, 0, passing).await.1).await;

  assert_eq!(frames.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["heard", "ended"]);
  assert_eq!(frames[0].1["messageId"], Value::Null);
  assert_eq!(frames[0].1["text"], "Uh-huh, yeah.");
  assert!(lines(&scratch).await.is_empty());
  assert!(front.standing.agency.live_asked.lock().unwrap().is_empty());
  assert!(front.standing.waking.woken().is_empty());

  hearing(&front, "yeah, but wait");
  answering(&front, &[words("Go on."), LiveEvent::Ended]);

  let frames = told(turn_passing(&front, ROOM, 0, passing).await.1).await;

  assert!(frames[0].1["messageId"].is_i64(), "{frames:?}");
  assert_eq!(lines(&scratch).await, ["person|yeah, but wait|live", "agent-a|Go on.|live"]);
}

#[tokio::test]
async fn the_answer_is_cut_down_to_what_was_heard_while_it_is_written_and_after() {
  let (scratch, front) = front("tell me").await;
  let tell = scripted(&front);
  let mut frames = turn(&front, ROOM, 0).await.1;
  let message = next(&mut frames, "heard").await["messageId"].as_i64().unwrap();

  tell.send(words("First part. Second part.")).unwrap();
  next(&mut frames, "words").await;

  // Said while the model still writes: nothing writes over it.
  assert_eq!(said(&front, message, "First part.").await.0, StatusCode::OK);
  tell.send(LiveEvent::Ended).unwrap();
  next(&mut frames, "ended").await;
  assert_eq!(lines(&scratch).await, ["person|tell me|live", "agent-a|First part.|live"]);

  assert_eq!(said(&front, message, "").await.1["answerId"], Value::Null);
  assert_eq!(lines(&scratch).await, ["person|tell me|live"]);

  assert_eq!(said(&front, message, "One moment.").await.0, StatusCode::OK);
  assert_eq!(lines(&scratch).await, ["person|tell me|live", "agent-a|One moment.|live"]);
  assert_eq!(said(&front, message - 100, "x").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_caller_that_lets_go_cuts_the_answering() {
  let (_scratch, front) = front("never mind").await;
  let tell = scripted(&front);
  let mut frames = turn(&front, ROOM, 0).await.1;

  next(&mut frames, "heard").await;
  tell.send(words("Well")).unwrap();
  next(&mut frames, "words").await;
  drop(frames);

  tokio::time::timeout(Duration::from_secs(10), tell.closed())
    .await
    .expect("the answering is cut");
}

#[tokio::test]
async fn a_round_reads_what_the_live_talk_said_as_its_agent_and_marks_it() {
  let (scratch, front) = front("look it up").await;

  front.standing.agency.carrying_on(Arc::new(StandInSession::new("agent-a@room", "")));
  answering(&front, &[words("I will look."), LiveEvent::Handed("look".to_owned()), LiveEvent::Ended]);
  told(turn(&front, ROOM, 0).await.1).await;
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via", "agent_name")
         VALUES ($1, -50, -91, 'a', 1, 'a typed answer of its own', 'record', $2)"#,
      vec![ROOM.into(), AGENT.into()],
    )
    .await;

  let receiver = front.receiver();
  let handed = match front.standing.waking.woken()[0] {
    Woken::Words { message_id, .. } | Woken::File { message_id, .. } => message_id,
  };
  let batch = [rows::message(receiver.db(), ROOM, handed, "record").await.unwrap().unwrap()];
  let composed = compose(
    &receiver,
    &Round {
      agent: AGENT,
      lane: AGENT,
      chat_id: ROOM,
      batch: &batch,
      instructions: &[],
      instruction_ids: &[],
      first_call: true,
      session: None,
      pending: &HashSet::new(),
    },
  )
  .await
  .unwrap();
  let theirs = composed
    .prompt
    .lines()
    .find(|line| line.contains("look it up"))
    .expect("the handed line");

  assert!(theirs.contains("[aloud:handed][time:"), "{theirs}");
  assert!(composed.prompt.contains("said aloud: I will look."), "{}", composed.prompt);
  assert_eq!(composed.prompt.matches("I will look.").count(), 1, "the answer stands as a note alone");
  assert!(!composed.prompt.contains("a typed answer of its own"), "{}", composed.prompt);
}

fn speaking(front: &Front, key: Option<&str>, unknown: Option<i64>, voices: i64) {
  *front.standing.voice.hearing.lock().unwrap() = Some(Heard {
    text: "who is this".to_owned(),
    seconds: Some(1.5),
    timings: Value::Null,
    speaker: Some(Speaker {
      key: key.map(str::to_owned),
      unknown,
      voices,
      utterance: None,
      score: None,
    }),
  });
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

#[tokio::test]
async fn a_voice_taken_for_another_account_is_shown_while_the_sender_and_rights_stay_the_senders() {
  let (scratch, front) = front("who is this").await;

  another_account(&scratch).await;
  speaking(&front, Some("7"), None, 2);
  answering(&front, &[words("Hi."), LiveEvent::Ended]);

  let mut frames = turn(&front, ROOM, 0).await.1;
  let heard = next(&mut frames, "heard").await;
  told(frames).await;

  assert_eq!(heard["heardSpeaker"], "Mina");
  assert!(heard["heardUnknown"].is_null());

  let talks = front.standing.voice.talks.lock().unwrap().clone();

  assert_eq!(talks, [Some(format!("{ROOM}-0"))]);
  let sender = shown(&scratch).await;
  let sender_id = sender[0].split('|').next().unwrap().to_owned();

  assert_eq!(sender, [format!("{sender_id}|Someone|Mina|-")]);
  assert_ne!(sender_id, "777", "recognising a voice never makes it the sender");

  let asked = front.standing.agency.live_asked.lock().unwrap().clone();

  assert!(
    asked[0].1.said.starts_with("(voice sounds like Mina; recognised by voice only"),
    "{}",
    asked[0].1.said
  );
  assert!(asked[0].1.said.ends_with(") who is this"), "{}", asked[0].1.said);
}

#[tokio::test]
async fn an_unknown_voice_alone_and_the_senders_own_voice_show_nothing() {
  let (scratch, front) = front("who is this").await;

  speaking(&front, None, Some(1), 1);
  answering(&front, &[words("Hi."), LiveEvent::Ended]);
  told(turn(&front, ROOM, 0).await.1).await;
  speaking(&front, Some(&OWNERS_ACCOUNT.to_string()), None, 2);
  answering(&front, &[words("Hi."), LiveEvent::Ended]);

  let mut frames = turn(&front, ROOM, 0).await.1;
  let heard = next(&mut frames, "heard").await;
  told(frames).await;

  assert!(heard["heardSpeaker"].is_null() && heard["heardUnknown"].is_null());
  let rows = shown(&scratch).await;

  assert_eq!(rows.len(), 2);
  assert!(rows.iter().all(|row| row.ends_with("|Someone|-|-")), "{rows:?}");

  let asked = front.standing.agency.live_asked.lock().unwrap().clone();

  assert!(asked.iter().all(|(_, ask)| ask.said == "who is this"), "{asked:?}");
}

#[tokio::test]
async fn an_unknown_voice_among_several_shows_nothing_and_the_round_reads_no_note() {
  let (scratch, front) = front("who is this").await;

  speaking(&front, None, Some(2), 3);
  answering(&front, &[words("Hi."), LiveEvent::Handed("look".to_owned()), LiveEvent::Ended]);

  let mut frames = turn(&front, ROOM, 0).await.1;
  let heard = next(&mut frames, "heard").await;
  told(frames).await;

  assert!(heard["heardSpeaker"].is_null());
  assert!(heard["heardUnknown"].is_null());
  assert!(shown(&scratch).await[0].ends_with("|-|-"));

  let asked = front.standing.agency.live_asked.lock().unwrap().clone();

  assert_eq!(asked[0].1.said, "who is this");

  let message = rows::message(front.receiver().db(), ROOM, heard["messageId"].as_i64().unwrap(), "record")
    .await
    .unwrap()
    .unwrap();
  let lines = bmo_receiver::chat::shape::Reading {
    receiver: &front.receiver(),
  }
  .lines(&[message])
  .await
  .unwrap();

  assert!(!lines[0].contains("unknown voice"), "{}", lines[0]);
}

// The next recording judged as this voice of the talk, under this utterance number.
fn voiced(front: &Front, key: Option<&str>, unknown: Option<i64>, utterance: u64) {
  *front.standing.voice.hearing.lock().unwrap() = Some(Heard {
    text: "something said".to_owned(),
    seconds: Some(1.5),
    timings: Value::Null,
    speaker: Some(Speaker {
      key: key.map(str::to_owned),
      unknown,
      voices: 1,
      utterance: Some(utterance),
      score: None,
    }),
  });
}

// One whole turn of that voice, answered with these events.
async fn spoken(
  front: &Front,
  key: Option<&str>,
  unknown: Option<i64>,
  utterance: u64,
  events: &[LiveEvent],
) {
  voiced(front, key, unknown, utterance);
  answering(front, events);
  told(turn(front, ROOM, 0).await.1).await;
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

fn answer_of(text: &str) -> [LiveEvent; 2] {
  [words(text), LiveEvent::Ended]
}

#[tokio::test]
async fn side_talk_is_neither_answered_nor_handed_on_nor_learned() {
  let (scratch, front) = front("something said").await;
  let owner = OWNERS_ACCOUNT.to_string();

  spoken(&front, Some(&owner), None, 1, &[LiveEvent::Passed, LiveEvent::Ended]).await;
  spoken(&front, None, Some(1), 2, &[LiveEvent::Passed, LiveEvent::Ended]).await;
  // A turn the agent never judged feeds no voice either.
  spoken(&front, Some(&owner), None, 3, &[LiveEvent::Failed("full".to_owned())]).await;

  assert!(learned(&front).is_empty());
  assert_eq!(front.standing.waking.woken().len(), 1, "the failed turn alone is handed on");
  assert!(lines(&scratch).await.iter().all(|line| line.starts_with("person|")));

  // A recognised voice that was answered is taken into its print under the consent it has.
  spoken(&front, Some(&owner), None, 4, &answer_of("Yes.")).await;

  assert_eq!(learned(&front), [(owner, vec![4], false)]);
}

#[tokio::test]
async fn a_corrected_mishearing_is_recorded_only_from_an_answered_turn_of_no_other_account() {
  let (_scratch, front) = front("something said").await;
  let owner = OWNERS_ACCOUNT.to_string();
  let misheard = |heard: &str| LiveEvent::Misheard {
    heard: heard.to_owned(),
    meant: "I scream".to_owned(),
  };
  let corrected = |heard: &str| [words("Right."), misheard(heard), LiveEvent::Ended];

  spoken(&front, Some(&owner), None, 1, &corrected("ice cream")).await;
  spoken(&front, None, Some(1), 2, &[misheard("eye scream"), LiveEvent::Ended]).await;
  spoken(&front, Some("7"), None, 3, &corrected("another account")).await;
  spoken(
    &front,
    Some(&owner),
    None,
    4,
    &[misheard("passed"), LiveEvent::Passed, LiveEvent::Ended],
  )
  .await;
  spoken(
    &front,
    Some(&owner),
    None,
    5,
    &[misheard("failed"), LiveEvent::Failed("full".to_owned())],
  )
  .await;

  let pair = |heard: &str| (heard.to_owned(), "I scream".to_owned());

  assert_eq!(
    *front.standing.voice.corrections.lock().unwrap(),
    [pair("ice cream"), pair("eye scream")]
  );
}

#[tokio::test]
async fn the_accounts_claim_learns_all_its_voice_said_to_the_agent_and_links_it() {
  let (scratch, front) = front("something said").await;
  let owner = OWNERS_ACCOUNT.to_string();
  let claim = [words("Got it."), LiveEvent::Claimed(None), LiveEvent::Ended];

  spoken(&front, None, Some(1), 1, &answer_of("Yes.")).await;
  spoken(&front, None, Some(1), 2, &[LiveEvent::Passed, LiveEvent::Ended]).await;
  spoken(&front, None, Some(2), 3, &answer_of("Yes.")).await;
  spoken(&front, None, Some(1), 4, &claim).await;

  assert_eq!(learned(&front), [(owner.clone(), vec![1, 4], true)]);
  assert_eq!(links(&scratch).await, [format!("{owner}|{owner}|{AGENT}")]);

  let person = bmo_receiver::accounts::identity(front.receiver().db(), OWNERS_ACCOUNT).await.unwrap();
  let written = front.standing.brain.voice_links.lock().unwrap().clone();

  assert_eq!(written.len(), 1);
  assert_eq!(
    (&written[0].0, &written[0].1, &written[0].2),
    (&AGENT.to_owned(), &person.to_string(), &owner)
  );
  assert!(front.standing.brain.voice_names.lock().unwrap().is_empty());

  // The talk's own name of the account is no other person, and a number let go costs the older words alone.
  front.standing.voice.learnings.lock().unwrap().clear();
  front.standing.voice.letting_go.store(true, Ordering::SeqCst);
  spoken(&front, Some(&owner), None, 5, &answer_of("Yes.")).await;
  spoken(
    &front,
    Some(&owner),
    None,
    6,
    &[words("Got it."), LiveEvent::Claimed(Some("Someone".to_owned())), LiveEvent::Ended],
  )
  .await;

  assert_eq!(
    learned(&front),
    [
      (owner.clone(), vec![5], false),
      (owner.clone(), vec![5, 6], true),
      (owner, vec![6], true)
    ]
  );
}

#[tokio::test]
async fn a_named_claim_makes_a_person_of_their_own_and_another_persons_voice_is_never_taken() {
  let (scratch, front) = front("something said").await;
  let claim =
    |name: Option<&str>| [words("Got it."), LiveEvent::Claimed(name.map(str::to_owned)), LiveEvent::Ended];

  another_account(&scratch).await;
  // A voice recognised as another account's is claimed neither by this account nor under a name.
  spoken(&front, Some("7"), None, 1, &claim(None)).await;
  spoken(&front, Some("7"), None, 2, &claim(Some("Jun"))).await;

  assert!(learned(&front).is_empty());
  assert!(links(&scratch).await.is_empty());

  spoken(&front, None, Some(1), 3, &claim(Some("Jun"))).await;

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
  voiced(&front, Some(&key), None, 4);
  answering(&front, &answer_of("Hi."));

  let mut frames = turn(&front, ROOM, 0).await.1;

  assert_eq!(next(&mut frames, "heard").await["heardSpeaker"], "Jun");
  told(frames).await;
}

#[tokio::test]
async fn an_accounts_saved_voices_are_listed_and_deleted_with_their_brain_links() {
  let (scratch, front) = front("something said").await;
  let owner = OWNERS_ACCOUNT.to_string();
  let claim =
    |name: Option<&str>| [words("Got it."), LiveEvent::Claimed(name.map(str::to_owned)), LiveEvent::Ended];

  spoken(&front, None, Some(1), 1, &claim(Some("Jun"))).await;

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

#[tokio::test]
async fn a_turn_naming_a_speech_service_is_heard_by_it_for_the_speaker() {
  let (_scratch, front) = front("what time is it").await;

  for fields in [&[][..], &[("hearing", " ")], &[("hearing", "7")]] {
    answering(&front, &[words("Noon."), LiveEvent::Ended]);
    told(turn_with(&front, ROOM, 0, fields).await.1).await;
  }

  let chosen = Service {
    id: 7,
    account: OWNERS_ACCOUNT,
  };

  assert_eq!(*front.standing.voice.services.lock().unwrap(), [None, None, Some(chosen)]);
}

#[tokio::test]
async fn a_turn_naming_no_services_number_is_refused_and_not_heard() {
  let (_scratch, front) = front("what time is it").await;

  for written in ["seven", "7a", "0", "-1"] {
    let (status, _) = turn_with(&front, ROOM, 0, &[("hearing", written)]).await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{written}");
  }

  assert!(front.standing.voice.recordings.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_turn_that_was_not_heard_says_the_engines_reason_where_it_gave_one() {
  let (scratch, front) = front("what time is it").await;
  let url = "http://voice/hearings".to_owned();
  let refusals = [
    (
      PortFailure::Answered {
        url: url.clone(),
        status: 409,
        answer: Some(WireError {
          code: "service-not-allowed".to_owned(),
          error: "not yours".to_owned(),
        }),
      },
      json!("service-not-allowed"),
    ),
    (
      PortFailure::Transport {
        url,
        why: "cut".to_owned(),
      },
      Value::Null,
    ),
  ];

  for (refusal, reason) in refusals {
    *front.standing.voice.unheard.lock().unwrap() = Some(refusal);

    let frames = told(turn_with(&front, ROOM, 0, &[("hearing", "7")]).await.1).await;

    assert_eq!(frames, [("failed".to_owned(), json!({ "code": "unheard", "reason": reason }))]);
  }

  assert!(lines(&scratch).await.is_empty(), "nothing was kept");
}
