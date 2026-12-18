//! The health of the rooms' sessions as the conversations read it (docs/voiced-notices.md, 「A broken run」;
//! docs/bmo-window.md, 「What stands in the window」): whether a room has fallen silent, and the failure order a
//! broken run of the agent's own raises as a quiet instruction row — looked over on the health policy's minute,
//! with the service's own line as the last resort where no session answers the order. A round that stopped,
//! failed or ended with nothing said sends no line to its room.

use receiver_codes::FixedLine;
use receiver_policy::chat_health::CHAT_HEALTH;
use receiver_policy::fill_marks;

use receiver_policy::chat_round::CHAT_ROUND;

use super::conversation::{BoxFuture, CutBy, Failure};
use super::instructions::{Queued, queue as queue_row};
use crate::receiver::wake::agents;
use crate::receiver::wake::rest::{resting, road_answers};
use crate::receiver::{Receiver, rows};
use crate::store::Fault;
use crate::{all, now_ms, run};

// The kind a failure order of the agent's own is kept under, which the orders' clock reads back.
const ORDER_KIND: &str = "failure-order";

/// The kind and the sort a continuation of a cut round is kept under: one waits in a room at a time.
pub const CUT_KIND: &str = "round-cut";

/// Whether a room has fallen silent for the agent answering it: the rest closes that agent's road and nothing
/// else would answer it. The road asked of is the answering agent's own, so a room a supervisor on another road
/// answers is not closed by the rest of the default answerer's. The owner's private chat falls silent the same
/// way, its words waiting for the rest to lift rather than going into a round that could only fail.
pub async fn silenced(receiver: &Receiver, agent: &str, _chat_id: i64) -> bool {
  road_rests(receiver, agent).await
}

/// Whether the rest closes the agent's own road: the rest stands and the agency does not answer that the agent's
/// one road takes a send through it, so any round on that road could only fail until the rest lifts.
pub async fn road_rests(receiver: &Receiver, agent: &str) -> bool {
  resting(receiver).await.unwrap_or(false) && !road_answers(receiver, agent).await.unwrap_or(false)
}

/// The order a broken run of `agent`'s raises for `answerer`, the default answerer, as a quiet instruction row the
/// round opens on: in the room it broke in where the answerer answers that room, by the wake's rule of who answers
/// a room; else in the private room of the person the agent concerns, the account that owns it or the owner, naming
/// the agent and the room, under a kind of that room's own so one
/// room's order never replaces another's (docs/voiced-notices.md, 「What each path says」). It carries the room's
/// title and the cause, never the room's words.
pub async fn raise_order(
  receiver: &Receiver,
  answerer: &str,
  agent: &str,
  chat_id: i64,
  reason: Option<&str>,
) -> Result<(), Fault> {
  let where_ = rows::chat_title(receiver.db(), chat_id)
    .await
    .ok()
    .flatten()
    .unwrap_or(chat_id.to_string());
  let answered = match agents::answers(receiver, answerer, chat_id, crate::listings::Asked::Notice).await {
    Ok(answered) => answered,
    Err(why) => {
      eprintln!(
        "chat {chat_id}: whether {answerer} answers it could not be read, so the order goes to the owner: {why}"
      );
      false
    }
  };
  let what = if agent == answerer { &CHAT_HEALTH.order.what } else { &CHAT_HEALTH.order.another };
  let text = fill_marks(what, &[("where", &where_), ("agent", agent)]);
  // A room no chat service speaks in with its own voice is no place for the order: a round there could only fail
  // again the way the one before did, so the order goes to the private room as another room's does.
  let speechless = crate::roads::added::speechless(receiver.roads(), chat_id).await?;
  let (room, kind) = if answered && !speechless {
    (chat_id, ORDER_KIND.to_owned())
  } else {
    let concerned = crate::accounts::concerned_with(receiver, agent).await;
    let Some(room) = crate::accounts::concerned_room(receiver, concerned, "a broken run's order").await
    else {
      return Ok(());
    };

    if room == chat_id && speechless {
      eprintln!(
        "chat {chat_id}: {agent}'s broken run raises no order, since the room is no chat service's to speak in with \
         its own voice and it is the private room the order would go to"
      );

      return Ok(());
    }

    (room, format!("{ORDER_KIND}:{chat_id}"))
  };
  let row = Queued {
    kind: Some(&kind),
    events: vec![],
    rides_until_ms: None,
    rides_session: false,
    rides_for_good: false,
    agent_only: true,
    cause: super::instructions::Cause::Housekeeping,
    sort: None,
    summary: reason,
    via: None,
    run_id: None,
    publisher: None,
  };

  queue_row(receiver.db(), answerer, room, &text, &row).await.map(drop)
}

/// The continuation of `agent`'s round in `chat_id` whose send `by` cut at `at_ms` (docs/bmo-window.md, 「Quiet
/// instruction」): a room reply in the room the round ran in, naming when and by what the send was cut and asking the
/// agent to carry the work on, which the pass hands once the agency answers again or the rest lifts. A later cut in
/// the room replaces one not yet handed.
pub async fn continue_cut(
  receiver: &Receiver,
  agent: &str,
  chat_id: i64,
  by: CutBy,
  why: &str,
  at_ms: i64,
) -> Result<i64, Fault> {
  let cut = &CHAT_ROUND.cut;
  let at = super::shape::clock(at_ms);
  let cause = match by {
    CutBy::Agency => why.split_whitespace().collect::<Vec<_>>().join(" "),
    CutBy::Rest => cut.rest.clone(),
  };
  let text = fill_marks(&cut.line, &[("at", &at), ("cause", &cause)]);
  let row = Queued {
    kind: Some(CUT_KIND),
    events: vec![],
    rides_until_ms: None,
    rides_session: false,
    rides_for_good: false,
    agent_only: false,
    cause: super::instructions::Cause::Reply,
    sort: Some(CUT_KIND),
    summary: Some(&text),
    via: None,
    run_id: None,
    publisher: Some(&cut.tag),
  };

  queue_row(receiver.db(), agent, chat_id, &text, &row).await
}

