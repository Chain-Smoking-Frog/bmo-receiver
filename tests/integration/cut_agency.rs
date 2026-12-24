//! A round's send across an agency that stops and starts again in the middle of it (docs/bmo-window.md, 「Quiet
//! instruction」): the send goes to an agency served on a real port, which the test stops, cutting the send and the
//! event stream, and starts again. A send the agency still holds is re-attached to and its end read off the events
//! it kept, never sent twice; a send cut before the agency named it goes again under its key and attaches to one
//! send; a send the agency lost fails the round uncounted and gives its row back, never settled; and a send that
//! ends while its stream stands listening unheard is found at the next look, the round failing and running again
//! rather than holding the agent behind an end nobody will tell. A work send the agency's restart or the rest cut
//! is continued in its room rather than ordered as a broken run, its end told as cut.

use std::sync::Arc;
use std::time::Duration;

use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::handoff::Asking;
use bmo_receiver::chat::instructions::{Queued, queue};
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::data_root::DataRoot;
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_ports::agency::{Rest, RestKind};
use sea_orm::{ConnectionTrait, TransactionTrait};

use crate::integration::common::Scratch;
use crate::integration::common::helpers::{timings, until};
use crate::integration::common::served_agency::ServedAgency;
use crate::integration::common::session::{StandInSession, agent_says};
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, StandInChat, Standing, deployment, registration, unrun, woken,
};

/// What the agency's send ends with.
const ANSWER: &str = "Here is what was asked.";

/// The session the agent's rounds go on.
const SESSION: &str = "agent-a@room";

/// The instruction the round carries.
const CHECK: &str = "a job's review check";

/// What a row stands as: settled, the session and send that carried it, how often its text reached a send that did
/// not end answered, how often a failure the agency answered was counted on it, and why it was let go.
#[derive(Debug, PartialEq)]
struct Row {
  settled: bool,
  session: Option<String>,
  attempts: Option<i64>,
  restarts: i64,
  failures: i64,
  let_go: Option<String>,
}

/// The agent's rounds in the owner's chat, their sends carried by the agency on a real port.
struct Cut {
  scratch: Scratch,
  _data: tempfile::TempDir,
  standing: Standing,
  chat: Arc<StandInChat>,
  served: ServedAgency,
  runner: Runner,
}

impl Cut {
  async fn stood() -> Self {
    Self::stood_answering_within(Duration::from_millis(CHAT_ROUND.attach.answer_ms)).await
  }

  // Stood with `bound` as how long one call to the agency is waited on.
  async fn stood_answering_within(bound: Duration) -> Self {
    let policy = &CHAT_ROUND.conversation;
    let watch = (
      Duration::from_secs(policy.stalled_look_seconds),
      Duration::from_secs(policy.stalled_seconds as u64),
    );

    Self::stood_with(bound, watch).await
  }

