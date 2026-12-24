//! The instruction queue (`docs/api.md`, 「Instructions」): an instruction queued for an agent's session in a room,
//! its state read, one not yet taken withdrawn, and the notices a room was voiced. Bodies are camelCase, times are
//! epoch milliseconds and every refusal is the common error shape.
//!
//! An instruction whose `said` holds a fact or an order goes to the session as the words it was given, a fact as
//! its string or its compact JSON. One for a room whose
//! registration is gone goes to the administrator's private room instead, naming the room, never into the platform room.
//! A job's status notice follows the supervisor that ordered its item to a room it answers; any other row whose
//! agent no longer answers its room goes to the room's voice.

use axum::{
  body::Bytes,
  extract::{Path, RawQuery, State},
  http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use receiver_codes::{Code, FixedLine};
use receiver_policy::chat_round::CHAT_ROUND;

use super::rooms::no_private_room;
use super::supervisors::seatable;
use super::{Accepted, Answered, Refusal, Served, answered, query, read, refused, store};
use crate::accounts;
use crate::chat::instructions::{Cause, Queued, queue, queue_told};
use crate::receiver::wake::agents;
use crate::receiver::{NotReceived, Receiver, rows};
use crate::room_moves::led;
use crate::routes::writable::WritableRoom;
use crate::store::settings;
use crate::{one, run};

// The family a voiced notice is listed under.
const NOTICE_SORT: &str = "notice";

// A unit declared as a holder of rows naming a room, kept under this key beside the unit's name.
pub const HOLDER_KEY: &str = "room_holder:";

/// A read of the room that could not be made because a unit it reaches did not answer.
fn reached(why: NotReceived) -> Refusal {
  refused(StatusCode::BAD_GATEWAY, "upstream-failed", &why.to_string())
}

/// The room, message, instruction or run named does not exist.
pub(super) fn absent(what: &str) -> Refusal {
  refused(StatusCode::NOT_FOUND, "not-found", &format!("Nothing stands under {what}."))
}

/// What an instruction hands the session: a fact, or the words of an order.
#[derive(Deserialize)]
struct Said {
  #[serde(default)]
  fact: Option<Value>,

  #[serde(default)]
  order: Option<String>,
}

/// One instruction as a unit queues it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Instruction {
  #[serde(default)]
  agent_name: Option<String>,
  #[serde(default)]
  room: Option<i64>,
  said: Said,
  #[serde(default)]
  kind: Option<String>,
  sort: String,
  #[serde(default)]
  summary: Option<String>,
  #[serde(default)]
  cause: Option<String>,
  #[serde(default)]
  events: Vec<String>,
  #[serde(default)]
  agent_only: bool,
  #[serde(default)]
  rides_until: Option<i64>,
  /// Whether it rides its room's rounds for good, opening no round of its own.
  #[serde(default)]
  rides_for_good: bool,
  #[serde(default)]
  via: Option<String>,
  #[serde(default)]
  run: Option<i64>,
  /// The unit that published it, kept with the row and named in every round it rides.
  #[serde(default)]
  publisher: Option<String>,
  /// Whether its publisher's `kind` is queued once for good: a repeat answers the row first written, delivered or
  /// not, so it needs both.
  #[serde(default)]
  once: bool,
  /// A fixed line the room hears at once as the service's own, as the row is written, for a fact a person must not
  /// wait for a round to hear.
  #[serde(default)]
  line: Option<Value>,
}

/// One notice as a room voices it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Notice {
  fact: Value,
  #[serde(default)]
  kind: Option<String>,
  #[serde(default)]
  events: Vec<String>,
  #[serde(default)]
  rides_until: Option<i64>,
}

/// How far an instruction has gone.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stood {
  Pending,
  Handed,
  Delivered,
}

/// A unit's declaration as a holder.
#[derive(Deserialize, Serialize)]
pub struct Holder {
  address: String,

  #[serde(default)]
  holdings: Vec<Hold>,
}

