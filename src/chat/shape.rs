//! A room's words as the default answerer's session reads them (docs/messages.md, 「The line grammar」;
//! docs/pictures.md, 「Pictures received」): one line to a send, its head naming the room, the sender, the
//! message and where it carries them the message it replies to and the length of its voice, its time and its
//! words, and a note on its own line under the words for each file, picture or album it carries.

use std::collections::HashMap;
use std::path::Path;

use crate::js;
use chrono::{DateTime, Datelike, Utc};
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use receiver_policy::roads::ROADS;

use crate::Fault;
use crate::chat::live;
use crate::receiver::wake::agents;
use crate::receiver::{Inbound, Receiver, files, rows};
use crate::store::settings::get;
use crate::{all, one};

// An instant at the policy's fixed offset from UTC; none for one no calendar holds.
fn shifted(milliseconds: i64) -> Option<DateTime<Utc>> {
  DateTime::from_timestamp_millis(
    milliseconds.saturating_add(CHAT_ROUND.line.utc_offset_minutes.saturating_mul(60_000)),
  )
}

// An instant in `format`, at the policy's fixed offset from UTC.
fn written_at(milliseconds: i64, format: &str) -> String {
  shifted(milliseconds).unwrap_or_default().format(format).to_string()
}

/// An instant as a line writes one: the month and day, the hour and minute, at the policy's fixed offset from UTC.
pub fn clock(milliseconds: i64) -> String {
  written_at(milliseconds, &CHAT_ROUND.line.time_format)
}

/// An instant with the time zone it is written in, for a reader who may live in another, and with its year where that
/// is not the year `now` falls in there; none for an instant no calendar holds.
pub fn zoned_clock(milliseconds: i64, now: i64) -> Option<String> {
  let at = shifted(milliseconds)?;
  let format = if shifted(now).is_some_and(|now| now.year() == at.year()) {
    &CHAT_ROUND.line.time_format
  } else {
    &CHAT_ROUND.line.dated_time_format
  };
  let minutes = CHAT_ROUND.line.utc_offset_minutes;
  let (sign, minutes) = (if minutes < 0 { '-' } else { '+' }, minutes.abs());

  Some(format!("{} (UTC{sign}{:02}:{:02})", at.format(format), minutes / 60, minutes % 60))
}

/// The time field a line carries at the end of its head.
pub fn time_field(milliseconds: i64) -> String {
  fill_marks(&CHAT_ROUND.line.time, &[("at", &clock(milliseconds))])
}

/// The words of a line as it carries them: every line after the first begins with the indent, so no line of a
/// person's words can open as a line of the system's.
pub fn indented(words: &str) -> String {
  let indent = &CHAT_ROUND.line.indent;
  let mut lines = words.trim_end_matches(['\r', '\n']).lines();
  let mut written = lines.next().unwrap_or_default().to_owned();

  for line in lines {
    written.push('\n');
    written.push_str(indent);
    written.push_str(line);
  }

  written
}

/// One line as the session reads it: the head's fields, the time, then the colon and the words, the notes
/// each on a line of its own at the first column.
pub fn line(fields: &str, sent_at: i64, words: &str, notes: &[String]) -> String {
  timed_line(fields, &time_field(sent_at), words, notes)
}

fn timed_line(fields: &str, time: &str, words: &str, notes: &[String]) -> String {
  let head = format!("{fields}{time}{}", CHAT_ROUND.line.colon);
  let mut written = format!("{head}{}", indented(words)).trim_end().to_owned();

  for note in notes {
    written.push('\n');
    written.push_str(note);
  }

  written
}

/// One send: the message its line stands under, and the other messages of its album.
pub struct Send<'a> {
  pub message: &'a Inbound,
  pub rest: Vec<&'a Inbound>,
}

