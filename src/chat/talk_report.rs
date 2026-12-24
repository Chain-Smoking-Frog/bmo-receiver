//! What the live talk's session tells the working session of a talk as it goes (docs/messages.md, 「The live talk」):
//! what was said there and what was answered, taken from the room's record, so no model writes it over. Small talk
//! gathers in one row that rides the working session's next round; what the talk's session hands over goes at once
//! with what has gathered.

use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};

use super::instructions::{Queued, queue, spoken_by, why};
use super::live;
use super::shape::Reading;
use crate::receiver::{Inbound, Receiver, rows};
use crate::store::settings;
use crate::{Fault, now_ms, one, run};
use std::collections::{BTreeSet, HashSet};

// What a room's report is kept under.
const KEPT: &str = "talk_report:";

/// What the talk's session hands over beside the talk's lines.
#[derive(Clone, Copy, Debug)]
pub struct Handed<'a> {
  pub kind: &'a str,
  pub content: &'a str,
}

/// How the report is to reach the working session.
#[derive(Clone, Copy, Debug)]
pub enum Sending<'a> {
  /// What was answered gathered to ride its next round.
  Gather,
  /// Everything said so far, at once, with what is handed over.
  Now(Handed<'a>),
  /// What is left as the talk ends, opening one round; the words named were handed on unanswered.
  End(&'a [i64]),
}

// Where the room's report stands: the row gathering it, the line its lines start after and the last line in it,
// none where the room held no line then.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Gathered {
  row: Option<i64>,
  from: Option<i64>,
  to: Option<i64>,
  /// Who has spoken what this talk has reported.
  #[serde(default)]
  speakers: BTreeSet<Option<i64>>,
}

fn key(room: i64) -> String {
  format!("{KEPT}{room}")
}

async fn gathered(db: &DatabaseConnection, room: i64) -> Result<Gathered, Fault> {
  let value = settings::get(db, &key(room)).await?;

  Ok(value.and_then(|value| serde_json::from_str(&value).ok()).unwrap_or_default())
}

async fn keep(db: &DatabaseConnection, room: i64, gathered: &Gathered) -> Result<(), Fault> {
  let value = serde_json::to_string(gathered).map_err(|why| Fault::new(why.to_string()))?;

  settings::set(db, &key(room), &value).await
}

/// The room's report begun anew after the line named: nothing before it is told.
pub async fn begin(receiver: &Receiver, room: i64, after: Option<i64>) -> Result<(), Fault> {
  let _writing = receiver.talk_lanes().reporting().await;
  let fresh = Gathered {
    row: None,
    from: after,
    to: after,
    speakers: BTreeSet::new(),
  };

  keep(receiver.db(), room, &fresh).await
}

// Whether no round has taken the row yet.
async fn waits(db: &DatabaseConnection, row: i64) -> Result<bool, Fault> {
  let found = one(
    db,
    r#"SELECT "id" FROM "instructions" WHERE "id" = $1 AND "handed_at" IS NULL AND "delivered_at" IS NULL"#,
    vec![row.into()],
  )
  .await?;

  Ok(found.is_some())
}

// The gathering row let go, where no round has taken it.
async fn taken_back(db: &DatabaseConnection, row: i64) -> Result<bool, Fault> {
  let taken = one(
    db,
    r#"UPDATE "instructions" SET "delivered_at" = $2, "let_go" = $3
       WHERE "id" = $1 AND "handed_at" IS NULL AND "delivered_at" IS NULL RETURNING "id""#,
    vec![row.into(), now_ms().into(), why::REPLACED.into()],
  )
  .await?;

  Ok(taken.is_some())
}

/// The gathering row let go, where no round has taken it: its lines are handed over another way.
pub async fn dropped(receiver: &Receiver, room: i64) -> Result<(), Fault> {
  let _writing = receiver.talk_lanes().reporting().await;

  if let Some(row) = gathered(receiver.db(), room).await?.row {
    taken_back(receiver.db(), row).await?;
  }

  Ok(())
}

