//! A room's brief told to the session that rounds the room: the `[room-brief]` line, once to a session.

use bmo_receiver::chat::{cache, fold, generation, room_brief};
use bmo_receiver::roads::brief;
use receiver_codes::SessionReason;
use serde_json::json;

use crate::integration::common::helpers::{timings, until};
use crate::integration::common::session::StandInSession;
use crate::integration::common::units::{AGENT, OWNER};
use crate::integration::room_round::{ANSWER, FIRST, Round, SESSION};

const BRIEF: &str = "Project one.\nGoals: the first goal";

async fn briefed(round: &Round, text: Option<&str>) {
  brief::set(round.standing.receiver.db(), OWNER, text, 1).await.unwrap();
}

// The line a round of the room on the session would open with, recorded as its send being taken.
async fn take(round: &Round, session: &str) -> Option<String> {
  let receiver = &round.standing.receiver;
  let (line, owed) = room_brief::line(receiver, AGENT, true, OWNER, session).await.unwrap()?;

  room_brief::told(receiver, owed, Some(session)).await;
  Some(line)
}

// A round of the room run to its end, its send ending as `session` says.
async fn rounded(session: StandInSession) -> Round {
  let round = Round::stood(timings(), session, None).await;

  briefed(&round, Some(BRIEF)).await;
  round.hear(1, FIRST).await;
  until("the round's send", || round.session.working()).await;
  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;
  round
}

#[tokio::test]
async fn a_session_is_told_a_room_s_brief_once_and_again_when_it_changes_or_the_session_is_replaced() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  round.session.now_at(Some(1));
  assert!(take(&round, SESSION).await.is_none(), "a room with no brief says nothing");
  briefed(&round, Some(BRIEF)).await;

  let line = take(&round, SESSION).await.unwrap();

  assert!(
    line.starts_with("[room-brief]")
      && line.contains(&OWNER.to_string())
      && line.contains("\n  Goals: the first goal"),
    "{line}"
  );
  assert!(take(&round, SESSION).await.is_none(), "told once");
  assert!(take(&round, "another-session").await.is_some());

  briefed(&round, Some("Project one, renamed.")).await;
  assert!(take(&round, SESSION).await.unwrap().contains("renamed"));

  round.session.now_at(Some(2));
  assert!(take(&round, SESSION).await.is_some(), "a replaced session is told again");
}

// The round is composed before the ask releases a generation or replaces the session.
#[tokio::test]
async fn a_session_about_to_be_opened_anew_is_told_the_brief_on_that_round() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;
  let db = round.standing.receiver.db();

  briefed(&round, Some(BRIEF)).await;
  assert!(take(&round, SESSION).await.is_some());
  generation::expect(db, AGENT, SESSION).await.unwrap();
  assert!(take(&round, SESSION).await.is_some(), "a generation the agency opened");
  generation::settle(db, AGENT, SESSION).await.unwrap();
  assert!(take(&round, SESSION).await.is_none());
  cache::force_reset(db, AGENT, SessionReason::Full).await.unwrap();
  assert!(take(&round, SESSION).await.is_some(), "a replacement the round's ask makes");
}

#[tokio::test]
async fn a_folded_or_ended_session_is_told_the_brief_again() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;
  let receiver = &round.standing.receiver;

  briefed(&round, Some(BRIEF)).await;
  assert!(take(&round, SESSION).await.is_some());
  fold::forget_held(receiver, AGENT, OWNER, SESSION).await;
  assert!(take(&round, SESSION).await.is_some());
  generation::forget(receiver, AGENT, SESSION).await;
  assert!(take(&round, SESSION).await.is_some());
}

#[tokio::test]
async fn a_round_s_prompt_carries_the_brief_and_one_compacted_inside_the_send_is_told_again() {
  for compacted in [false, true] {
    let session = StandInSession::new(SESSION, ANSWER).ending_with(json!({
      "outcome": "answered",
      "answer": ANSWER,
      "compacted": compacted,
    }));
    let round = rounded(session).await;

    assert!(round.session.prompts()[0].starts_with("[room-brief]"), "{:?}", round.session.prompts());
    assert_eq!(take(&round, SESSION).await.is_some(), compacted);
  }
}