#[derive(Deserialize, Serialize)]
struct Hold {
  name: String,
  effect: Effect,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Effect {
  Kept,
  Warns,
}

// Where a job's status notice goes (docs/api.md, 「Instructions」). One that names the supervisor that ordered the
// item goes to that supervisor, a name the agency registers no supervisor under read as the default answerer: in
// the room it names where the supervisor answers it, else in a room the
// supervisor answers, its owner account's private room first, else, where it answers none, to its owner account's
// private room in that room's voice; it never goes to another supervisor for the room alone. One that names no
// supervisor is the room's voice's where the room names an answerer, else the default answerer's owner account's
// private room. None where the room it would go to is no private room that stands.
async fn destination(
  receiver: &Receiver,
  said: i64,
  asked: Option<&str>,
) -> Result<Option<(i64, String)>, NotReceived> {
  let Some(named) = asked else {
    return unnamed(receiver, said).await;
  };
  let agent = &orderer(receiver, said, named).await?;

  if agents::answers(receiver, agent, said, crate::listings::Asked::Instruction).await? {
    return Ok(Some((said, agent.to_owned())));
  }

  // A supervisor of one room is told of its work in that room alone, which is where the notice stands.
  if agents::bound_room(receiver, agent).await?.is_some() {
    return Ok(Some((
      said,
      agents::voice_of(receiver, said, crate::listings::Asked::Instruction).await?,
    )));
  }

  let own = accounts::agents_private_room(receiver, agent).await;
  let mut seen = std::collections::HashSet::from([said]);
  let mut rooms: Vec<i64> = own.into_iter().collect();

  rooms.extend(agents::rooms_naming(receiver.db(), agent).await?);
  rooms.retain(|room| seen.insert(*room));

  if let Some(room) =
    agents::first_answered(receiver, agent, &rooms, crate::listings::Asked::Instruction).await?
  {
    return Ok(Some((room, agent.to_owned())));
  }

  let Some(own) = own else {
    println!(
      "bmo-receiver: {agent}, to be told of a job's status in chat {said}, answers no room and its owner keeps no \
       private room, so the notice has nowhere to go"
    );
    return Ok(None);
  };

  println!(
    "bmo-receiver: {agent}, to be told of a job's status in chat {said}, answers no room, so its owner's private \
     room is told"
  );

  Ok(Some((own, agents::voice_of(receiver, own, crate::listings::Asked::Instruction).await?)))
}

// The supervisor a status notice naming one is for: that one, else the default answerer where the agency registers
// none under the name. The listing is asked afresh before a name is called unknown, so one just made is known.
async fn orderer(receiver: &Receiver, said: i64, named: &str) -> Result<String, NotReceived> {
  if agents::registered(receiver, named).await?.is_some() {
    return Ok(named.to_owned());
  }

  receiver.forget_agents();

  if agents::registered(receiver, named).await?.is_some() {
    return Ok(named.to_owned());
  }

  let default = receiver.default_answerer();

  println!(
    "bmo-receiver: a job's status notice for chat {said} names {named}, which is no supervisor, so it is \
     {default}'s"
  );

  Ok(default)
}

// Where a job's status notice that names no supervisor goes: the room's voice where the room names an answerer,
// else the private room of the default answerer's owner account.
async fn unnamed(receiver: &Receiver, said: i64) -> Result<Option<(i64, String)>, NotReceived> {
  if agents::answerer(receiver, said, crate::listings::Asked::Instruction).await?.is_some() {
    return Ok(Some((
      said,
      agents::voice_of(receiver, said, crate::listings::Asked::Instruction).await?,
    )));
  }

  // Else it is the default answerer's, told in its owner account's private room in that room's voice.
  let Some(own) = accounts::agents_private_room(receiver, &receiver.default_answerer()).await else {
    println!(
      "bmo-receiver: a job's status notice for chat {said} names no supervisor, the room no answerer, and the default \
       answerer's owner keeps no private room, so it goes nowhere"
    );
    return Ok(None);
  };

  Ok(Some((own, agents::voice_of(receiver, own, crate::listings::Asked::Instruction).await?)))
}

/// The instruction queued, answered with its id. A job's status notice goes to the supervisor it names, in the
/// room it names or another the supervisor answers, else to its owner account's private room, a name no supervisor
/// is registered under read as the default answerer's; one naming none goes to the room's voice, else to the private
/// room of the default answerer's owner account; refused `private-room-missing` where no room stands for it. Every
/// other instruction keeps the room it names; one that names none goes to the private room of the account the agent queuing it belongs to,
/// the default answerer's where it names none or the agency names it no owner, refused `private-room-missing` where
/// that account has none. One for a room whose
/// registration is gone goes to that same account's private room, opening with the room's number
/// (docs/receiver.md, 「Removing a room's registration」), and one for a number that leads to another room goes
/// there (「A room given another number」).
pub async fn queue_instruction(State(served): State<Served>, body: Bytes) -> Accepted {
  let asked = read::<Instruction>(&body)?;
  let line = asked.line.clone().map(asked_line).transpose()?.flatten();
  let unnamed = |word: &Option<String>| word.as_deref().is_none_or(|word| word.trim().is_empty());

  if asked.once && (unnamed(&asked.kind) || unnamed(&asked.publisher)) {
    return Err(refused(
      StatusCode::BAD_REQUEST,
      "bad-request",
      "An instruction queued once names its kind and its publisher.",
    ));
  }
  let receiver: Receiver = (*served.receiver).clone();
  // An instruction naming no agent is the default answerer's, the agent that answers every room naming none.
  let queuing = asked.agent_name.clone().unwrap_or_else(|| receiver.default_answerer());
  let bound = agents::bound_room(&receiver, &queuing).await.map_err(reached)?;
  let own_room = match bound {
    Some(own) => Some(own),
    None => accounts::agents_or_deployments_private_room(&receiver, &queuing).await,
  };
  let room_id = match asked.room {
    Some(room) => room,
    None => own_room.ok_or_else(|| no_private_room("the account the queuing agent belongs to"))?,
  };
  let room_id = led(&receiver, room_id).await.map_err(store)?.unwrap_or(room_id);

  seatable(&queuing, bound, room_id)?;

  let room = rows::kept_work_room(receiver.db(), room_id, own_room).await.map_err(store)?;
  let told = room.chat_id.ok_or_else(|| {
    no_private_room("the account the queuing agent belongs to, told of a removed room's work,")
  })?;
  let mut text = said(&asked.said);
  let mut queued = Queued {
    kind: asked.kind.as_deref(),
    events: asked.events.clone(),
    rides_until_ms: asked.rides_until,
    rides_session: false,
    rides_for_good: asked.rides_for_good,
    agent_only: asked.agent_only,
    cause: Cause::of_word(asked.cause.as_deref().unwrap_or_default()),
    sort: Some(&asked.sort),
    summary: asked.summary.as_deref(),
    via: asked.via.as_deref(),
    run_id: asked.run,
    publisher: asked.publisher.as_deref(),
    once: asked.once,
    lane: Default::default(),
  };

  if let Some(removed) = room.removed {
    let told_here = CHAT_ROUND.instructions.room_removed.replace("{room}", &removed.to_string());

    text = format!("{told_here} {text}");
    // The removed room's road is not the private room's, and its kind must not replace a pending row of its own.
    queued.via = None;
    // A kind queued once is told apart by it, and so replaces no other row.
    if !queued.once {
      queued.kind = None;
    }
  }

  // A job's status notice follows the supervisor that ordered its item; every other instruction keeps the room it
  // names, whose voice is the room's answerer or the default answerer.
  let (chat_id, agent) = if asked.sort == "job" && asked.said.order.is_some() {
    destination(&receiver, told, asked.agent_name.as_deref())
      .await
      .map_err(reached)?
      .ok_or_else(|| no_private_room("the owner, told of a job's status,"))?
  } else {
    let agent = match room.removed {
      None => match asked.agent_name.clone() {
        None => voice(&receiver, told).await.map_err(reached)?,
        Some(asker)
          if agents::answers(&receiver, &asker, told, crate::listings::Asked::Instruction)
            .await
            .map_err(reached)? =>
        {
          asker
        }
        Some(_) => voice(&receiver, told).await.map_err(reached)?,
      },
      Some(_) => voice(&receiver, told).await.map_err(reached)?,
    };

    (told, agent)
  };
  let (id, written) = queue_told(receiver.db(), &agent, chat_id, &text, &queued).await.map_err(store)?;

  // The line is said once, with the row written, into the room the row names: a repeat says nothing again, and a
  // removed room's row goes to a private room, where the line is not its to hear.
  if let Some(line) = line.filter(|_| written && room.removed.is_none())
    && let Err(why) = receiver.speech().say_line(chat_id, &line).await
  {
    println!("chat {chat_id}: the {} line beside instruction {id} went unsaid: {why}", line.code());
  }

  // A room reply, or a quiet instruction, opens the agent's round there at once; housekeeping and a row that rides
  // wait for the pass.
  let replies = queued.cause == Cause::Reply
    && !queued.agent_only
    && queued.rides_until_ms.is_none()
    && !queued.rides_for_good;

  if (replies || matches!(asked.sort.as_str(), "watch" | "reminder"))
    && let Some(pass) = receiver.pass()
  {
    pass.kick();
  }

  Ok((StatusCode::CREATED, axum::Json(json!({ "id": id }))))
}

/// A fixed line an instruction carries: refused 400 where it reads but is the receiver's own to say; none where it
/// does not read (an unknown code or fields it cannot take), so the instruction is still queued and only the line
/// goes unsaid.
fn asked_line(line: Value) -> Result<Option<FixedLine>, Refusal> {
  match serde_json::from_value::<FixedLine>(line.clone()) {
    Ok(line) if line.asked_by_unit() => Ok(Some(line)),
    Ok(line) => Err(refused(
      StatusCode::BAD_REQUEST,
      "bad-request",
      &format!("the {} line is the receiver's own to say", line.code()),
    )),
    Err(why) => {
      let code = line.get("code").and_then(Value::as_str).unwrap_or("none");

      println!("an instruction's {code} line does not read and goes unsaid: {why}");

      Ok(None)
    }
  }
}

/// The words the session is handed: an order as it was given, a fact as its string, or as its compact JSON where
/// it is no string.
fn said(said: &Said) -> String {
  match said {
    Said {
      order: Some(order),
      fact: _,
    } => order.clone(),
    Said {
      order: _,
      fact: Some(fact),
    } => match fact {
      Value::String(text) => text.clone(),
      other => other.to_string(),
    },
    Said { order: _, fact: _ } => String::new(),
  }
}

/// How far the instruction named has gone; nothing found where it was let go: withdrawn, replaced or lapsed, its
/// row kept all the same.
pub async fn instruction_state(State(served): State<Served>, Path(id): Path<i64>) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();

