//! Every line the system says in a chat on its own account (docs/voiced-notices.md): the fact handed to the room's
//! own voice as one quiet instruction row, written alone as one English line. Each producer owns the fact it writes.

use super::instructions::{Queued, queue};
use crate::receiver::wake::agents::voice_of;
use crate::receiver::{NotReceived, Receiver};

/// What a notice hands the room's voice: the fact as the producer recorded it, the kind it stands under, which a
/// newer notice of the same kind replaces while it waits, and, where it waits for the round after rather than
/// opening one, for good.
#[derive(Debug, Clone)]
pub struct Voiced {
  pub fact: String,
  pub kind: Option<String>,
  pub events: Vec<String>,
  pub rides: bool,
}

/// The notice queued for the session of the room's voice, in place of one of the same kind not yet handed over;
/// its row.
pub async fn queue_notice(receiver: &Receiver, chat_id: i64, notice: &Voiced) -> Result<i64, NotReceived> {
  let voice = voice_of(receiver, chat_id, crate::listings::Asked::Notice).await?;

  queue_notice_as(receiver, &voice, chat_id, notice).await
}

/// The notice queued for the session of the agent given, as `queue_notice` queues it for the room's voice.
pub async fn queue_notice_as(
  receiver: &Receiver,
  agent: &str,
  chat_id: i64,
  notice: &Voiced,
) -> Result<i64, NotReceived> {
  let queued = Queued {
    kind: notice.kind.as_deref(),
    events: notice.events.clone(),
    rides_for_good: notice.rides,
    sort: Some("notice"),
    summary: Some(notice.fact.trim()),
    ..Queued::default()
  };

  Ok(queue(receiver.db(), agent, chat_id, notice.fact.trim(), &queued).await?)
}