/// The messages as the sends they went out in: the rows of one album stand under its first row the list holds.
pub fn sends(messages: &[Inbound]) -> Vec<Send<'_>> {
  let mut sends: Vec<Send<'_>> = Vec::new();
  let mut albums: HashMap<i64, usize> = HashMap::new();

  for message in messages {
    if let Some(album) = message.album
      && let Some(at) = albums.get(&album)
    {
      sends[*at].rest.push(message);
      continue;
    }

    if let Some(album) = message.album {
      albums.insert(album, sends.len());
    }

    sends.push(Send {
      message,
      rest: vec![],
    });
  }

  sends
}

/// What one send said: the words any of its messages carried, the bare picture mark left out wherever one of
/// them carried words.
pub fn send_words(send: &Send<'_>) -> String {
  if send.rest.is_empty() {
    return send.message.text.clone();
  }

  let mark = ROADS.marks.picture.as_str();
  let said: Vec<&str> = std::iter::once(send.message)
    .chain(send.rest.iter().copied())
    .map(|message| js::trim(&message.text))
    .filter(|text| !text.is_empty() && *text != mark)
    .collect();

  if said.is_empty() { send.message.text.clone() } else { said.join("\n") }
}

/// Words on one line: every run of spaces and line breaks one space, none at either end.
pub fn flatten(text: &str) -> String {
  let mut flat = String::new();
  let mut spaced = false;

  for character in text.chars() {
    if js::is_space(character) {
      spaced = true;
    } else {
      if spaced && !flat.is_empty() {
        flat.push(' ');
      }

      spaced = false;
      flat.push(character);
    }
  }

  flat
}

/// A quoted message on its way into a one-line note: its line breaks gone, cut at the limit with a mark.
pub fn clip_quote(text: &str) -> String {
  let flat = flatten(text);
  let shape = &CHAT_ROUND.shape;

  if js::units(&flat) <= shape.quote_limit {
    return flat;
  }

  let units: Vec<u16> = flat.encode_utf16().take(shape.quote_limit).collect();

  format!("{}{}", String::from_utf16_lossy(&units), shape.quote_cut)
}

/// The note naming the other messages a send went out with.
pub fn album_note(send: &Send<'_>) -> Option<String> {
  (!send.rest.is_empty()).then(|| {
    let ids: Vec<String> = send.rest.iter().map(|message| format!("#{}", message.message_id)).collect();

    fill_marks(&CHAT_ROUND.shape.album, &[("ids", &ids.join(", "))])
  })
}

/// One message's line: when it was said, in which room, its number, who said it, what it replies to, whether
/// and how long it was said aloud, how it was said in a live talk and its words.
pub struct ShapeLine<'a> {
  pub sent_at: i64,
  pub chat_id: i64,
  pub message_id: i64,
  pub sender: &'a str,
  pub reply_to: Option<i64>,
  /// Whether the words were said aloud and written down by machine.
  pub voice: bool,
  pub audio_seconds: Option<&'a str>,
  /// How it was said, where it is a part of a live talk.
  pub live: Option<&'a live::Part>,
  pub text: &'a str,
  pub notes: &'a [String],
}

pub fn shape_line(line: &ShapeLine<'_>) -> String {
  let shape = &CHAT_ROUND.shape;
  let sender = if line.sender.is_empty() { shape.unknown.as_str() } else { line.sender };
  let mut fields = fill_marks(
    &shape.head,
    &[
      ("chat", &line.chat_id.to_string()),
      ("voice", if line.voice { &shape.voice } else { "" }),
      ("user", sender),
      ("message", &line.message_id.to_string()),
    ],
  );

  if let Some(reply) = line.reply_to {
    fields.push_str(&fill_marks(&shape.reply, &[("id", &reply.to_string())]));
  }

  if let Some(seconds) = line.audio_seconds {
    fields.push_str(&fill_marks(&shape.audio, &[("seconds", seconds)]));
  }

  let Some(part) = line.live else {
    return self::line(&fields, line.sent_at, line.text, line.notes);
  };

  fields.push_str(&shape.live);

  if let Some(after) = part.after_ms {
    let seconds = format!("{:.1}", after as f64 / 1_000.0);

    fields.push_str(&fill_marks(&shape.after, &[("seconds", &seconds)]));
  }

  if part.more {
    fields.push_str(&shape.more);
  }

  let cut = part.cut.as_ref().map(|cut| {
    fill_marks(
      &shape.cut,
      &[("id", &cut.message_id.to_string()), ("seconds", &format!("{:.1}", cut.seconds))],
    )
  });
  let sounds = part.sounds.iter().map(|sound| {
    fill_marks(
      &shape.sound_before,
      &[("names", &sound.names.join(", ")), ("id", &sound.message_id.to_string())],
    )
  });
  let notes: Vec<String> = cut.into_iter().chain(sounds).chain(line.notes.iter().cloned()).collect();
  let time = fill_marks(
    &CHAT_ROUND.line.time,
    &[("at", &written_at(line.sent_at, &CHAT_ROUND.line.live_time_format))],
  );

  timed_line(&fields, &time, line.text, &notes)
}