  // Stood with the stall watch's look and span besides.
  async fn stood_with(bound: Duration, (look, span): (Duration, Duration)) -> Self {
    let scratch = Scratch::new().await;

    crate::integration::common::session::no_stages(scratch.db()).await;

    let data = tempfile::tempdir().unwrap();
    let chat = Arc::new(StandInChat::new("road-a").owners(OWNER));

    let mut standing =
      woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));

    standing.receiver = standing
      .receiver
      .clone()
      .re_attaching_every(Duration::from_millis(2))
      .answering_within(bound)
      .watching_stalls(look, span);

    let served = ServedAgency::start().await;
    let receiver = standing.receiver.clone();
    let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);

    standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
    standing.agency.carrying_on(Arc::new(StandInSession::new(SESSION, ANSWER)));
    standing.agency.carried_through(Arc::new(served.port()));
    receiver.hold_runner(Arc::new(runner.clone()));

    Cut {
      scratch,
      _data: data,
      standing,
      chat,
      served,
      runner,
    }
  }

  // A quiet instruction for the agent in the owner's chat, handed to its conversation.
  async fn instruct(&self) -> i64 {
    self.instructing(CHECK).await
  }

  async fn instructing(&self, text: &str) -> i64 {
    let id = queue(self.standing.receiver.db(), AGENT, OWNER, text, &Queued::default())
      .await
      .unwrap();

    self.runner.of(AGENT).instruct(OWNER, text.to_owned(), Some(id), None, vec![]).await;
    id
  }

  // The working send says the answer into the owner's chat, as the agent's own round does with its `say` tool: a
  // send's answer that is not said goes nowhere.
  async fn says(&self) {
    agent_says(&self.standing.receiver, AGENT, OWNER, "road-a", ANSWER).await;
  }

  // Every send handed to the room's chat service, as the words it carried.
  fn sent(&self) -> Vec<String> {
    self.chat.sent().iter().map(|send| serde_json::to_string(send).unwrap()).collect()
  }

  async fn row(&self, id: i64) -> Row {
    let read = bmo_receiver::one(
      self.scratch.db(),
      r#"SELECT "delivered_at", "session", "attempts", "restarts", "failures", "let_go" FROM "instructions"
         WHERE "id" = $1"#,
      vec![id.into()],
    )
    .await
    .unwrap()
    .unwrap();

    Row {
      settled: read.try_get::<Option<i64>>("", "delivered_at").unwrap().is_some(),
      session: read.try_get("", "session").unwrap(),
      attempts: read.try_get("", "attempts").unwrap(),
      restarts: read.try_get("", "restarts").unwrap(),
      failures: read.try_get("", "failures").unwrap(),
      let_go: read.try_get("", "let_go").unwrap(),
    }
  }

  // Waits, bounded, until the receiver heard the agency name send 1 and wrote it down as carrying the row, so a stop
  // after it cuts a send the receiver knows rather than a send it never heard named.
  async fn carried(&self, id: i64) {
    self
      .row_until(
        id,
        &Row {
          settled: false,
          session: Some(SESSION.to_owned()),
          attempts: Some(1),
          restarts: 0,
          failures: 0,
          let_go: None,
        },
      )
      .await;
  }

  // The continuations of cut rounds standing, each its id and its agent, room and words.
  async fn continuations(&self) -> Vec<(i64, String)> {
    self
      .scratch
      .texts(
        r#"SELECT "id"::text || '|' || "agent" || ' | ' || "chat_id"::text || ' | ' || "text"
           FROM "instructions" WHERE "kind" = 'round-cut' ORDER BY "id""#,
      )
      .await
      .into_iter()
      .map(|row| {
        let (id, rest) = row.split_once('|').unwrap();

        (id.parse().unwrap(), rest.to_owned())
      })
      .collect()
  }

  // How many failure orders stand.
  async fn orders(&self) -> usize {
    self
      .scratch
      .texts(r#"SELECT "text" FROM "instructions" WHERE "kind" LIKE 'failure-order%'"#)
      .await
      .len()
  }

  // The one continuation standing, checked as a room reply of the agent's in the owner's chat naming `cause`, and
  // handed to the room's conversation as the pass hands it once the agency answers or the rest lifts; the send it
  // opens ends answered, and its answer reaches the room.
  async fn continued(&self, cause: &str, sends_before: usize) {
    self.continued_as(&format!(": {cause}"), sends_before).await;
  }

  async fn continued_as(&self, ending: &str, sends_before: usize) {
    let continuations = self.continuations().await;

    assert_eq!(continuations.len(), 1, "one continuation stands: {continuations:?}");

    let (id, row) = &continuations[0];
    let opening = format!("{AGENT} | {OWNER} | round cut at ");

    assert!(
      row.starts_with(&opening),
      "the agent's continuation in the room the round ran in: {row}"
    );
    assert!(row.ends_with(ending), "it names what cut the send: {row}");
    assert!(!row.contains("restart"), "it asserts no restart: {row}");
    assert_eq!(self.orders().await, 0, "a cut send raises no failure order");

    let cut = self.standing.heard.events("run-cut");

    assert_eq!(cut.len(), 1, "the round's end is told as cut: {cut:?}");
    assert!(self.standing.heard.events("run-failed").is_empty(), "and never as broken");

    let text = row[opening.len() - "round cut at ".len()..].to_owned();

    self.runner.of(AGENT).instruct(OWNER, text, Some(*id), None, vec![]).await;

    until("the continuation's send", || self.served.sends().len() == sends_before + 1).await;

    let sends = self.served.sends();
    let prompt = sends.last().unwrap()["prompt"].as_str().unwrap().to_owned();

    assert!(
      prompt.contains("[session][time:") && prompt.contains("]: round cut at "),
      "the send opens on the continuation: {prompt}"
    );

    let run = *self.served.runs().last().unwrap();

    // The send is ended only once the receiver heard it named and wrote it down as carrying the continuation, so
    // its end is read as the continuation's own.
    self
      .row_until(
        *id,
        &Row {
          settled: false,
          session: Some(SESSION.to_owned()),
          attempts: Some(1),
          restarts: 0,
          failures: 0,
          let_go: None,
        },
      )
      .await;
    self.says().await;
    self.served.end(run, ANSWER);
    until("the continued work's answer in the room", || {
      self.sent().iter().any(|sent| sent.contains(ANSWER))
    })
    .await;
    until("the continuation's round end", || self.runner.idle()).await;
  }

  // The one continuation standing names `ending` as what cut the send and asserts no restart.
  async fn names_ending(&self, ending: &str) {
    let continuations = self.continuations().await;

    assert_eq!(continuations.len(), 1, "one continuation stands: {continuations:?}");

    let row = &continuations[0].1;

    assert!(row.ends_with(ending), "it names what cut the send: {row}");
    assert!(!row.contains("restart"), "it asserts no restart: {row}");
  }

  // Waits, bounded, until the row stands as `row`.
  async fn row_until(&self, id: i64, row: &Row) {
    let waited = tokio::time::timeout(Duration::from_secs(20), async {
      while self.row(id).await != *row {
        tokio::time::sleep(Duration::from_millis(5)).await;
      }
    })
    .await;

    assert!(waited.is_ok(), "the row never stood as {row:?}: {:?}", self.row(id).await);
  }
}