  let row = one(
    receiver.db(),
    r#"SELECT "handed_at", "delivered_at" FROM "instructions" WHERE "id" = $1 AND "let_go" IS NULL"#,
    vec![id.into()],
  )
  .await
  .map_err(store)?;

  let Some(row) = row else { return Err(absent(&format!("instruction {id}"))) };
  let handed = row.try_get::<Option<i64>>("", "handed_at").ok().flatten();
  let delivered = row.try_get::<Option<i64>>("", "delivered_at").ok().flatten();
  let stood = match (handed, delivered) {
    (_, Some(_)) => Stood::Delivered,
    (Some(_), None) => Stood::Handed,
    (None, None) => Stood::Pending,
  };

  answered(json!({ "id": id, "state": stood }))
}

/// The instruction not yet taken withdrawn. One handed already or gone is no refusal: it is no longer pending.
pub async fn withdraw(State(served): State<Served>, Path(id): Path<i64>) -> Accepted {
  let receiver: Receiver = (*served.receiver).clone();

  run(
    receiver.db(),
    r#"UPDATE "instructions" SET "delivered_at" = $2, "let_go" = $3
       WHERE "id" = $1 AND "handed_at" IS NULL AND "delivered_at" IS NULL"#,
    vec![id.into(), crate::now_ms().into(), crate::chat::instructions::why::WITHDRAWN.into()],
  )
  .await
  .map_err(store)?;

  Ok((StatusCode::NO_CONTENT, axum::Json(json!({}))))
}