/// The health of the rooms, as the conversations hold it.
#[derive(Clone)]
pub struct RoomHealth(Receiver);

impl RoomHealth {
  pub fn new(receiver: Receiver) -> Self {
    RoomHealth(receiver)
  }
}

impl crate::chat::conversation::Health for RoomHealth {
  fn silenced<'a>(&'a self, receiver: &'a Receiver, agent: &'a str, chat_id: i64) -> BoxFuture<'a, bool> {
    Box::pin(async move { silenced(receiver, agent, chat_id).await })
  }

  fn road_rests<'a>(&'a self, receiver: &'a Receiver, agent: &'a str) -> BoxFuture<'a, bool> {
    Box::pin(road_rests(receiver, agent))
  }

  /// A stop is not a failure and says nothing; a broken run raises the order the agent investigates, and the
  /// agent tells the owner in its own words.
  fn failed<'a>(
    &'a self,
    receiver: &'a Receiver,
    agent: &'a str,
    chat_id: i64,
    failure: &'a Failure,
  ) -> BoxFuture<'a, ()> {
    Box::pin(async move {
      if matches!(failure, Failure::Stopped) {
        return;
      }

      // A cut send is no broken run: its round is continued, never ordered.
      if let Failure::Cut { by, .. } = failure {
        if let Err(why) = continue_cut(receiver, agent, chat_id, *by, &failure.said(), now_ms()).await {
          eprintln!("chat {chat_id}: the continuation of {agent}'s cut round: {}", why.detail);
        }

        return;
      }

      let reason = match failure {
        Failure::Transport(why) | Failure::Failed(why) | Failure::Engine { reason: why, .. } => {
          Some(why.as_str())
        }
        _ => None,
      };

      // The journal keeps why the run broke, in the words the round log's row and the rows the round gave back
      // are said with; the order the agent investigates carries the cause in its own words.
      eprintln!("chat {chat_id}: {agent}'s round failed: {}", failure.said());

      if let Err(why) = raise_order(receiver, &self.0.default_answerer(), agent, chat_id, reason).await {
        eprintln!("chat {chat_id}: the failure order: {}", why.detail);
      }
    })
  }

  /// The rows just written are the room's next round's: the pass is handed to it now.
  fn orders(&self, receiver: &Receiver) {
    if let Some(pass) = receiver.pass() {
      pass.kick();
    }
  }
}

/// The failure orders, as the conversations' own clock looks them over.
#[derive(Clone)]
pub struct FailureOrders(Receiver);

impl FailureOrders {
  pub fn new(receiver: Receiver) -> Self {
    FailureOrders(receiver)
  }
}

impl crate::chat::conversation::Orders for FailureOrders {
  fn check_failure_orders(&self, _receiver: &Receiver, agent: &str) {
    let receiver = self.0.clone();
    let agent = agent.to_owned();

    tokio::spawn(async move {
      let due = all(
        receiver.db(),
        r#"SELECT "chat_id", "text", "created_at" FROM "instructions" WHERE "agent" = $1 AND "kind" = $2 AND "delivered_at" IS NULL AND "handed_at" IS NULL"#,
        vec![agent.clone().into(), ORDER_KIND.into()],
      )
        .await
        .ok().unwrap_or_default();
      let oldest = now_ms() - CHAT_HEALTH.order.check_seconds as i64 * 1_000;
      let concerned = crate::accounts::concerned_with(&receiver, &agent).await;
      let mut told = None;

      for row in due {
        let chat_id = row.try_get::<i64>("", "chat_id").ok().unwrap_or(0);
        let created = row.try_get::<i64>("", "created_at").ok().unwrap_or(0);

        if created > oldest {
          continue;
        }

        if told.is_none() {
          told = Some(
            crate::accounts::concerned_room(&receiver, concerned, "a broken run nobody took up").await,
          );
        }

        let Some(Some(owner)) = told else {
          continue;
        };

        if owner == chat_id {
          continue;
        }

        let line = FixedLine::RunBroken {
          agent: agent.clone(),
          cause: row.try_get::<Option<String>>("", "text").ok().flatten(),
          record: None,
        };
        let _ = receiver.speech().say_line(owner, &line).await;

        let _ = run(
          receiver.db(),
          r#"UPDATE "instructions" SET "delivered_at" = $4, "let_go" = $5
             WHERE "agent" = $1 AND "chat_id" = $2 AND "kind" = $3 AND "delivered_at" IS NULL AND "handed_at" IS NULL"#,
          vec![
            agent.clone().into(),
            chat_id.into(),
            ORDER_KIND.into(),
            crate::now_ms().into(),
            super::instructions::why::WITHDRAWN.into(),
          ],
        ).await;
      }
    });
  }
}