#[tokio::test]
async fn a_send_the_agency_held_across_its_restart_is_re_attached_to_and_its_row_settled() {
  let cut = Cut::stood().await;
  let id = cut.instruct().await;

  cut.carried(id).await;

  // The send says its answer, the agency stops mid-send, the send it picked up ends while it is down, and it starts
  // again.
  cut.says().await;
  cut.served.stop().await;
  cut.served.end(1, ANSWER);
  cut.served.restart().await;

  until("the answer in the room", || !cut.sent().is_empty()).await;
  until("the round's end", || cut.runner.idle()).await;
  cut
    .row_until(
      id,
      &Row {
        settled: true,
        session: Some(SESSION.to_owned()),
        attempts: Some(1),
        restarts: 0,
        failures: 0,
        let_go: None,
      },
    )
    .await;

  let sends = cut.served.sends();
  let sent = cut.sent();

  assert_eq!(sends.len(), 1, "the cut send is re-attached to, never sent again: {sends:#?}");
  assert!(sends[0]["prompt"].as_str().unwrap().contains(CHECK), "the send carried the instruction");
  assert_eq!(sent.len(), 1, "the room is answered once: {sent:?}");
  assert!(sent[0].contains(ANSWER), "the answer is the one the send said: {sent:?}");
}

#[tokio::test]
async fn a_round_held_in_an_unanswered_read_across_the_restart_still_settles() {
  let cut = Cut::stood_answering_within(Duration::from_millis(100)).await;

  cut.served.leaving_the_log_unanswered();

  let id = cut.instruct().await;

  cut.carried(id).await;
  until("the run's log asked for", || cut.served.log_reads() > 0).await;
  cut.says().await;
  cut.served.stop().await;
  cut.served.end(1, ANSWER);
  cut.served.restart().await;

  until("the round's end", || cut.runner.idle()).await;
  cut
    .row_until(
      id,
      &Row {
        settled: true,
        session: Some(SESSION.to_owned()),
        attempts: Some(1),
        restarts: 0,
        failures: 0,
        let_go: None,
      },
    )
    .await;
  assert_eq!(cut.served.sends().len(), 1, "the send goes once");
}