// The agent a queued instruction goes to: the room's voice, read as the notice the receiver says itself.
async fn voice(
  receiver: &crate::receiver::Receiver,
  room: i64,
) -> Result<String, crate::receiver::NotReceived> {
  agents::voice_of(receiver, room, crate::listings::Asked::Notice).await
}

/// The notice queued for the room's voice, answered with the id of the instruction it was queued as.
pub async fn notice(State(served): State<Served>, writable: WritableRoom) -> Accepted {
  let room = writable.room;
  let asked = read::<Notice>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let agent = voice(&receiver, room).await.map_err(reached)?;
  let text = said(&Said {
    order: None,
    fact: Some(asked.fact.clone()),
  });
  let queued = Queued {
    kind: asked.kind.as_deref(),
    events: asked.events.clone(),
    rides_until_ms: asked.rides_until,
    sort: Some(NOTICE_SORT),
    ..Queued::default()
  };

  queue(receiver.db(), &agent, room, &text, &queued)
    .await
    .map(|id| (StatusCode::CREATED, axum::Json(json!({ "id": id }))))
    .map_err(store)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NoticeQuery {
  #[serde(default)]
  before: Option<i64>,

  #[serde(default)]
  after: Option<i64>,

  #[serde(default)]
  limit: Option<i64>,

  #[serde(default)]
  kind: Option<String>,

  /// The span a notice was queued in, in epoch milliseconds, both ends included.
  #[serde(default)]
  from: Option<i64>,

  #[serde(default)]
  to: Option<i64>,
}

/// The notices a room was voiced, oldest first, by `before` or `after` and `limit`.
pub async fn notices(State(served): State<Served>, Path(room): Path<i64>, raw: RawQuery) -> Answered {
  let asked = query::<NoticeQuery>(raw)?;
  let bound = i64::min(asked.limit.unwrap_or(50), 500) + 1;
  let mut conditions = vec![r#""chat_id" = $1"#.to_owned(), r#""sort" = 'notice'"#.to_owned()];
  let mut values: Vec<sea_orm::Value> = vec![room.into()];

  if let Some(kind) = &asked.kind {
    values.push(kind.clone().into());
    conditions.push(format!(r#""kind" = ${}"#, values.len()));
  }
  if let Some(from) = asked.from {
    values.push(from.into());
    conditions.push(format!(r#""created_at" >= ${}"#, values.len()));
  }
  if let Some(to) = asked.to {
    values.push(to.into());
    conditions.push(format!(r#""created_at" <= ${}"#, values.len()));
  }

  let (order, cursor) = match (asked.before, asked.after) {
    (Some(before), _) => {
      values.push(before.into());
      conditions.push(format!(r#""id" < ${}"#, values.len()));
      ("DESC", true)
    }
    (None, Some(after)) => {
      values.push(after.into());
      conditions.push(format!(r#""id" > ${}"#, values.len()));
      ("ASC", false)
    }
    (None, None) => ("DESC", true),
  };

  values.push(bound.into());
  let sql = format!(
    r#"SELECT "id", "kind", "summary", "text", "created_at" FROM "instructions"
       WHERE {} ORDER BY "id" {} LIMIT ${}"#,
    conditions.join(" AND "),
    order,
    values.len(),
  );
  let receiver: Receiver = (*served.receiver).clone();
  let rows = crate::all(receiver.db(), &sql, values).await.map_err(store)?;
  let more = i64::try_from(rows.len()).unwrap_or(0) == bound;
  let kept: Vec<_> = if cursor {
    rows.into_iter().take(usize::try_from(bound - 1).unwrap_or(0)).collect()
  } else {
    rows
  };
  let mut items: Vec<Value> = kept
    .iter()
    .map(|row| {
      let created: i64 = row.try_get("", "created_at").unwrap_or(0);

      json!({
        "id": row.try_get::<i64>("", "id").ok(),
        "kind": row.try_get::<Option<String>>("", "kind").ok().flatten(),
        "summary": row.try_get::<Option<String>>("", "summary").ok().flatten(),
        "text": row.try_get::<String>("", "text").unwrap_or_default(),
        "createdAt": created,
      })
    })
    .collect();
  if cursor {
    items.reverse();
  }

  answered(json!({ "items": items, "more": more }))
}

/// The unit declared a holder of rows naming a room; its earlier declaration replaced.
pub async fn declare(State(served): State<Served>, Path(holder): Path<String>, body: Bytes) -> Accepted {
  let asked = read::<Holder>(&body)?;
  let receiver: Receiver = (*served.receiver).clone();

  settings::set(receiver.db(), &key(&holder), &json!(asked).to_string())
    .await
    .map(|_| (StatusCode::NO_CONTENT, axum::Json(json!({}))))
    .map_err(store)
}

pub fn key(unit: &str) -> String {
  format!("{HOLDER_KEY}{unit}")
}
