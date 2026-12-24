//! A live talk answered by a session of its own (docs/messages.md, 「The live talk」): which lane takes its
//! words, what that session is told as it opens, which lane a call of its round reaches, and how it ends.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::{Value, json};
use tower::ServiceExt;

use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::conversation::Saying;
use bmo_receiver::chat::instructions::{self, Addressed, Queued};
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::chat::talk_floor::Floor;
use bmo_receiver::chat::{live, room_brief, situation, talk_handdown, talk_lane};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::now_ms;
use bmo_receiver::receiver::{Room, Runner as _, rows};
use bmo_receiver::roads::providers;
use bmo_receiver::roads::{archived, brief, program_room};
use receiver_ports::agency::{Said, Scope};

use crate::integration::common::Scratch;
use crate::integration::common::helpers::{said_in, timings, until};
use crate::integration::common::queue::{Front, TOKEN, front_of, post, put};
use crate::integration::common::session::StandInSession;
use crate::integration::common::units::{
  AGENT, OWNER, OWNERS_ACCOUNT, StandInChat, deployment, registration, unrun, woken,
};

// The owner's private chat, so everything said in it is for his agent.
const ROOM: i64 = OWNER;
const WORK: i64 = -601;
const LIVE: &str = "agent-a@live-42";
const MAIN: &str = AGENT;
const OPENS: &str = "You are the talk's own session";
const SUMMARY_ASK: &str = "The talk is over";
const AGAIN: &str = "is on again";

struct Talking {
  scratch: Scratch,
  front: Front,
  session: Arc<StandInSession>,
  runner: Runner,
}

// A front whose `ROOM` is the default answerer's own room, its talks answered as `settings` say and held for
// `grace` and `idle`.
async fn talking(session: StandInSession, settings: Value, grace: Duration, idle: Duration) -> Talking {
  let scratch = Scratch::new().await;

  crate::integration::common::session::no_stages(scratch.db()).await;

  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(
    StandInChat::new("road-a")
      .owners(OWNER)
      .holding(&[WORK])
      .canning(&[bmo_chat_client::ChatCapability::Voice]),
  );
  let mut standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat], deployment()));

  standing.receiver = standing
    .receiver
    .keeping_talks_for(grace, idle)
    .sounding_alerts_for(vec![AGENT.to_owned()])
    .speaking_within(Duration::from_secs(10))
    .with_situation_updates(true)
    .renewing_notes_after(Duration::from_millis(10));

  let receiver = standing.receiver.clone();
  let session = Arc::new(session);
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);
  let mut agent = registration(AGENT, "Agent A", vec![AGENT], None);

  for (name, value) in settings.as_object().unwrap() {
    agent.row.insert(name.clone(), value.clone());
  }

  standing.agency.registering(vec![agent]);
  standing.agency.carrying_on(session.clone());
  // A push into a working send goes in, as the words a talk's session hears mid-round do.
  *standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  receiver.hold_runner(Arc::new(runner.clone()));

  rows::allow_chat(scratch.db(), WORK).await.unwrap();

  Talking {
    front: front_of(data, standing),
    scratch,
    session,
    runner,
  }
}

fn apart() -> Value {
  json!({ "liveAnswer": "separate" })
}

// Spans no test waits out.
const HELD: Duration = Duration::from_secs(600);
const SOON: Duration = Duration::from_millis(100);

fn answering() -> StandInSession {
  StandInSession::new(MAIN, "Answered.")
}

impl Talking {
  async fn open(&self) {
    let body = json!({ "account": OWNERS_ACCOUNT, "name": "Someone", "since": 0 });
    let (status, answer) = post(&self.front, &format!("/rooms/{ROOM}/live-talks"), body).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
  }

  async fn close(&self) {
    let request = Request::builder()
      .method(Method::DELETE)
      .uri(format!("/rooms/{ROOM}/live-talks"))
      .header("authorization", format!("Bearer {TOKEN}"))
      .header("content-type", "application/json")
      .body(Body::from(json!({ "account": OWNERS_ACCOUNT, "since": 0 }).to_string()))
      .unwrap();
    let status = self.front.routes.clone().oneshot(request).await.unwrap().status();

    assert!(status.is_success(), "{status}");
  }

  // One part said in the talk.
  async fn part(&self, id: u64, text: &str) {
    self.part_held(id, text, 0).await;
  }