/// Whether the agent looks at the pictures of a room: the room's own switch, the deployment's otherwise.
pub async fn looks_in(receiver: &Receiver, chat_id: i64) -> Result<bool, Fault> {
  let row = one(
    receiver.db(),
    r#"SELECT "look" FROM "photo_chats" WHERE "chat_id" = $1"#,
    vec![chat_id.into()],
  )
  .await?;
  if let Some(row) = row {
    return Ok(row.try_get::<i64>("", "look")? == 1);
  }

  Ok(get(receiver.db(), "photos_look").await?.as_deref() == Some("on"))
}

fn image_attached(look: bool, stored: Option<&str>) -> String {
  let shape = &CHAT_ROUND.shape;

  match (look, stored) {
    (false, _) => shape.image_attached_blind.clone(),
    (true, None) => shape.image_attached_gone.clone(),
    (true, Some(path)) => fill_marks(&shape.image_attached, &[("path", path)]),
  }
}

// A path the disk still holds.
fn present(path: &str) -> bool {
  Path::new(path).exists()
}

/// Who a message's line stands under: its sender's number; where it names none, the agent whose words it keeps,
/// under the number the room gave that agent, else the number its newest words there are archived under, else its
/// registration name.
pub async fn line_sender(receiver: &Receiver, message: &Inbound) -> String {
  if let Some(sender) = message.sender_id {
    return sender.to_string();
  }

  let kept = rows::kept_agent(receiver.db(), message.chat_id, message.message_id)
    .await
    .ok()
    .flatten();

  match kept {
    Some(agent) => match agents::number_in(receiver, message.chat_id, &agent).await {
      Ok(Some(number)) => number.to_string(),
      _ => agent,
    },
    None => String::new(),
  }
}

/// What reading a room's words needs beyond the archive.
pub struct Reading<'a> {
  pub receiver: &'a Receiver,
}

