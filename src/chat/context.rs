//! A round's prompt opened on its way out (docs/unified-bmo.md, 「The system prompt and the room switch」): the room's
//! situation note an update round carries goes whole or as the line saying the session holds that version, and once
//! the round is answered the room is written down as one the session has seen. A round carries nothing of its room
//! beside its own lines.

use std::collections::HashMap;

use receiver_ports::http::PortFailure;

use crate::receiver::Receiver;
use crate::{Fault, run};

// Why the agency's record of what a session holds could not be read or written.
fn unrecorded(why: PortFailure) -> Fault {
  Fault::new(format!("the agency's record of what the session holds: {why}"))
}

/// What a session holds of what was read, as the agency keeps it: each path with the version it holds.
pub async fn loaded_in(
  receiver: &Receiver,
  session: Option<&str>,
) -> Result<HashMap<String, String>, Fault> {
  let Some(session) = session else { return Ok(HashMap::new()) };
  let loads = receiver.units().agency.loads(session).await.map_err(unrecorded)?;

  Ok(loads.into_iter().map(|load| (load.path, load.version)).collect())
}

/// Everything read let go of a session that folds: it keeps its name and loses the detail.
pub async fn forget_documents(receiver: &Receiver, session: Option<&str>) -> Result<(), Fault> {
  if let Some(session) = session {
    receiver.units().agency.forget_loads(session).await.map_err(unrecorded)?;
  }

  Ok(())
}

/// The room a delivered round was in, written under the session that took it as one the session has seen, which a
/// later round of the session tells a return to a room from a first visit by.
pub async fn remember_room(receiver: &Receiver, session: &str, chat_id: i64) -> Result<(), Fault> {
  run(
    receiver.db(),
    r#"INSERT INTO "bmo_session_rooms" VALUES ($1, $2) ON CONFLICT DO NOTHING"#,
    vec![session.into(), chat_id.into()],
  )
  .await?;

  Ok(())
}