  // One part said in the talk, posted `lag` milliseconds after the hearing told it.
  async fn part_held(&self, id: u64, text: &str, lag: u64) {
    let part = |name: &str, value: &str| {
      format!("--line\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
    };
    let heard = json!({ "type": "part", "id": id, "text": text, "from": 0, "to": 33_600, "more": false, "timings": {}, "speaker": null });
    let body = format!(
      "{}{}{}--line\r\ncontent-disposition: form-data; name=\"file\"; filename=\"part.wav\"\r\n\
       content-type: audio/wav\r\n\r\nRIFF-sound\r\n--line--\r\n",
      part("talk", &format!("{ROOM}-0")),
      part("lag", &lag.to_string()),
      part("part", &heard.to_string()),
    );
    let request = Request::post(format!("/rooms/{ROOM}/live-parts"))
      .header("authorization", format!("Bearer {TOKEN}"))
      .header("content-type", "multipart/form-data; boundary=line")
      .body(Body::from(body))
      .unwrap();
    let status = self.front.routes.clone().oneshot(request).await.unwrap().status();

    assert_eq!(status, StatusCode::OK);
  }

  // A sound of the talk.
  async fn heard(&self, name: &str) {
    let part = |name: &str, value: &str| {
      format!("--line\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
    };
    let sound = json!({ "sounds": [{ "name": name, "code": "dog", "score": 0.5 }] });
    let body = format!(
      "{}{}--line\r\ncontent-disposition: form-data; name=\"file\"; filename=\"sound.wav\"\r\n\
       content-type: audio/wav\r\n\r\nRIFF-sound\r\n--line--\r\n",
      part("talk", &format!("{ROOM}-0")),
      part("sound", &sound.to_string()),
    );
    let request = Request::post(format!("/rooms/{ROOM}/live-sounds"))
      .header("authorization", format!("Bearer {TOKEN}"))
      .header("content-type", "multipart/form-data; boundary=line")
      .body(Body::from(body))
      .unwrap();
    let status = self.front.routes.clone().oneshot(request).await.unwrap().status();

    assert_eq!(status, StatusCode::OK);
  }

  // What was said long enough ago that a sound now is not one he wants heard.
  async fn a_while_passes(&self) {
    let aged =
      r#"UPDATE "messages" SET "sent_at" = "sent_at" - 60000, "live" = ("live"::jsonb - 'endedAt')::text"#;

    self.scratch.run(aged, vec![]).await;
  }

  // A line written in the room.
  async fn written(&self, room: i64, message_id: i64, text: &str) {
    let message = said_in(room, message_id, text);
    let road = Room {
      identity: None,
      private_to: None,
      sealed: false,
    };

    self.runner.hand(AGENT, &[], &message, road, false, false).await;
  }

  // The sessions that were handed `words`, in a send or pushed into one, once for each time.
  fn handed(&self, words: &str) -> Vec<String> {
    let sent = self.session.carried().into_iter().filter(|(_, prompt)| prompt.contains(words));
    let pushed = self.front.standing.agency.pushes.lock().unwrap().clone();

    sent
      .map(|(session, _)| session)
      .chain(pushed.into_iter().filter(|push| push.1.contains(words)).map(|push| push.0))
      .collect()
  }

  async fn reaches(&self, words: &str) {
    until(words, || !self.handed(words).is_empty()).await;
  }

  async fn rests(&self) {
    until("the rounds' end", || self.runner.idle() && !self.session.working()).await;
  }

  // One pass over the pending rows, no cold wake held.
  async fn pass(&self) {
    let receiver = self.front.receiver();

    instructions::deliver_pending(&receiver, &self.runner, &mut 0, now_ms(), 0)
      .await
      .unwrap();
  }

  // A line the talk's session says in the room, as its `say` does.
  async fn answers(&self, session: &str, words: &str) {
    let saying = Saying {
      words: words.to_owned(),
      send: None,
      reply_to: None,
      via: None,
      spoken: None,
    };

    self.runner.say(AGENT, Some(session), ROOM, ROOM, saying).await.unwrap();
  }

  // The talk's session handing something over, as its `talk_report` does.
  async fn hands_over(&self, session: &str, kind: &str, content: &str) -> (StatusCode, Value) {
    let asker =
      json!({ "room": ROOM, "agentName": AGENT, "session": session, "by": format!("chat:{ROOM}") });
    let body = json!({ "asker": asker, "kind": kind, "content": content });

    post(&self.front, &format!("/rooms/{ROOM}/talk-reports"), body).await
  }

  // Every row not delivered, handed at the moment given.
  async fn handed_at(&self, at: Option<i64>) {
    let marked = Statement::from_sql_and_values(
      DbBackend::Postgres,
      r#"UPDATE "instructions" SET "handed_at" = $1 WHERE "delivered_at" IS NULL"#,
      [at.into()],
    );

    self.scratch.db().execute(marked).await.unwrap();
  }

  // What the talk's session is answered for a `speak`, taken or refused.
  async fn asks_to_speak(&self, text: &str) -> Value {
    let asker = json!({ "room": ROOM, "agentName": AGENT, "session": LIVE, "by": format!("chat:{ROOM}") });
    let body = json!({ "asker": asker, "tool": "speak", "input": { "text": text } });
    let (status, answer) = post(&self.front, "/sends", body).await;

    assert_eq!(status, StatusCode::OK, "{answer}");

    answer
  }

  // A `say` or `speak` of the named session into the room, as its send tool asks it.
  async fn sends(&self, session: &str, tool: &str, text: &str) -> Value {
    self.sends_with(session, tool, json!({ "text": text })).await
  }

  async fn sends_with(&self, session: &str, tool: &str, input: Value) -> Value {
    let asker =
      json!({ "room": ROOM, "agentName": AGENT, "session": session, "by": format!("chat:{ROOM}") });
    let body = json!({ "asker": asker, "tool": tool, "input": input });
    let (status, answer) = post(&self.front, "/sends", body).await;

    assert_eq!((status, &answer["refusal"]), (StatusCode::OK, &Value::Null), "{answer}");

    answer
  }

  // How often the room holds a line with these words.
  async fn lines_saying(&self, words: &str) -> i64 {
    let asked = Statement::from_sql_and_values(
      DbBackend::Postgres,
      r#"SELECT COUNT(*) AS "lines" FROM "messages" WHERE "chat_id" = $1 AND "text" = $2"#,
      [ROOM.into(), words.into()],
    );

    self.scratch.db().query_one(asked).await.unwrap().unwrap().try_get("", "lines").unwrap()
  }

  // The rows ever queued for either lane in the talk's room.
  async fn ever_queued(&self) -> i64 {
    let asked = Statement::from_sql_and_values(
      DbBackend::Postgres,
      r#"SELECT COUNT(*) AS "rows" FROM "instructions" WHERE "chat_id" = $1"#,
      [ROOM.into()],
    );

    self.scratch.db().query_one(asked).await.unwrap().unwrap().try_get("", "rows").unwrap()
  }

  // The rows the working session is owed that no round of its has taken, each with whether it rides.
  async fn riding(&self) -> Vec<(String, i64)> {
    let asked = Statement::from_sql_and_values(
      DbBackend::Postgres,
      r#"SELECT "text", "rides" FROM "instructions"
         WHERE "chat_id" = $1 AND "delivered_at" IS NULL AND "handed_at" IS NULL ORDER BY "id""#,
      [ROOM.into()],
    );
    let rows = self.scratch.db().query_all(asked).await.unwrap();

    rows
      .iter()
      .map(|row| (row.try_get("", "text").unwrap(), row.try_get("", "rides").unwrap()))
      .collect()
  }

  // The rows queued for the working session in the talk's room.
  async fn rows(&self) -> Vec<String> {
    let asked = Statement::from_sql_and_values(
      DbBackend::Postgres,
      r#"SELECT "text" FROM "instructions" WHERE "chat_id" = $1 ORDER BY "id""#,
      [ROOM.into()],
    );

    let rows = self.scratch.db().query_all(asked).await.unwrap();

    rows.iter().map(|row| row.try_get("", "text").unwrap()).collect()
  }

  async fn row(&self) -> String {
    let waited = tokio::time::timeout(Duration::from_secs(20), async {
      loop {
        if let Some(row) = self.rows().await.pop() {
          return row;
        }

        tokio::time::sleep(Duration::from_millis(5)).await;
      }
    });

    waited.await.expect("the talk's row never came")
  }
}

#[tokio::test]
async fn the_talk_s_session_is_told_the_talk_before_its_first_word_which_goes_to_it_alone() {
  let talk = talking(answering().holding_the_first(), apart(), HELD, HELD).await;

  situation::write(talk.scratch.db(), ROOM, "the working session is measuring a bench", None)
    .await
    .unwrap();
  talk.written(WORK, 1, "a long piece of work").await;
  until("the main lane's send", || talk.session.working()).await;

  talk.open().await;
  talk.part(1, "a word said aloud").await;
  talk.reaches("a word said aloud").await;
  // The opening note may list the line as well as the push that hands it, both to the talk's session.
  let got = talk.handed("a word said aloud");

  assert!(got.iter().all(|session| session == LIVE), "the working session never gets it: {got:?}");

  let carried = talk.session.carried();
  let opening = carried.iter().position(|(session, _)| session == LIVE).expect("an opening");
  let (_, note) = &carried[opening];

  assert!(note.contains(OPENS), "{note}");
  assert!(
    note.lines().any(|line| line.starts_with(&format!("[chat:{ROOM}][user:"))),
    "the speaker is named before the first word: {note}"
  );
  assert!(
    note.contains("the working session is measuring a bench"),
    "the standing note rides it: {note}"
  );

  talk.session.let_go();
  talk.rests().await;
}

#[tokio::test]
async fn settings_that_name_the_working_session_or_say_nothing_leave_the_talk_with_it() {
  for settings in [json!({ "liveAnswer": "working" }), json!({})] {
    let talk = talking(answering(), settings, HELD, HELD).await;

    talk.open().await;
    talk.part(1, "a word said aloud").await;
    talk.reaches("a word said aloud").await;

    assert_eq!(talk.handed("a word said aloud"), [MAIN]);
    assert!(talk.handed(OPENS).is_empty());
  }
}

#[tokio::test]
async fn a_talk_s_session_that_fails_twice_leaves_the_words_to_the_working_session_once() {
  let talk = talking(answering().failing_at("@live-"), apart(), HELD, HELD).await;

  talk.open().await;
  talk.part(1, "a word said aloud").await;
  until("the working session's answer", || {
    talk.handed("a word said aloud").contains(&MAIN.to_owned())
  })
  .await;
  talk.rests().await;

  let working: Vec<_> =
    talk.handed("a word said aloud").into_iter().filter(|session| session == MAIN).collect();

  assert_eq!(working.len(), 1);

  // The web's reconnect of the same talk leaves it with the working session.
  talk.open().await;
  talk.part(2, "said after it fell").await;
  talk.reaches("said after it fell").await;
  talk.rests().await;

  assert_eq!(talk.handed("said after it fell"), [MAIN]);

  // A row addressed to the lane of a talk that fell is the working session's.
  let row = Queued {
    lane: Addressed::Live,
    ..Queued::default()
  };

  instructions::queue(talk.scratch.db(), AGENT, ROOM, "a result nobody there takes", &row)
    .await
    .unwrap();
  talk.pass().await;
  talk.reaches("a result nobody there takes").await;

  assert_eq!(talk.handed("a result nobody there takes"), [MAIN]);
}

#[tokio::test]
async fn a_reconnect_goes_on_the_same_talk_and_a_lost_one_does_not_keep_the_room() {
  let talk = talking(answering(), apart(), HELD, HELD).await;

  talk.open().await;
  talk.reaches(OPENS).await;
  talk.rests().await;
  talk.close().await;
  talk.open().await;
  talk.part(1, "said after the reconnect").await;
  talk.reaches("said after the reconnect").await;

  assert_eq!(talk.handed("said after the reconnect"), [LIVE]);
  assert_eq!(talk.handed(OPENS).len(), 1, "no second opening");

  // Never closed: once nothing is heard for the idle span, what is written goes on to the working session.
  let talk = talking(answering(), apart(), HELD, SOON).await;

  talk.open().await;
  talk.reaches(OPENS).await;
  let receiver = talk.front.receiver();

  until("the room handed back", || !receiver.talk_lanes().answers(ROOM)).await;
  talk.written(ROOM, 900, "written long after").await;
  talk.reaches("written long after").await;

  assert_eq!(talk.handed("written long after"), [MAIN]);
}

#[tokio::test]
async fn a_talk_reconnected_after_a_rest_and_dropped_again_gives_the_room_back() {
  let talk = talking(answering(), apart(), HELD, SOON).await;
  let receiver = talk.front.receiver();

  for _ in 0..2 {
    talk.open().await;
    until("the room handed back", || !receiver.talk_lanes().answers(ROOM)).await;
  }

  talk.written(ROOM, 900, "written long after").await;
  talk.reaches("written long after").await;

  assert_eq!(talk.handed("written long after"), [MAIN]);
}

#[tokio::test]
async fn a_talk_s_end_hands_its_summary_over_once_and_leaves_its_session_resting() {
  let talk = talking(answering(), apart(), SOON, HELD).await;

  talk.open().await;
  talk.part(1, "the first thing").await;
  talk.reaches("the first thing").await;
  talk.part(2, "the second thing").await;
  talk.reaches("the second thing").await;
  talk.rests().await;
  talk.close().await;

  let row = talk.row().await;

  assert!(row.contains("Answered."), "{row}");
  assert_eq!(talk.handed(SUMMARY_ASK), [LIVE]);
  assert!(talk.handed(AGAIN).is_empty(), "the ask to sum up opens nothing");
  talk.rests().await;
  assert_eq!(talk.rows().await.len(), 1);
  assert!(talk.front.standing.agency.ended().is_empty(), "the session rests");

  // The next talk of a session kept is told only what passed since.
  let receiver = talk.front.receiver();

  until("the talk gone", || !receiver.talk_lanes().stands(ROOM)).await;
  talk.open().await;
  talk.reaches(AGAIN).await;
  assert_eq!(talk.handed(OPENS).len(), 1);
}

#[tokio::test]
async fn a_summary_the_talk_s_session_cannot_write_is_the_talk_s_lines() {
  let talk = talking(answering(), apart(), SOON, HELD).await;

  talk.open().await;
  talk.part(1, "the first thing").await;
  talk.part(2, "the second thing").await;
  talk.reaches("the second thing").await;
  talk.rests().await;
  talk.session.end_as(Some(json!({ "outcome": "failed", "reason": "the program died" })));
  talk.close().await;

  let row = talk.row().await;

  assert!(row.contains("the first thing") && row.contains("the second thing"), "{row}");
}

#[tokio::test]
async fn a_talk_left_open_by_a_stopped_process_is_handed_over_by_its_lines() {
  let talk = talking(answering(), apart(), HELD, HELD).await;

  talk.open().await;
  talk.part(1, "the first thing").await;
  talk.part(2, "the second thing").await;
  talk.reaches("the second thing").await;
  talk.rests().await;

  let receiver = talk.front.receiver();

  talk_lane::recover(&receiver).await.unwrap();
  talk_lane::recover(&receiver).await.unwrap();

  let rows = talk.rows().await;

  assert_eq!(rows.len(), 1, "{rows:?}");
  assert!(rows[0].contains("the second thing"));
}

#[tokio::test]
async fn with_no_exchange_nothing_passes_either_way() {
  let settings = json!({ "liveAnswer": "separate", "liveExchange": false });
  let talk = talking(answering(), settings, SOON, HELD).await;

  situation::write(talk.scratch.db(), ROOM, "the working session is measuring a bench", None)
    .await
    .unwrap();
  talk.open().await;
  talk.part(1, "the first thing").await;
  talk.part(2, "the second thing").await;
  talk.reaches("the second thing").await;
  talk.written(ROOM, 900, "written during the talk").await;
  talk.reaches("written during the talk").await;
  talk.rests().await;

  assert_eq!(talk.handed("written during the talk"), [MAIN]);
  assert!(!talk.handed("measuring a bench").contains(&LIVE.to_owned()));

  talk.close().await;

  let receiver = talk.front.receiver();

  until("the talk gone", || !receiver.talk_lanes().stands(ROOM)).await;

  assert!(talk.handed(SUMMARY_ASK).is_empty());
  assert!(talk.rows().await.is_empty());
}

#[tokio::test]
async fn two_rounds_in_one_room_s_agent_are_told_apart_by_the_session_each_call_names() {
  let talk = talking(answering().holding_sends(&[1, 2]), apart(), HELD, HELD).await;

  talk.written(WORK, 1, "a long piece of work").await;
  until("the main lane's send", || talk.session.working()).await;
  talk.open().await;
  until("the talk's send", || talk.session.carried().len() == 2).await;

  let asks = |session: Option<&str>, room| talk.runner.asking_round(AGENT, session, room);

  assert!(asks(Some(LIVE), ROOM) && asks(Some(MAIN), WORK));
  assert!(!asks(Some(LIVE), WORK), "a talk's call reaches no other lane's round");
  assert!(!asks(Some(MAIN), ROOM), "the working session's call reaches no talk's round");
  assert!(!asks(Some("agent-b@live-42"), ROOM), "another agent's session is no lane of this one");
  assert_eq!(talk.runner.answering(AGENT).len(), 2);

  let says = |session: &'static str, room| {
    let saying = Saying {
      words: "a line".to_owned(),
      send: None,
      reply_to: None,
      via: None,
      spoken: None,
    };

    talk.runner.say(AGENT, Some(session), room, room, saying)
  };

  assert!(says(LIVE, ROOM).await.is_ok());
  assert!(says(MAIN, WORK).await.is_ok());
  assert!(says(LIVE, WORK).await.is_err());
  assert!(says(MAIN, ROOM).await.is_err());

  talk.session.let_go();
  talk.session.let_go();
}

#[tokio::test]
async fn what_was_answered_gathers_in_one_report_that_wakes_nothing() {
  let talk = talking(answering().holding_sends(&[2, 3, 4]), apart(), HELD, HELD).await;

  talk.open().await;
  talk.reaches(OPENS).await;
  talk.rests().await;

  for (part, (words, answer)) in
    [("how are you", "quite well"), ("and the weather", "rainy")].into_iter().enumerate()
  {
    talk.part(part as u64 + 1, words).await;
    until("the part's send", || !talk.handed(words).is_empty() && talk.session.working()).await;
    talk.answers(LIVE, answer).await;
    talk.session.let_go();
    talk.rests().await;
  }

  let waited = tokio::time::timeout(Duration::from_secs(20), async {
    while !talk.riding().await.iter().any(|(text, _)| text.contains("rainy")) {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  });

  waited.await.expect("both exchanges never gathered");

  let rows = talk.riding().await;
  let (text, rides) = rows.first().expect("a gathered report");

  assert_eq!((rows.len(), *rides), (1, 2), "{rows:?}");

  for said in ["how are you", "quite well", "and the weather", "rainy"] {
    assert!(text.contains(said), "{said}: {text}");
  }

  talk.pass().await;
  assert!(talk.handed("quite well").iter().all(|session| session == LIVE), "nothing wakes for it");

  // The round it rides hears it, and may set an answer right aloud.
  instructions::deliver_riders(&talk.front.receiver(), &talk.runner, AGENT, ROOM)
    .await
    .unwrap();
  talk.reaches("quite well").await;
  until("the round reading it", || talk.handed("quite well").contains(&MAIN.to_owned())).await;
  assert!(
    !talk.runner.in_quiet_round(AGENT, Some(MAIN), ROOM),
    "its say is not refused as a quiet round's"
  );
  talk.answers(MAIN, "no, sunny").await;
  talk.session.let_go();
}

#[tokio::test]
async fn a_cancel_handed_over_joins_the_round_working_in_another_room_without_cutting_it() {
  let settings = json!({ "liveAnswer": "separate", "sessionScope": "agent" });
  let talk = talking(answering().holding_sends(&[1, 2]), settings, HELD, HELD).await;

  talk.written(WORK, 1, "a long piece of work").await;
  until("the main lane's send", || talk.session.working()).await;
  talk.open().await;
  until("the talk's send", || talk.session.carried().len() == 2).await;

  let (refused, answer) = talk.hands_over(MAIN, "cancel", "drop the bench").await;

  assert_eq!((refused, answer["code"].as_str()), (StatusCode::FORBIDDEN, Some("not-talk-session")));

  talk.part(1, "stop the bench").await;
  until("the talk's words", || !talk.handed("stop the bench").is_empty()).await;

  let (status, answer) = talk.hands_over(LIVE, "cancel", "drop the bench").await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  talk.pass().await;
  talk.reaches("drop the bench").await;

  assert_eq!(talk.handed("drop the bench"), [MAIN]);
  // The last push is the handed work: it cuts nothing, where the talk's own words do.
  assert_eq!(talk.front.standing.agency.pushed_now.lock().unwrap().last(), Some(&false));

  // Who spoke in the talk is among those the round answers, and nothing else is brought into it.
  let rounds = talk.runner.answering(AGENT);
  let working = rounds.iter().find(|round| round.room == WORK).expect("the round in the other room");

  assert!(working.peoples.contains(&OWNER) && !working.brought_in, "{working:?}");

  // Held by that round, it is not taken for one no conversation holds.
  instructions::reconcile(talk.scratch.db(), &talk.runner).await.unwrap();
  talk.pass().await;

  assert_eq!(talk.handed("drop the bench"), [MAIN]);

  talk.session.let_go();
  talk.session.let_go();
}

#[tokio::test]
async fn with_no_exchange_the_talk_hands_nothing_over() {
  let settings = json!({ "liveAnswer": "separate", "liveExchange": false });
  let talk = talking(answering().holding_the_first(), settings, HELD, HELD).await;

  talk.open().await;
  until("the talk's send", || talk.session.working()).await;

  let (status, answer) = talk.hands_over(LIVE, "ask", "the bench").await;

  assert_eq!((status, answer["code"].as_str()), (StatusCode::CONFLICT, Some("exchange-off")));
  assert!(talk.riding().await.is_empty());
  talk.session.let_go();
}

#[tokio::test]
async fn rows_addressed_to_the_two_lanes_reach_each_its_own_and_are_never_let_go_for_failing() {
  let talk = talking(answering(), apart(), SOON, HELD).await;
  let db = talk.scratch.db();
  let row = |lane| Queued {
    publisher: Some("live-talk"),
    lane,
    ..Queued::default()
  };

  talk.open().await;
  talk.reaches(OPENS).await;
  talk.rests().await;
  instructions::queue(db, AGENT, ROOM, "a result for the talk", &row(Addressed::Live))
    .await
    .unwrap();

  let id = instructions::queue(db, AGENT, ROOM, "a report for the work", &row(Addressed::Room))
    .await
    .unwrap();

  // Handed, failed past the limit any other row is let go at, and cut off by a restart: still owed.
  talk.handed_at(Some(1)).await;

  for _ in 0..6 {
    let given = instructions::give_back(db, "a-round", &[id], true, "the program died").await.unwrap();

    assert_eq!(given, [id], "it waits again however often it failed");
    talk.handed_at(Some(1)).await;
  }

  instructions::requeue_interrupted(db).await.unwrap();
  assert_eq!(talk.riding().await.len(), 2, "both wait again");
  talk.pass().await;
  talk.reaches("a result for the talk").await;
  talk.reaches("a report for the work").await;
  talk.rests().await;
  talk.pass().await;

  assert_eq!(talk.handed("a result for the talk"), [LIVE]);
  assert_eq!(talk.handed("a report for the work"), [MAIN]);

  // What still waits for the talk's lane when it ends is the working lane's.
  instructions::queue(db, AGENT, ROOM, "a late result", &row(Addressed::Live))
    .await
    .unwrap();
  talk.close().await;

  let receiver = talk.front.receiver();

  until("the talk gone", || !receiver.talk_lanes().stands(ROOM)).await;
  talk.pass().await;
  talk.reaches("a late result").await;

  assert_eq!(talk.handed("a late result"), [MAIN]);
}

#[tokio::test]
async fn a_talk_too_short_to_sum_up_is_reported_as_it_ends() {
  let talk = talking(answering(), apart(), SOON, HELD).await;

  talk.open().await;
  talk.part(1, "the only thing").await;
  talk.reaches("the only thing").await;
  talk.rests().await;
  talk.close().await;

  let row = talk.row().await;

  assert!(row.contains("the only thing"), "{row}");
  assert!(talk.handed(SUMMARY_ASK).is_empty());
}

#[tokio::test]
async fn what_is_handed_over_goes_at_once_until_it_has_failed_too_often() {
  let talk = talking(answering(), apart(), SOON, HELD).await;
  let db = talk.scratch.db();
  let receiver = talk.front.receiver();
  let row = Queued {
    publisher: Some("live-talk"),
    ..Queued::default()
  };
  // A pass just after another row woke a cold session.
  let pass = async || {
    let mut woken = now_ms();

    instructions::deliver_pending(&receiver, &talk.runner, &mut woken, now_ms(), 3_600_000)
      .await
      .unwrap();
  };
  let id = instructions::queue(db, AGENT, ROOM, "work to hold back", &row).await.unwrap();

  for _ in 0..6 {
    instructions::give_back(db, "a-round", &[id], true, "the program died").await.unwrap();
  }

  pass().await;
  instructions::queue(db, AGENT, ROOM, "work to do now", &row).await.unwrap();
  pass().await;
  talk.reaches("work to do now").await;

  assert!(talk.handed("work to hold back").is_empty());
}

#[tokio::test]
async fn what_the_working_session_says_into_the_talk_s_room_is_told_there_once_by_the_talk() {
  let talk = talking(answering().holding_sends(&[2]), apart(), HELD, HELD).await;

  talk.open().await;
  talk.reaches(OPENS).await;
  talk.rests().await;

  let answer = talk.sends(MAIN, "say", "the bench is done").await;

  assert!(answer["lines"][0].as_str().unwrap().contains("not in the room yet"), "{answer}");
  assert_eq!(talk.lines_saying("the bench is done").await, 0);

  talk.pass().await;
  talk.reaches("the bench is done").await;
  until("the round telling it", || talk.session.working()).await;
  talk.sends(LIVE, "say", "the bench is done").await;

  assert_eq!(talk.lines_saying("the bench is done").await, 1);
  assert_eq!(talk.handed("the bench is done"), [LIVE]);
  talk.session.let_go();
}

#[tokio::test]
async fn once_no_talk_takes_them_words_go_to_the_working_session_and_notices_of_sends_go_nowhere() {
  let talk = talking(answering(), apart(), SOON, HELD).await;
  let receiver = talk.front.receiver();

  talk.open().await;
  talk.reaches(OPENS).await;
  talk.rests().await;
  talk_handdown::handed_down(&receiver, ROOM, AGENT, "say", "words nobody told")
    .await
    .unwrap();
  talk_handdown::sent(&receiver, ROOM, AGENT, "a file", "the chart").await.unwrap();
  talk.close().await;
  until("the talk gone", || !receiver.talk_lanes().stands(ROOM)).await;
  talk.pass().await;
  talk.reaches("words nobody told").await;
  talk.rests().await;
  talk.pass().await;

  assert_eq!(talk.handed("words nobody told"), [MAIN]);
  assert!(talk.handed("the chart").is_empty());
}

#[tokio::test]
async fn a_send_of_the_talk_s_session_carries_the_working_state_where_it_changed() {
  let talk = talking(answering(), apart(), HELD, HELD).await;
  let agency = &talk.front.standing.agency;

  talk.open().await;
  talk.reaches("[work] now: idle").await;
  talk.rests().await;

  for job in [
    json!({ "id": 7, "holderName": AGENT, "roleName": "coder", "itemId": 12 }),
    json!({ "id": 8, "holderName": "agent-b", "roleName": "coder", "itemId": 13 }),
  ] {
    agency.running.lock().unwrap().push(serde_json::from_value(job).unwrap());
  }
  talk.part(1, "how is it going").await;
  talk.reaches("how is it going").await;
  talk.rests().await;
  talk.part(2, "and now").await;
  talk.reaches("job 7 as coder on item 12").await;
  talk.rests().await;
  talk.part(3, "and then").await;
  talk.reaches("and then").await;
  talk.rests().await;

  assert_eq!(talk.handed("job 7 as coder"), [LIVE], "unchanged, it is not told again");
  assert!(
    talk.handed("[work]").iter().all(|session| session == LIVE),
    "nothing asks the working session"
  );
  assert!(talk.handed("job 8").is_empty(), "another agent's job is not told");
}

#[tokio::test]
async fn with_no_exchange_nothing_is_queued_and_the_working_session_s_speech_goes_out_written() {
  let settings = json!({ "liveAnswer": "separate", "liveExchange": false });
  // The working session's round stays open until its `speak` has arrived.
  let talk = talking(answering().holding_sends(&[3]), settings, SOON, HELD).await;

  talk.open().await;
  talk.reaches(OPENS).await;
  talk.rests().await;
  talk.part(1, "start the bench").await;
  talk.reaches("start the bench").await;
  talk.rests().await;

  talk.written(ROOM, 2, "typed work").await;
  until("the working session's send", || !talk.handed("typed work").is_empty()).await;
  talk.sends(MAIN, "speak", "the result is in").await;
  talk.session.let_go();
  talk.rests().await;

  assert_eq!(talk.lines_saying("the result is in").await, 1);
  talk.close().await;

  let receiver = talk.front.receiver();

  until("the talk gone", || !receiver.talk_lanes().stands(ROOM)).await;

  assert_eq!(talk.ever_queued().await, 0);
  assert!(talk.handed("[work]").is_empty());
}

#[tokio::test]
async fn work_in_a_room_the_talk_s_room_may_not_see_is_told_only_as_busy() {
  let settings = json!({ "liveAnswer": "separate", "sessionScope": "agent" });
  let talk = talking(answering().holding_sends(&[1]), settings, HELD, HELD).await;

  talk.written(WORK, 1, "a long piece of work").await;
  until("the main lane's send", || talk.session.working()).await;
  talk.open().await;
  talk.reaches("[work] now:").await;

  assert_eq!(talk.handed("[work] now: busy elsewhere"), [LIVE]);
  assert!(talk.handed("in chat -601").is_empty());
  talk.session.let_go();
}

#[tokio::test]
async fn a_voice_note_of_the_working_session_goes_out_at_once_and_the_talk_is_only_told() {
  let talk = talking(answering().holding_sends(&[2]), apart(), HELD, HELD).await;

  talk.open().await;
  talk.reaches(OPENS).await;
  talk.rests().await;
  talk.written(WORK, 1, "send the chart").await;
  until("the main lane's send", || talk.session.working()).await;

  let file = tempfile::NamedTempFile::new().unwrap();

  std::fs::write(file.path(), "chart").unwrap();

  let asker = json!({ "room": ROOM, "agentName": AGENT, "session": MAIN, "by": format!("chat:{WORK}") });
  let input = json!({ "path": file.path(), "said": "the chart", "transcript": "the chart" });
  let body = json!({ "asker": asker, "tool": "voice", "input": input });
  let (status, answer) = post(&talk.front, "/sends", body).await;

  assert_eq!((status, &answer["refusal"]), (StatusCode::OK, &Value::Null), "{answer}");
  talk.pass().await;
  talk.reaches("sent a voice note into chat 42").await;

  assert_eq!(talk.handed("sent a voice note into chat 42"), [LIVE]);
  talk.session.let_go();
}

// Talks on, answered apart and told of the working session's work.
fn told() -> Value {
  json!({ "liveAnswer": "separate", "liveOn": true })
}

const NOTE: &str = "Bench stands at two of five runs; ask which model comes next.";
const NOTE_ASK: &str = "situation note, room ";

impl Talking {
  // Something the working session is to do in `room`, which its round says no line of.
  async fn works(&self, room: i64, words: &str) {
    let queued = Queued {
      publisher: Some("job"),
      ..Queued::default()
    };

    instructions::queue(self.scratch.db(), AGENT, room, words, &queued).await.unwrap();
    self.pass().await;
  }

  // Passes over the pending rows until `words` reached a session.
  async fn passes_to(&self, words: &str) {
    let waited = tokio::time::timeout(Duration::from_secs(20), async {
      while self.handed(words).is_empty() {
        self.pass().await;
        tokio::time::sleep(Duration::from_millis(5)).await;
      }
    });

    waited.await.expect("the words never reached a session")
  }

  async fn note(&self) -> Option<String> {
    situation::read(self.scratch.db(), ROOM).await.unwrap()
  }
}

#[tokio::test]
async fn a_working_round_renews_the_note_a_later_talk_opens_on() {
  let session = answering().showing_situations().answering(&["Done.", NOTE]);
  let talk = talking(session, told(), HELD, HELD).await;

  talk.works(ROOM, "the bench job ended").await;

  let waited = tokio::time::timeout(Duration::from_secs(20), async {
    while talk.note().await.is_none() {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  });

  waited.await.expect("the note was never renewed");
  talk.open().await;
  talk.reaches(NOTE).await;

  assert_eq!(talk.note().await.as_deref(), Some(NOTE));
  assert_eq!(talk.handed(NOTE), [LIVE]);
}

#[tokio::test]
async fn a_note_renewed_during_a_talk_reaches_the_talk_s_session_once() {
  let session = answering().showing_situations().answering(&["ready", "Done.", NOTE]);
  let talk = talking(session, told(), HELD, HELD).await;

  talk.open().await;
  talk.reaches(OPENS).await;
  talk.rests().await;
  talk.works(ROOM, "the bench job ended").await;
  talk.passes_to(NOTE).await;
  talk.rests().await;
  talk.pass().await;

  assert_eq!(talk.handed(NOTE), [LIVE]);
}

#[tokio::test]
async fn work_of_the_one_session_in_another_room_renews_the_talk_room_s_note() {
  let mut settings = told();

  settings["sessionScope"] = json!("agent");

  let session = answering().showing_situations().answering(&["ready", "Done.", "", NOTE]);
  let talk = talking(session, settings, HELD, HELD).await;

  let named = Statement::from_sql_and_values(
    DbBackend::Postgres,
    r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
    [WORK.into(), AGENT.into()],
  );

  talk.scratch.db().execute(named).await.unwrap();
  talk.open().await;
  talk.reaches(OPENS).await;
  talk.rests().await;
  talk.works(WORK, "the bench job ended").await;
  talk.passes_to(NOTE).await;

  assert_eq!(talk.note().await.as_deref(), Some(NOTE));
  assert_eq!(talk.handed(NOTE), [LIVE]);
}

#[tokio::test]
async fn with_no_exchange_a_working_round_writes_no_note_for_the_talk() {
  let mut settings = told();

  settings["liveExchange"] = json!(false);

  let talk = talking(answering().showing_situations(), settings, HELD, HELD).await;

  talk.works(ROOM, "the bench job ended").await;
  talk.reaches("the bench job ended").await;
  talk.rests().await;
  talk.works(ROOM, "another job ended").await;
  talk.reaches("another job ended").await;
  talk.rests().await;

  assert!(talk.handed(NOTE_ASK).is_empty());
}

#[tokio::test]
async fn words_that_come_while_a_note_is_renewed_are_taken_once() {
  let session = answering().showing_situations().holding_sends(&[2]);
  let talk = talking(session, told(), HELD, HELD).await;

  talk.works(ROOM, "the bench job ended").await;
  until("the note's send", || !talk.handed(NOTE_ASK).is_empty()).await;
  talk.written(ROOM, 1, "are you still there").await;
  talk.reaches("are you still there").await;
  talk.session.let_go();
  talk.rests().await;

  assert_eq!(talk.handed("are you still there"), [MAIN]);
}

#[tokio::test]
async fn a_talk_session_opened_anew_is_told_the_room_s_brief_again() {
  let talk = talking(answering(), apart(), HELD, HELD).await;
  let receiver = talk.front.receiver();

  brief::set(talk.scratch.db(), ROOM, Some("keep the answers on the bench"), 1)
    .await
    .unwrap();

  // What a session of this name was told before it was cleared away.
  let (_, owed) = room_brief::line(&receiver, AGENT, false, ROOM, LIVE).await.unwrap().unwrap();

  room_brief::told(&receiver, owed, Some(LIVE)).await;
  talk.open().await;
  talk.reaches(OPENS).await;
  talk.rests().await;
  talk.part(1, "a word said aloud").await;
  talk.reaches("keep the answers on the bench").await;
  talk.rests().await;
  talk.part(2, "and another").await;
  talk.reaches("and another").await;
  talk.rests().await;

  assert_eq!(talk.handed("keep the answers on the bench"), [LIVE]);
}

#[tokio::test]
async fn a_talk_in_a_linked_room_names_the_room_whose_settings_it_reads() {
  let talk = talking(answering(), apart(), HELD, HELD).await;
  let db = talk.scratch.db();
  let named = || {
    let starts = talk.session.settings_rooms.lock().unwrap();

    starts
      .iter()
      .rev()
      .find(|(scope, _)| *scope == Scope::LiveTalk { room: ROOM })
      .unwrap()
      .1
  };
  let say = async |id, words: &str| {
    talk.part(id, words).await;
    talk.reaches(words).await;
    talk.rests().await;
  };

  assert!(program_room::set(db, ROOM, WORK, None, 1).await.unwrap());
  talk.open().await;
  say(1, "while it is linked").await;
  assert_eq!(named(), Some(WORK));

  // The route that takes the link away has the talk's kept session started again.
  let unlink = Request::delete(format!("/rooms/{ROOM}/program-room?programRoom={WORK}"))
    .header("authorization", format!("Bearer {TOKEN}"))
    .body(Body::empty())
    .unwrap();
  let status = talk.front.routes.clone().oneshot(unlink).await.unwrap().status();

  assert_eq!(status, StatusCode::OK);
  say(2, "once it is unlinked").await;
  assert_eq!(named(), None);

  assert!(program_room::set(db, ROOM, WORK, None, 3).await.unwrap());
  archived::set(db, WORK, "90", true, 4).await.unwrap();
  talk.front.receiver().talk_lanes().forget_session(ROOM);
  say(3, "while the other room is archived").await;
  assert_eq!(named(), None);
}

#[tokio::test]
async fn a_sound_soon_after_his_words_reaches_the_talk_with_the_exchange_off() {
  let settings = json!({ "liveAnswer": "separate", "liveExchange": false });
  let talk = talking(answering(), settings, HELD, HELD).await;

  talk.open().await;
  talk.part(1, "listen to this").await;
  talk.reaches("listen to this").await;
  talk.rests().await;
  talk.heard("Dog").await;
  talk.reaches("sound: Dog").await;

  assert_eq!(talk.handed("sound: Dog"), [LIVE]);
}

#[tokio::test]
async fn a_sound_nobody_was_woken_for_reaches_the_end_of_the_talk_and_no_backlog() {
  let talk = talking(answering(), apart(), SOON, HELD).await;

  talk.open().await;
  talk.part(1, "the first thing").await;
  talk.part(2, "the second thing").await;
  talk.reaches("the second thing").await;
  talk.rests().await;
  talk.a_while_passes().await;
  talk.heard("Knock").await;

  let receiver = talk.front.receiver();

  bmo_receiver::chat::restart::resume_backlog(&receiver, &talk.runner).await.unwrap();
  talk.rests().await;
  assert!(talk.handed("sound: Knock").is_empty(), "a held sound starts no round");

  talk.close().await;

  let row = talk.row().await;

  assert!(row.contains("Answered."), "{row}");
  assert!(row.contains("sounds: Knock (message "), "{row}");
}

fn talk_starts(talk: &Talking) -> usize {
  let starts = talk.session.starts.lock().unwrap();

  starts.iter().filter(|scope| matches!(scope, Scope::LiveTalk { .. })).count()
}

#[tokio::test]
async fn a_talk_s_session_is_started_once_and_again_only_where_a_send_is_refused() {
  let talk = talking(answering(), apart(), HELD, HELD).await;

  talk.open().await;
  talk.reaches(OPENS).await;
  talk.rests().await;

  for (id, words) in [(1, "a first word"), (2, "a second word")] {
    talk.part(id, words).await;
    talk.reaches(words).await;
    talk.rests().await;
  }

  assert_eq!(talk_starts(&talk), 1);

  *talk.session.unready.lock().unwrap() = Some("a third word".to_owned());
  talk.part(3, "a third word").await;
  talk.reaches("a third word").await;
  talk.rests().await;

  assert_eq!(talk_starts(&talk), 2);
  assert_eq!(talk.handed("a third word"), [LIVE]);
}

#[tokio::test]
async fn a_word_waits_on_no_job_list_once_the_talk_has_read_it() {
  let talk = talking(answering(), apart(), HELD, HELD).await;

  talk.open().await;
  talk.reaches(OPENS).await;
  talk.rests().await;
  *talk.front.standing.agency.jobs_unanswered.lock().unwrap() = true;
  talk.part(1, "a word said aloud").await;
  talk.reaches("a word said aloud").await;
  talk.rests().await;

  assert!(talk.handed("could not be read").is_empty());
}

#[tokio::test]
async fn a_part_filed_after_a_line_of_a_later_time_still_reaches_the_talk() {
  let talk = talking(answering(), apart(), HELD, HELD).await;

  talk.open().await;
  talk.reaches(OPENS).await;
  talk
    .scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_name", "sent_at", "text")
         VALUES ($1, 1, 'Someone', $2, 'a line written meanwhile')"#,
      vec![ROOM.into(), now_ms().into()],
    )
    .await;
  talk.written(ROOM, 1, "a line written meanwhile").await;
  talk.reaches("a line written meanwhile").await;
  talk.rests().await;
  talk.part_held(1, "words begun before that line", 60_000).await;
  talk.reaches("words begun before that line").await;
  talk.rests().await;

  assert_eq!(talk.handed("words begun before that line"), [LIVE]);
}

#[tokio::test]
async fn a_full_talk_session_is_started_again_before_its_next_send() {
  let talk = talking(answering().full(false), apart(), HELD, HELD).await;

  talk.open().await;
  talk.reaches(OPENS).await;
  talk.rests().await;
  talk.part(1, "a word said aloud").await;
  talk.reaches("a word said aloud").await;
  talk.rests().await;

  assert_eq!(talk_starts(&talk), 2);
}

impl Talking {
  // A part as the hearing told it, posted `lag` milliseconds after, and the message it was kept as.
  async fn says(&self, heard: Value, lag: u64) -> i64 {
    self.answered_to(heard, lag, None).await["messageId"].as_i64().expect("a kept part")
  }

  // The same, `cut` being the line it was said over.
  async fn answered_to(&self, heard: Value, lag: u64, cut: Option<Value>) -> Value {
    let part = |name: &str, value: &str| {
      format!("--line\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
    };
    let body = format!(
      "{}{}{}{}--line\r\ncontent-disposition: form-data; name=\"file\"; filename=\"part.wav\"\r\n\
       content-type: audio/wav\r\n\r\nRIFF-sound\r\n--line--\r\n",
      part("talk", &format!("{ROOM}-0")),
      part("lag", &lag.to_string()),
      part("part", &heard.to_string()),
      cut.map(|cut| part("cut", &cut.to_string())).unwrap_or_default(),
    );
    let request = Request::post(format!("/rooms/{ROOM}/live-parts"))
      .header("authorization", format!("Bearer {TOKEN}"))
      .header("content-type", "multipart/form-data; boundary=line")
      .body(Body::from(body))
      .unwrap();
    let answer = self.front.routes.clone().oneshot(request).await.unwrap();

    assert_eq!(answer.status(), StatusCode::OK);

    let bytes = axum::body::to_bytes(answer.into_body(), usize::MAX).await.unwrap();

    serde_json::from_slice::<Value>(&bytes).unwrap()
  }

  // A part its speaker did not sound finished with.
  async fn unfinished(&self, text: &str) -> i64 {
    let heard = json!({ "type": "part", "id": 1, "text": text, "from": 0, "to": 33_600, "more": true, "timings": {}, "speaker": null });

    self.says(heard, 0).await
  }

  // The quiet after a part, as the web tells it; whether it woke the talk's session.
  async fn quiet(&self, message: i64) -> bool {
    let body = json!({ "talk": format!("{ROOM}-0"), "messageId": message });
    let (status, answer) = post(&self.front, &format!("/rooms/{ROOM}/live-rests"), body).await;

    assert_eq!(status, StatusCode::OK, "{answer}");

    answer["woke"].as_bool().unwrap()
  }

  // A line the agent said in the room at `sent_at`, in a round of its own.
  async fn said_at(&self, message: i64, sent_at: i64) {
    self
      .scratch
      .run(
        r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "agent_name", "round")
           VALUES ($1, $2, -91, 'Agent A', $3, 'Yes.', $4, 'round-1')"#,
        vec![ROOM.into(), message.into(), sent_at.into(), AGENT.into()],
      )
      .await;
  }

  async fn sounded(&self, message: i64, ago: i64, play: i64) -> Value {
    let body = json!({ "talk": format!("{ROOM}-0"), "agoMs": ago, "playMs": play });
    let path = format!("/rooms/{ROOM}/live-lines/{message}/sounded");
    let (status, answer) = put(&self.front, &path, body).await;

    assert_eq!(status, StatusCode::OK, "{answer}");

    answer
  }
}

#[tokio::test]
async fn the_quiet_after_an_unfinished_part_tells_the_talk_once_read_at_once() {
  let talk = talking(answering().holding_the_first(), apart(), HELD, HELD).await;

  talk.open().await;
  until("the opening send", || talk.session.working()).await;

  let first = talk.unfinished("the thing is").await;
  let second = talk.unfinished("no, mine").await;

  talk.reaches("no, mine").await;

  // Another speaker went on from the first, so only the later one is the last word.
  assert!(!talk.quiet(first).await);
  assert!(talk.quiet(second).await);
  assert!(!talk.quiet(second).await);

  let told = format!("since message {second}");

  talk.reaches(&told).await;
  assert_eq!(talk.handed(&told), [LIVE]);
  assert!(talk.handed(&format!("since message {first}")).is_empty());
  assert_eq!(talk.front.standing.agency.pushed_now.lock().unwrap().last(), Some(&true));

  talk.session.let_go();
  talk.rests().await;
}

#[tokio::test]
async fn an_unfinished_part_the_agent_has_answered_wakes_nothing_more() {
  let talk = talking(answering(), apart(), HELD, HELD).await;

  talk.open().await;

  let part = talk.unfinished("so what about").await;

  talk.reaches("so what about").await;
  talk.said_at(900, now_ms()).await;

  assert!(!talk.quiet(part).await);
  talk.rests().await;
}

#[tokio::test]
async fn a_line_heard_sounding_is_timed_then_and_keeps_where_its_time_went() {
  let talk = talking(answering(), apart(), HELD, HELD).await;

  talk.open().await;

  // Its speaker stopped 21 s ago; the engine told it 1 s later, of which 100 ms turning it into words.
  let heard = json!({
    "type": "part", "id": 1, "text": "what is it", "from": 0, "to": 33_600, "more": false, "speaker": null,
    "timings": { "settledMs": 100 }, "beganMs": 3_000, "quietMs": 1_000,
  });
  let part = talk.says(heard, 20_000).await;

  talk.reaches("what is it").await;
  talk.rests().await;

  let ended = bmo_receiver::chat::live::asked_at(
    talk.scratch.db(),
    &[rows::message(talk.scratch.db(), ROOM, part, "record").await.unwrap().unwrap()],
  )
  .await
  .unwrap();
  let line = |kind: &str, name: &str, text: String, at: i64| {
    json!({ "kind": kind, "name": name, "text": text, "at": at })
      .as_object()
      .unwrap()
      .clone()
  };
  let timed = |value: Value| line("time", "", value.to_string(), ended);

  *talk.session.logged.lock().unwrap() = vec![
    timed(
      json!({ "messages": [part], "receivedAt": ended + 1_200, "enteredAt": ended + 1_300, "hooks": [] }),
    ),
    timed(json!({ "messages": [part], "hooks": [
      { "hook": "submit", "at": ended + 1_310, "ms": 400, "recallMs": 300 },
      { "hook": "behind", "at": ended + 1_320, "ms": 900, "recallMs": 900 },
    ] })),
    line("tool", "Bash", "bmo use bmo/speak".to_owned(), ended + 3_000),
  ];
  talk.said_at(900, ended + 3_500).await;

  // Written after the line, and said before it sounded.
  let meanwhile = json!({
    "type": "part", "id": 2, "text": "and then", "from": 0, "to": 33_600, "more": false, "timings": {},
    "speaker": null, "beganMs": 1_000, "quietMs": 500,
  });
  let meanwhile = talk.says(meanwhile, 10_000).await;
  let answer = talk.sounded(900, 1_000, 200).await;
  let (stages, sounded) = (&answer["stages"], answer["sentAt"].as_i64().unwrap());

  for (stage, expected) in [
    ("quietMs", 900),
    ("hearingMs", 100),
    ("keptMs", 200),
    ("enteredMs", 100),
    ("recallMs", 300),
    ("thinkingMs", 1_400),
    ("speakMs", 500),
    ("playMs", 200),
  ] {
    assert_eq!(stages[stage], expected, "{stage}: {stages}");
  }

  let total: i64 = stages
    .as_object()
    .unwrap()
    .iter()
    .filter(|(stage, _)| *stage != "totalMs")
    .map(|(_, ms)| ms.as_i64().unwrap())
    .sum();

  assert_eq!(stages["totalMs"], total, "{stages}");
  assert_eq!(total, sounded - ended);

  // Moved past the words said meanwhile, the line read still leaves them unread.
  let db = talk.scratch.db();

  // Its round writes the line read as it ends, which would write over the position set here.
  tokio::time::timeout(Duration::from_secs(20), async {
    while !rows::is_read(db, ROOM, meanwhile).await.unwrap() {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await
  .expect("the line said meanwhile read");
  talk.rests().await;
  rows::set_last_read(db, ROOM, 900).await.unwrap();
  assert!(!rows::is_read(db, ROOM, meanwhile).await.unwrap());

  // Told again it stays; a second line answering the same part keeps no stages.
  assert_eq!(talk.sounded(900, 0, 0).await, answer);
  talk.said_at(901, now_ms()).await;
  assert_eq!(talk.sounded(901, 0, 0).await["stages"], Value::Null);
}

#[tokio::test]
async fn words_take_back_only_what_has_not_sounded_and_not_without_end() {
  let floor = Floor::new(true);

  floor.said(1);
  floor.sounded(1);
  assert!(floor.outdated(None).is_empty());

  // Spoken over, so it was heard.
  floor.said(2);
  assert!(floor.outdated(Some(2)).is_empty());

  for line in [3, 4] {
    floor.said(line);
    assert_eq!(floor.outdated(None), [line]);
  }

  floor.said(5);
  assert!(floor.outdated(None).is_empty(), "as many in a row as may be were taken back");

  // A listener that tells no sounding leaves every line standing.
  let untold = Floor::new(false);

  untold.said(6);
  assert!(untold.outdated(None).is_empty());
}

fn speaking() -> Value {
  json!({ "liveAnswer": "separate", "voice": "tester" })
}

impl Talking {
  // The standing line said aloud with these words, kept as a voice note of them.
  async fn aloud(&self, words: &str) -> Option<i64> {
    let asked = Statement::from_sql_and_values(
      DbBackend::Postgres,
      r#"SELECT "message_id" FROM "messages"
         WHERE "chat_id" = $1 AND "text" LIKE '%' || $2 AND "deleted_at" IS NULL"#,
      [ROOM.into(), words.into()],
    );
    let row = self.scratch.db().query_one(asked).await.unwrap();

    row.map(|row| row.try_get("", "message_id").unwrap())
  }
}

// A talk whose session is held at its opening, in an agent's own voice that is made at once.
async fn talking_aloud() -> Talking {
  let talk = talking(answering().holding_the_first(), speaking(), HELD, HELD).await;

  *talk.front.standing.voice.state.lock().unwrap() = "done".to_owned();

  talk
}

// The same talk in a room the record answers, where a line is kept ahead of its sound.
async fn talking_on_record() -> Talking {
  let talk = talking_aloud().await;

  providers::choose(talk.scratch.db(), ROOM, &["record".to_owned(), "road-a".to_owned()])
    .await
    .unwrap();

  talk
}

const SAID_FIRST: &str = "The bench is free for the whole afternoon today.";
const ASKED: &str = "Shall I book it for you?";

impl Talking {
  // The talk's session says both sentences aloud, a serious problem marked at the opening and a question before
  // the second.
  async fn speaks_marked(&self) {
    let input = json!({
      "text": format!("{SAID_FIRST} {ASKED}"),
      "alerts": [{ "sound": "trouble" }, { "sound": "question", "before": "Shall I" }],
    });

    self.sends_with(LIVE, "speak", input).await;
  }

  // The sounds each speech was asked with, by name and place.
  fn sounds_asked(&self) -> Vec<Vec<(String, usize)>> {
    let speeches = self.front.standing.voice.briefed().into_iter().filter(|one| one.kind == "speech");

    speeches
      .map(|one| one.alerts.into_iter().map(|alert| (alert.sound, alert.at)).collect())
      .collect()
  }

  // The line kept of those two sentences, its speech asked with the question's sound alone.
  async fn marked_line(&self) -> i64 {
    self.speaks_marked().await;
    assert_eq!(self.sounds_asked(), [question_alone()]);

    self.aloud(&format!("{SAID_FIRST} {ASKED}")).await.expect("the spoken line")
  }
}

fn question_alone() -> Vec<(String, usize)> {
  vec![("question".to_owned(), SAID_FIRST.len() + 1)]
}

// A talk on the record whose listener tells what has sounded, its session held at its opening.
async fn talking_and_telling() -> Talking {
  let talk = talking_on_record().await;
  let body = json!({ "account": OWNERS_ACCOUNT, "name": "Someone", "since": 0, "tellsSounded": true });
  let (status, answer) = post(&talk.front, &format!("/rooms/{ROOM}/live-talks"), body).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  until("the opening send", || talk.session.working()).await;

  talk
}

fn no_wait() -> Value {
  json!({ "type": "part", "id": 1, "text": "no wait", "from": 0, "to": 33_600, "more": false, "timings": {}, "speaker": null })
}

#[tokio::test]
async fn a_talk_s_session_is_heard_with_no_opening_sound_in_the_talk_or_while_a_reconnect_is_awaited() {
  for talk in [talking_on_record().await, talking_aloud().await] {
    talk.open().await;
    until("the opening send", || talk.session.working()).await;
    talk.speaks_marked().await;
    talk.close().await;
    talk.speaks_marked().await;

    assert_eq!(talk.sounds_asked(), [question_alone(), question_alone()]);

    talk.session.let_go();
    talk.rests().await;
  }
}

#[tokio::test]
async fn once_no_reconnect_came_a_note_opens_on_its_sound_again_though_the_talk_is_still_winding_down() {
  let talk = talking(answering().holding_the_first(), speaking(), SOON, HELD).await;
  let receiver = talk.front.receiver();

  *talk.front.standing.voice.state.lock().unwrap() = "done".to_owned();
  talk.open().await;
  until("the opening send", || talk.session.working()).await;
  talk.close().await;
  until("the reconnect given up", || receiver.talk_lanes().beside(ROOM, AGENT).is_none()).await;
  talk.speaks_marked().await;

  assert!(receiver.talk_lanes().stands(ROOM), "the talk's end waits for its round");

  let [question] = question_alone().try_into().unwrap();

  assert_eq!(talk.sounds_asked(), [[("trouble".to_owned(), 0), question]]);

  talk.session.let_go();
  talk.rests().await;
}

#[tokio::test]
async fn a_line_with_a_sound_in_it_is_taken_back_by_newer_words() {
  let talk = talking_and_telling().await;
  let line = talk.marked_line().await;

  assert_eq!(talk.answered_to(no_wait(), 0, None).await["withdrawn"], json!([{ "messageId": line }]));
  assert!(rows::is_deleted(talk.scratch.db(), ROOM, line).await.unwrap());

  talk.session.let_go();
  talk.rests().await;
}

#[tokio::test]
async fn a_line_with_a_sound_in_it_is_timed_as_it_sounds_and_then_stays() {
  let talk = talking_and_telling().await;
  let line = talk.marked_line().await;
  let sent_at = talk.sounded(line, 0, 200).await["sentAt"].as_i64().unwrap();

  assert_eq!(talk.answered_to(no_wait(), 0, None).await["withdrawn"], json!([]));

  let kept = rows::message(talk.scratch.db(), ROOM, line, "record").await.unwrap().unwrap();

  assert_eq!(kept.sent_at, sent_at);
  assert!(!rows::is_deleted(talk.scratch.db(), ROOM, line).await.unwrap());

  talk.session.let_go();
  talk.rests().await;
}

#[tokio::test]
async fn words_said_over_a_line_with_a_sound_in_it_name_that_line_and_leave_it() {
  let talk = talking_and_telling().await;
  let line = talk.marked_line().await;
  let cut = json!({ "messageId": line, "seconds": 1.5 });
  let answer = talk.answered_to(no_wait(), 0, Some(cut)).await;
  let part = answer["messageId"].as_i64().expect("a kept part");

  assert_eq!(answer["withdrawn"], json!([]));

  let Some(live::Line::Part(kept)) = live::line_of(talk.scratch.db(), ROOM, part).await.unwrap() else {
    panic!("no part was kept");
  };
  let expected = live::Cut {
    message_id: line,
    seconds: 1.5,
  };

  assert_eq!(kept.cut, Some(expected));

  talk.session.let_go();
  talk.rests().await;
}

#[tokio::test]
async fn an_answer_newer_words_reach_before_it_sounds_is_taken_back_and_the_talk_told() {
  let talk = talking_on_record().await;
  let body = json!({ "account": OWNERS_ACCOUNT, "name": "Someone", "since": 0, "tellsSounded": true });
  let (status, answer) = post(&talk.front, &format!("/rooms/{ROOM}/live-talks"), body).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  until("the opening send", || talk.session.working()).await;
  talk.sends(LIVE, "speak", "the bench is free").await;

  let line = talk.aloud("the bench is free").await.expect("the spoken line");

  // A bare sound takes nothing back.
  talk.heard("Dog").await;
  assert!(!rows::is_deleted(talk.scratch.db(), ROOM, line).await.unwrap());

  let heard = json!({ "type": "part", "id": 1, "text": "no wait", "from": 0, "to": 33_600, "more": false, "timings": {}, "speaker": null });

  assert_eq!(talk.answered_to(heard, 0, None).await["withdrawn"], json!([{ "messageId": line }]));
  assert!(rows::is_deleted(talk.scratch.db(), ROOM, line).await.unwrap());
  talk.reaches("was not heard").await;
  assert_eq!(talk.handed("was not heard"), [LIVE]);

  let path = format!("/rooms/{ROOM}/live-lines/{line}/sounded");
  let (status, answer) = put(&talk.front, &path, json!({ "talk": format!("{ROOM}-0") })).await;

  assert_eq!((status, answer["code"].as_str()), (StatusCode::NOT_FOUND, Some("no-line")), "{answer}");

  talk.session.let_go();
  talk.rests().await;
}

#[tokio::test]
async fn a_send_waits_for_words_still_being_heard() {
  let talk = talking_aloud().await;

  talk.open().await;
  until("the opening send", || talk.session.working()).await;

  let path = format!("/rooms/{ROOM}/live-hearing");
  let name = format!("{ROOM}-0");
  let (status, answer) = put(&talk.front, &path, json!({ "talk": name, "on": true })).await;

  assert_eq!(status, StatusCode::OK, "{answer}");

  let sending = talk.sends(LIVE, "speak", "right away");

  tokio::pin!(sending);
  assert!(
    tokio::time::timeout(Duration::from_millis(300), &mut sending).await.is_err(),
    "it waits"
  );
  assert_eq!(talk.aloud("right away").await, None);

  put(&talk.front, &path, json!({ "talk": name, "on": false })).await;
  sending.await;
  assert!(talk.aloud("right away").await.is_some());

  talk.session.let_go();
  talk.rests().await;
}

#[tokio::test]
async fn a_speak_right_after_the_line_it_answers_went_in_is_not_held_by_it() {
  let talk = talking_aloud().await;

  talk.open().await;
  until("the opening send", || talk.session.working()).await;
  talk.part(1, "what time is it").await;
  // The one line this talk takes into a working round.
  until("the line in the round", || !talk.front.standing.heard.events("round-moved").is_empty()).await;
  // The program has read it: nothing stands queued.
  *talk.front.standing.agency.unread_words.lock().unwrap() = Some(vec![]);
  talk.sends(LIVE, "speak", "nearly nine").await;

  assert!(talk.aloud("nearly nine").await.is_some());

  talk.session.let_go();
  talk.rests().await;
}

#[tokio::test]
async fn words_that_come_while_a_kept_line_s_voice_is_taken_in_take_it_back() {
  let talk = talking_on_record().await;
  let body = json!({ "account": OWNERS_ACCOUNT, "name": "Someone", "since": 0, "tellsSounded": true });

  post(&talk.front, &format!("/rooms/{ROOM}/live-talks"), body).await;
  until("the opening send", || talk.session.working()).await;

  let voice = talk.front.standing.voice.clone();
  let taking = voice.taking.write().await;

  tokio::join!(talk.sends(LIVE, "speak", "the bench is free"), async {
    until("the speech handed over", || voice.handed.load(Ordering::SeqCst) == 1).await;
    talk.part(1, "no, the other one").await;
    drop(taking);
  });
  talk.reaches("was not heard").await;

  assert_eq!(talk.aloud("the bench is free").await, None);

  talk.session.let_go();
  talk.rests().await;
}

#[tokio::test]
async fn words_that_come_while_an_answer_s_voice_is_made_keep_it_from_being_sent() {
  let talk = talking_aloud().await;

  talk.open().await;
  until("the opening send", || talk.session.working()).await;

  let voice = talk.front.standing.voice.clone();
  let taking = voice.taking.write().await;
  let (answer, ()) = tokio::join!(talk.asks_to_speak("the bench is free"), async {
    until("the speech handed over", || voice.handed.load(Ordering::SeqCst) == 1).await;
    talk.part(1, "no, the other one").await;
    drop(taking);
  });

  assert!(answer["refusal"].as_str().unwrap_or_default().contains("no, the other one"), "{answer}");
  assert_eq!(talk.aloud("the bench is free").await, None);

  talk.session.let_go();
  talk.rests().await;
}

#[tokio::test]
async fn a_send_waiting_on_words_being_heard_is_refused_with_them() {
  let talk = talking_aloud().await;

  talk.open().await;
  until("the opening send", || talk.session.working()).await;

  let path = format!("/rooms/{ROOM}/live-hearing");

  put(&talk.front, &path, json!({ "talk": format!("{ROOM}-0"), "on": true })).await;

  let sending = talk.asks_to_speak("right away");

  tokio::pin!(sending);
  assert!(
    tokio::time::timeout(Duration::from_millis(300), &mut sending).await.is_err(),
    "it waits"
  );
  talk.part(1, "hold on").await;

  let answer = sending.await;

  assert!(answer["refusal"].as_str().unwrap_or_default().contains("hold on"), "{answer}");
  assert_eq!(talk.aloud("right away").await, None);

  talk.session.let_go();
  talk.rests().await;
}