/// The room's talk reported to the supervisor's working session.
pub async fn report(
  receiver: &Receiver,
  room: i64,
  agent: &str,
  sending: Sending<'_>,
) -> Result<(), Fault> {
  let _writing = receiver.talk_lanes().reporting().await;
  let db = receiver.db();
  let kept = gathered(db, room).await?;
  // A gathering row no round has taken is written again with what came since, and let go only once the new one
  // stands, so a write that fails loses no line.
  let pending = match kept.row {
    Some(row) => waits(db, row).await?.then_some(row),
    None => None,
  };
  let from = if pending.is_some() { kept.from } else { kept.to };
  let mut lines = since(receiver, room, from).await?;
  let own = rows::agent_message_ids(db, room, &lines).await?;

  // A word not answered yet waits for the report its answer is in, so it is never answered from both sides.
  if matches!(sending, Sending::Gather) {
    // Cut where the read mark would stand, so no line past it is marked as told.
    let answers: Vec<i64> =
      lines.iter().map(|line| line.message_id).filter(|id| own.contains(id)).collect();

    match rows::mark_of(db, room, Some(&answers)).await? {
      Some(answered) => {
        let unanswered: HashSet<i64> = rows::messages_after(db, room, answered, "")
          .await?
          .iter()
          .map(|line| line.message_id)
          .collect();

        lines.retain(|line| !unanswered.contains(&line.message_id));
      }
      None => lines.clear(),
    }
  }

  if let Sending::End(handed_on) = sending {
    lines.retain(|line| !handed_on.contains(&line.message_id));
  }

  // A sound alone opens no round of the working session's.
  let sounds = live::sound_lines(db, room, &lines).await?;
  let said = lines
    .iter()
    .any(|line| !own.contains(&line.message_id) && !sounds.contains(&line.message_id));

  // A row taken back stands for lines already read, so it is written again whatever came since.
  if !said && pending.is_none() && !matches!(sending, Sending::Now(_)) {
    return Ok(());
  }

  let told: Vec<i64> = lines.iter().map(|line| line.message_id).collect();
  let to = rows::mark_of(db, room, Some(&told)).await?.or(from);
  let rendered = Reading { receiver }.lines(&lines).await?.join("\n");
  let policy = &CHAT_ROUND.live_lane;
  let chat = room.to_string();
  let text = match sending {
    Sending::Now(handed) => fill_marks(
      &policy.report_asked,
      &[
        ("room", &chat),
        ("kind", handed.kind),
        ("content", handed.content),
        ("lines", &rendered),
      ],
    ),
    Sending::Gather | Sending::End(_) => {
      fill_marks(&policy.report_row, &[("room", &chat), ("lines", &rendered)])
    }
  };
  let asked = match sending {
    Sending::Now(handed) => Some(format!("{}: {}", handed.kind, handed.content)),
    Sending::Gather | Sending::End(_) => None,
  };
  let queued = Queued {
    publisher: Some(&policy.tag),
    rides_session: matches!(sending, Sending::Gather),
    // What is asked, kept short for the talk's `[work]` line until a round has done with the row.
    summary: asked.as_deref(),
    ..Queued::default()
  };
  let row = queue(db, agent, room, &text, &queued).await?;
  let mut speakers = kept.speakers;

  speakers.extend(speakers_of(&lines, &own));
  spoken_by(db, row, &speakers).await?;

  match pending {
    Some(before) if before != row => {
      taken_back(db, before).await?;
    }
    // The same words as the gathering row holds, so it is that row which now goes at once.
    Some(_) if !matches!(sending, Sending::Gather) => {
      run(db, r#"UPDATE "instructions" SET "rides" = 0 WHERE "id" = $1"#, vec![row.into()]).await?;
    }
    _ => {}
  }

  keep(
    db,
    room,
    &Gathered {
      row: matches!(sending, Sending::Gather).then_some(row),
      from,
      to,
      speakers,
    },
  )
  .await?;

  if !matches!(sending, Sending::Gather)
    && let Some(pass) = receiver.pass()
  {
    pass.kick();
  }

  Ok(())
}

async fn since(receiver: &Receiver, room: i64, after: Option<i64>) -> Result<Vec<Inbound>, Fault> {
  match after {
    Some(after) => rows::messages_after(receiver.db(), room, after, "").await,
    None => rows::recent_messages(receiver.db(), room, u64::MAX, "").await,
  }
}

/// Who spoke the lines that are not the agent's own.
pub fn speakers_of<'a>(
  lines: &'a [Inbound],
  own: &'a HashSet<i64>,
) -> impl Iterator<Item = Option<i64>> + 'a {
  lines.iter().filter(|line| !own.contains(&line.message_id)).map(|line| line.sender_id)
}