#[tokio::test]
async fn a_round_that_outlives_its_ended_run_is_cut_and_says_why() {
  let cut = Cut::stood_with(
    Duration::from_millis(CHAT_ROUND.attach.answer_ms),
    (Duration::from_millis(5), Duration::from_millis(100)),
  )
  .await;
  let id = cut.instruct().await;

  cut.carried(id).await;

  // The round hears its send's end and then stands for good on a write of its own.
  let held_back = cut.scratch.db().begin().await.unwrap();

  held_back
    .execute_unprepared(r#"LOCK TABLE "bmo_session_rooms" IN EXCLUSIVE MODE"#)
    .await
    .unwrap();
  cut.served.end(1, ANSWER);
  cut
    .row_until(
      id,
      &Row {
        settled: false,
        session: None,
        attempts: None,
        restarts: 1,
        failures: 0,
        let_go: None,
      },
    )
    .await;
  until("the round's end", || cut.runner.idle()).await;

  let why = cut
    .scratch
    .texts(r#"SELECT "detail" FROM "instruction_rounds" WHERE "detail" IS NOT NULL"#)
    .await;

  assert!(why.iter().any(|why| why.contains("run-1 has read as over")), "{why:?}");
  assert_eq!(cut.standing.heard.events("run-cut").len(), 1);
  assert_eq!(cut.served.sends().len(), 1, "the send goes once");
  held_back.rollback().await.unwrap();
}

#[tokio::test]
async fn a_round_whose_session_carries_another_run_is_cut_once_no_handoff_is_asked() {
  let cut = Cut::stood_with(
    Duration::from_millis(CHAT_ROUND.attach.answer_ms),
    (Duration::from_millis(5), Duration::from_millis(100)),
  )
  .await;
  let asked = Asking::begin(&cut.standing.receiver, AGENT).await.expect("no handoff send waits");
  let id = cut.instruct().await;

  cut.carried(id).await;
  cut.served.reading_another_run();

  // Many spans pass while the session is lent.
  tokio::time::sleep(Duration::from_millis(300)).await;

  assert!(cut.standing.heard.events("run-cut").is_empty(), "a lent session's round is not cut");
  drop(asked);
  until("the round cut", || cut.standing.heard.events("run-cut").len() == 1).await;
}

#[tokio::test]
async fn a_send_cut_before_its_send_was_named_goes_again_under_its_key_to_one_send() {
  let cut = Cut::stood().await;

  cut.served.naming(false);

  let id = cut.instruct().await;

  until("the send taken", || cut.served.sends().len() == 1).await;

  // The agency stops before it named the send, and starts again naming it.
  cut.served.stop().await;
  cut.served.naming(true);
  cut.served.restart().await;

  until("the send named", || cut.served.runs() == [1]).await;
  cut.says().await;
  cut.served.end(1, ANSWER);
  until("the answer in the room", || !cut.sent().is_empty()).await;
  until("the round's end", || cut.runner.idle()).await;
  cut
    .row_until(
      id,
      &Row {
        settled: true,
        session: Some(SESSION.to_owned()),
        attempts: Some(1),
        restarts: 0,
        failures: 0,
        let_go: None,
      },
    )
    .await;

  let sends = cut.served.sends();
  let key = sends[0]["key"].as_str().expect("the send carries its key");

  assert_eq!(sends.len(), 2, "the cut send went once more: {sends:#?}");
  assert_eq!(sends[1]["key"].as_str(), Some(key), "under the same key");
  assert_eq!(sends[1]["prompt"], sends[0]["prompt"], "with the same words");
  assert_eq!(cut.sent().len(), 1, "the room is answered once");
}

#[tokio::test]
async fn a_send_the_restarted_agency_lost_fails_the_round_uncounted_and_gives_its_row_back() {
  let cut = Cut::stood().await;
  let id = cut.instruct().await;

  cut.carried(id).await;

  // The agency stops mid-send and comes back holding no record of it.
  cut.served.stop().await;
  cut.served.forget();
  cut.served.restart().await;

  cut
    .row_until(
      id,
      &Row {
        settled: false,
        session: None,
        attempts: None,
        restarts: 1,
        failures: 0,
        let_go: None,
      },
    )
    .await;
  until("the round's end", || cut.runner.idle()).await;

  assert_eq!(cut.served.sends().len(), 1, "nothing is sent again to a send the agency lost");
  assert!(
    cut.sent().iter().all(|sent| !sent.contains(ANSWER)),
    "no answer went out for a send whose end was never read: {:?}",
    cut.sent()
  );

  cut.names_ending("The session holds no run to read.").await;
}

#[tokio::test]
async fn a_send_that_ends_unheard_while_the_stream_listens_is_found_by_the_comparison() {
  let cut = Cut::stood().await;
  let id = cut.instruct().await;

  cut.carried(id).await;

  // The send ends with its stream still open and its end kept by nobody: the comparison reads the closed
  // send, the round re-attaches, fails uncounted, and gives its row back.
  cut.served.end_unheard(1, ANSWER);

  cut
    .row_until(
      id,
      &Row {
        settled: false,
        session: None,
        attempts: None,
        restarts: 1,
        failures: 0,
        let_go: None,
      },
    )
    .await;
  until("the round's end", || cut.runner.idle()).await;
  assert_eq!(cut.served.sends().len(), 1, "nothing is sent for the send that ended unheard");
  assert!(
    cut.sent().iter().all(|sent| !sent.contains(ANSWER)),
    "no answer went out for a send whose end was never read: {:?}",
    cut.sent()
  );

  cut.names_ending("ended with no end the agency still keeps").await;

  // The row goes round again, handed to its room's conversation as the pass would hand it, on a send of its
  // own this time, whose end is told as ever.
  cut.runner.of(AGENT).instruct(OWNER, CHECK.to_owned(), Some(id), None, vec![]).await;

  until("the send made again", || cut.served.runs() == [1, 2]).await;
  cut.says().await;
  cut.served.end(2, ANSWER);
  until("the answer in the room", || !cut.sent().is_empty()).await;
  until("the round's end", || cut.runner.idle()).await;
  cut
    .row_until(
      id,
      &Row {
        settled: true,
        session: Some(SESSION.to_owned()),
        attempts: Some(1),
        restarts: 1,
        failures: 0,
        let_go: None,
      },
    )
    .await;

  assert!(
    cut.sent()[0].contains(ANSWER),
    "the second send's answered end settled its row: {:?}",
    cut.sent()
  );
}

#[tokio::test]
async fn a_work_send_the_agencys_restart_cut_is_continued_in_its_room_and_never_ordered() {
  let cut = Cut::stood().await;
  let id = cut.instruct().await;

  cut.carried(id).await;

  // The agency restarts under the working send, as a deployment the agent itself started does, and the next server
  // ends the send failed, its program gone.
  cut.served.stop().await;
  cut.served.fail(1, "its program was gone when the agency started again");
  cut.served.restart().await;

  cut
    .row_until(
      id,
      &Row {
        settled: false,
        session: None,
        attempts: None,
        restarts: 1,
        failures: 0,
        let_go: None,
      },
    )
    .await;
  until("the round's end", || cut.runner.idle()).await;
  assert_eq!(cut.standing.heard.events("run-cut")[0]["cut"], "agency");

  cut.continued("its program was gone when the agency started again", 1).await;
}

#[tokio::test]
async fn a_work_send_the_rest_cut_is_continued_in_its_room_once_the_rest_lifts() {
  let cut = Cut::stood().await;
  let id = cut.instruct().await;

  cut.carried(id).await;

  // The rest closes the agent's road while the send works, and the send ends failed under it.
  cut.standing.agency.at_rest(Rest {
    resting: true,
    until: None,
    kind: Some(RestKind::Limit),
  });
  cut.served.fail(1, "the usage limit was reached");

  cut
    .row_until(
      id,
      &Row {
        settled: false,
        session: None,
        attempts: None,
        restarts: 1,
        failures: 0,
        let_go: None,
      },
    )
    .await;
  until("the round's end", || cut.runner.idle()).await;
  assert_eq!(cut.standing.heard.events("run-cut")[0]["cut"], "rest");

  // The rest lifts, and the continuation opens the next send.
  cut.standing.agency.at_rest(Rest {
    resting: false,
    until: None,
    kind: None,
  });
  cut.continued(&CHAT_ROUND.cut.rest, 1).await;
}

// A send whose request stands open is held by the agency whatever a look reads of its output: the output says the
// run ended (the agency tells it so in the moment before it publishes the end) or names another run (the session
// lent to a handoff), the looks pass many times, and then the send ends and is answered whole.
async fn an_open_send_is_not_cut_by_what_a_look_reads(read: impl Fn(&ServedAgency)) {
  let cut = Cut::stood().await;
  let id = cut.instruct().await;

  cut.carried(id).await;
  read(&cut.served);

  // The looks run every few milliseconds; the round must pass many of them untouched.
  tokio::time::sleep(Duration::from_millis(250)).await;

  assert!(cut.standing.heard.events("run-cut").is_empty(), "no look cut the open send");

  cut.served.reading_truly();
  cut.says().await;
  cut.served.end(1, ANSWER);
  until("the answer in the room", || !cut.sent().is_empty()).await;
  until("the round's end", || cut.runner.idle()).await;
  cut
    .row_until(
      id,
      &Row {
        settled: true,
        session: Some(SESSION.to_owned()),
        attempts: Some(1),
        restarts: 0,
        failures: 0,
        let_go: None,
      },
    )
    .await;

  assert_eq!(cut.served.sends().len(), 1, "the send went once");
  assert!(cut.standing.heard.events("run-cut").is_empty(), "no run-cut event");
  assert!(cut.continuations().await.is_empty(), "no continuation stands");
}

#[tokio::test]
async fn an_open_send_whose_output_reads_ended_is_not_cut_and_goes_once() {
  an_open_send_is_not_cut_by_what_a_look_reads(ServedAgency::reading_ended).await;
}

#[tokio::test]
async fn an_open_send_whose_output_names_another_run_is_not_cut_and_goes_once() {
  an_open_send_is_not_cut_by_what_a_look_reads(ServedAgency::reading_another_run).await;
}