impl Reading<'_> {
  /// One send as its line.
  pub async fn send_line(&self, send: &Send<'_>) -> Result<String, Fault> {
    let shape = &CHAT_ROUND.shape;
    let message = send.message;
    let mut notes = Vec::new();
    let look = looks_in(self.receiver, message.chat_id).await?;
    let mut pictures = 0;
    let mut heard: Option<(String, String)> = None;
    let sent: Vec<Inbound> = std::iter::once(message).chain(send.rest.iter().copied()).cloned().collect();
    let voices = live::voice_phrases(self.receiver.db(), message.chat_id, &sent).await?;
    let sounds = live::sound_lines(self.receiver.db(), message.chat_id, &sent).await?;

    for one in std::iter::once(message).chain(send.rest.iter().copied()) {
      if let Some(path) = &one.image_path {
        for picture in files::pictures_of(path, one.message_id) {
          let picture = picture.to_string_lossy();

          notes.push(image_attached(look, present(&picture).then_some(picture.as_ref())));
          pictures += 1;
        }
      } else if one.image_state.as_deref() == Some("failed") {
        notes.push(shape.image_not_stored.clone());
      }

      if let Some(state) = &one.voice_state {
        let seconds = one
          .voice_seconds
          .map(|seconds| format!("{seconds:.1}"))
          .unwrap_or_else(|| "?".to_owned());
        let transcript = one
          .transcript
          .as_deref()
          .unwrap_or_default()
          .split_whitespace()
          .collect::<Vec<_>>()
          .join(" ");

        match state.as_str() {
          "heard" if transcript.is_empty() => notes.push(shape.voice_empty.clone()),
          "heard" => {}
          _ => notes.push(shape.voice_failed.clone()),
        }

        heard.get_or_insert((seconds, transcript));
      }

      if let Some(phrase) = voices.get(&one.message_id) {
        notes.push(phrase.clone());
      }

      let kept = all(
        self.receiver.db(),
        r#"SELECT "source", "stored_path", "summary", "kind" FROM "collected_items"
             WHERE "chat_id" = $1 AND "message_id" = $2 AND "kind" IN ('audio', 'video', 'animation', 'sticker', 'document')
               AND "source" NOT LIKE 'agent:%'
             ORDER BY "id""#,
        vec![one.chat_id.into(), one.message_id.into()],
      )
      .await?;

      for file in kept {
        let kind: String = file.try_get("", "kind")?;

        // A voice message's sound is its transcript, or the word that none could be made, and has no line of its own.
        // A live talk's sound is its labels, and has none either.
        if (one.voice_state.is_some() || sounds.contains(&one.message_id)) && kind == "audio" {
          continue;
        }

        let name: String = file.try_get("", "source")?;
        let stored: Option<String> = file.try_get("", "stored_path")?;
        let summary: Option<String> = file.try_get("", "summary")?;

        match &stored {
          Some(path) if present(path) => {
            let note = match kind == "sticker" && name.starts_with(&ROADS.gathering.inline_emoticon_prefix)
            {
              true => &shape.emoticon_attached,
              false => &shape.file_saved,
            };

            notes.push(fill_marks(note, &[("name", &name), ("path", path)]))
          }
          Some(_) => notes.push(fill_marks(&shape.file_not_stored, &[("name", &name)])),
          None if summary.is_some() => notes.push(fill_marks(&shape.file_not_stored, &[("name", &name)])),
          None => {}
        }
      }
    }

    if pictures > 1 {
      notes.push(fill_marks(&shape.album_pictures, &[("count", &pictures.to_string())]));
    }
    notes.extend(album_note(send));

    if let Some(passage) =
      message.quoted_passage.as_deref().map(clip_quote).filter(|passage| !passage.is_empty())
    {
      notes.push(fill_marks(&shape.quoted_passage, &[("quote", passage.as_str())]));
    }

    // A voice message's words are what was heard in it, and the mark a chat service keeps it under says nothing.
    let text = match &heard {
      Some((_, transcript)) => transcript.clone(),
      None => send_words(send),
    };
    let seconds = heard.as_ref().map(|(seconds, _)| seconds.as_str());
    let sender = line_sender(self.receiver, message).await;
    let part = match live::line_of(self.receiver.db(), message.chat_id, message.message_id).await? {
      Some(live::Line::Part(part)) => Some(part),
      Some(live::Line::Sound(_)) | None => None,
    };

    Ok(shape_line(&ShapeLine {
      sent_at: message.sent_at,
      chat_id: message.chat_id,
      message_id: message.message_id,
      sender: &sender,
      reply_to: message.reply_to_message_id,
      voice: heard.is_some(),
      audio_seconds: seconds,
      live: part.as_ref(),
      text: &text,
      notes: &notes,
    }))
  }

  /// The messages as the session reads them, one line to a send.
  pub async fn lines(&self, messages: &[Inbound]) -> Result<Vec<String>, Fault> {
    let mut lines = Vec::new();

    for send in sends(messages) {
      lines.push(self.send_line(&send).await?);
    }

    Ok(lines)
  }
}
