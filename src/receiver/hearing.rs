//! A voice note heard before its round (docs/messages.md, 「Every kind of message」; docs/instruction.md, 「A voice
//! note」): the saved recording is handed to the listening tool through the tool host, and what it heard, how
//! long it ran and whether it could be heard are kept on the message. A recording that cannot be heard is a
//! state of its own, so the round says so instead of saying nothing. One recording standing on the disk is heard
//! the one way, whether it comes with a hand-over or is taken up again by the mending of a room's lines
//! (`docs/messages.md`, 「The archive」), so its row's hearing state is written from one place.

use std::path::Path;

use bmo_chat_client::ChatFileKind;
use receiver_policy::roads::ROADS;
use sea_orm::DatabaseConnection;

use super::files::{self, Handed};
use super::{Receiver, rows};
use crate::Fault;

/// Whether a message's files are a voice note: the service says a recording made to be heard as speech, or the
/// message is the voice mark the receiver itself writes.
fn voice(inbound: &super::Inbound, files: &[impl Handed]) -> bool {
  files.iter().any(|file| file.kind() == Some(ChatFileKind::VoiceNote))
    || (inbound.text.trim_start().starts_with(&ROADS.marks.voice)
      && files.iter().any(|file| file.mime().to_ascii_lowercase().starts_with("audio/")))
}

/// The transcript, length and hearing state of a voice note's message, once its recording stands. A recording
/// that cannot be heard leaves the message saying so; it never leaves it silent.
pub async fn hear(
  receiver: &Receiver,
  inbound: &super::Inbound,
  files: &[impl Handed],
) -> Result<(), Fault> {
  // A recording heard before its message was kept is not heard again.
  if inbound.voice_state.as_deref() == Some("heard") || !voice(inbound, files) {
    return Ok(());
  }

  let Some(path) = files::voice_path(receiver.db(), inbound).await? else {
    return Ok(());
  };

  heard(receiver, inbound.chat_id, inbound.message_id, Path::new(&path)).await.map(|_| ())
}

/// A spoken line's words without the voice mark, which only a line with a sound, or one promised a sound, carries
/// as a mark: on any other line, and on one that is the mark alone, the words stand as they are.
pub async fn unmarked(
  db: &DatabaseConnection,
  room: i64,
  line: i64,
  text: String,
) -> Result<String, Fault> {
  let Some(said) = text
    .strip_prefix(&ROADS.marks.voice)
    .filter(|rest| rest.starts_with(char::is_whitespace))
    .map(str::trim_start)
    .filter(|said| !said.is_empty())
  else {
    return Ok(text);
  };
  let spoken = crate::one(
    db,
    r#"SELECT 1 AS "one" FROM "messages" m
       WHERE m."chat_id" = $1 AND m."message_id" = $2
         AND (m."file_state" IS NOT NULL OR m."voice_state" IS NOT NULL OR m."voice_seconds" IS NOT NULL
              OR EXISTS (SELECT 1 FROM "collected_items" c
                          WHERE c."chat_id" = m."chat_id" AND c."message_id" = m."message_id"
                            AND c."kind" = 'audio'))"#,
    vec![room.into(), line.into()],
  )
  .await?
  .is_some();

  Ok(if spoken { said.to_owned() } else { text })
}

/// What became of one recording's hearing.
pub struct Told {
  /// Whether the tool gave a transcript.
  pub heard: bool,
  /// How long the recording ran, where it was heard.
  pub seconds: Option<f64>,
  /// Why it could not be heard, where it could not.
  pub reason: Option<String>,
}

/// The hearing of one recording that stands on the disk, told on the row of the message that carried it: its
/// transcript, length and state. A recording that cannot be heard leaves the row saying so and the reason with it;
/// it never leaves it silent. Only a row that could not be written is a fault.
pub async fn heard(receiver: &Receiver, room: i64, line: i64, path: &Path) -> Result<Told, Fault> {
  let db = receiver.db();
  let why = match receiver.units().hearing.clone() {
    None => Some("no listening tool is configured".to_owned()),
    Some(hearing) => match hearing.transcribe(path).await {
      Ok(heard) => {
        let said = heard.seconds.map(|seconds| format!("{seconds:.1}")).unwrap_or_else(|| "?".to_owned());

        rows::set_voice(db, room, line, Some(&heard.transcript), heard.seconds, "heard").await?;

        println!("chat {room}: the voice note of message {line} was heard ({said} seconds)");

        return Ok(Told {
          heard: true,
          seconds: heard.seconds,
          reason: None,
        });
      }
      Err(why) => Some(why.to_string()),
    },
  };

  rows::set_voice(db, room, line, None, None, "failed").await?;

  eprintln!(
    "bmo-receiver: the voice note of message {line} in room {room} could not be heard: {}",
    why.as_deref().unwrap_or_default()
  );

  Ok(Told {
    heard: false,
    seconds: None,
    reason: why,
  })
}
