//! A live voice talk (docs/api.md, 「The live talk」): the talk held open for a room, each part said in it kept as the
//! person's voice message and handed to the room's agents with no answer waited on, and a voice claimed by its
//! speaker saved as theirs.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use bmo_chat_client::ChatFileKind;
use receiver_ports::speech::Speaker;
use room_calls::sends::{Asker, TalkReportKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::accounts::speaker;
use super::say::{FilesForm, carried_after_keeping, files_form, known, locked, sendable};
use super::writable::WritableRoom;
use super::{Answered, Refusal, Served, answered, read, refused, store};
use crate::Fault;
use crate::accounts::{self, Privacy};
use crate::chat::lane::Lane;
use crate::chat::talk_report::{self, Handed as HandedOver, Sending};
use crate::chat::{handed, live, talk_floor, talk_lane, talk_times, voices};
use crate::listings::Asked;
use crate::now_ms;
use crate::receiver::files::Handed;
use crate::receiver::incoming::Incoming;
use crate::receiver::wake::agents;
use crate::receiver::{Context, Inbound, Receiver};
use crate::roads::providers::Carried;
use crate::roads::{Road, record};
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use receiver_policy::roads::ROADS;

// The samples a second of a talk's sound holds.
const SAMPLE_RATE: f64 = 16_000.0;

#[derive(Deserialize)]
struct Switched {
  #[serde(default)]
  name: String,
  since: i64,
  // Whether the listener tells when a line said aloud sounds.
  #[serde(default, rename = "tellsSounded")]
  tells_sounded: bool,
}

/// `POST /rooms/{roomId}/live-talks`: `account`, `name` and `since`, answered with the talk's name, the voices the account
/// knows, each as `key` and `name`, and the `names` its hearing is to be told of.
pub async fn open(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let room = writable.room;
  let receiver: Receiver = (*served.receiver).clone();
  let asked = read::<Switched>(writable.writer.body())?;
  let name = asked.name.trim();
  let (Some(account), false) = (writable.writer.account(), name.is_empty()) else {
    return Err(refused(StatusCode::BAD_REQUEST, "bad-request", "account, name and since are required"));
  };

  if !known(&receiver, room).await? {
    return Err(refused(StatusCode::NOT_FOUND, "no-route", &format!("unknown chat {room}")));
  }

  locked(&receiver, room).await?;

  let supervisor = talked_to(&receiver, room, account).await?;
  let speaking = speaker(&receiver, account, name).await?;
  let voices = known_voices(&receiver, account).await?;
  let called = called_by(&receiver, &supervisor).await;
  let names = heard_names(&called, &voices);
  let (talk, emptied) = receiver.live_talks().open(
    asked.since,
    live::Talk {
      room,
      account,
      supervisor: supervisor.clone(),
      sender_id: speaking.sender_id,
      name: speaking.name,
      said_by: speaking.said_by,
      called,
      order: Default::default(),
      floor: talk_floor::Floor::new(asked.tells_sounded),
    },
  );

  if let Some(emptied) = emptied {
    talk_lane::dropped(&receiver, emptied);
  }

  // Before the talk's name is answered, so its first part already finds the lane that takes it.
  talk_lane::opened(&receiver, room, &supervisor, asked.since, speaking.sender_id).await;

  answered(json!({ "talk": talk, "voices": voices, "names": names }))
}

async fn known_voices(receiver: &Receiver, account: i64) -> Result<Vec<Value>, Refusal> {
  let mut known = vec![];

  for key in voices::keys_of(receiver, account).await.map_err(store)? {
    let name = voices::named(receiver, &key).await.unwrap_or_else(|| key.clone());

    known.push(json!({ "key": key, "name": name }));
  }

  Ok(known)
}

async fn called_by(receiver: &Receiver, agent: &str) -> Vec<String> {
  match agents::registered(receiver, agent).await {
    Ok(designated) => designated.map(|designated| designated.call_names).unwrap_or_default(),
    Err(why) => {
      eprintln!("what {agent} is called by could not be read, so its talk opens without it: {why}");
      vec![]
    }
  }
}

// What the agent is called by, then the names of the voices: the hearing keeps the first few. A voice whose person
// has no shown name carries its key for one, which is nothing to hear.
fn heard_names(called: &[String], voices: &[Value]) -> Vec<String> {
  let spoken = voices
    .iter()
    .filter(|voice| voice["name"] != voice["key"])
    .filter_map(|voice| voice["name"].as_str().map(str::to_owned));

  called.iter().cloned().chain(spoken).collect()
}

/// `DELETE /rooms/{roomId}/live-talks`: `account` and `since`, the account's talk switched on then let go.
pub async fn close(State(served): State<Served>, writable: WritableRoom) -> Answered {
  #[derive(Deserialize)]
  struct Over {
    since: i64,
  }

  let asked = read::<Over>(writable.writer.body())?;
  let Some(account) = writable.writer.account() else {
    return Err(refused(StatusCode::BAD_REQUEST, "bad-request", "account and since are required"));
  };

  if served.receiver.live_talks().close(writable.room, asked.since, account) {
    talk_lane::closed(&served.receiver, writable.room);
  }

  answered(json!({}))
}

// Who a live talk in the room is held with: the supervisor whose own room it is, else, in the speaker's own private
// room or a room of the speaker and one supervisor alone, the agent that speaks there.
async fn talked_to(receiver: &Receiver, room: i64, account: i64) -> Result<String, Refusal> {
  let unread = |why: String| refused(StatusCode::BAD_GATEWAY, "upstream-failed", &why);
  let own = crate::private_rooms::default_room_of(receiver, room).await;

  if let Some(supervisor) = own.map_err(|why| unread(why.to_string()))? {
    return Ok(supervisor);
  }

  let privacy = accounts::privacy(receiver, room).await.map_err(|why| unread(why.to_string()))?;

  let alone = match privacy {
    Privacy::Of(owner) => owner == account,
    Privacy::Sealed => false,
    Privacy::Shared => sole_person(receiver, room, account).await.map_err(|why| unread(why.detail))?,
  };

  if !alone {
    return Err(refused(
      StatusCode::FORBIDDEN,
      "not-own-room",
      "A live talk is held in a supervisor's own room, the speaker's private room or their one-to-one",
    ));
  }

  agents::voice_of(receiver, room, Asked::Wake)
    .await
    .map_err(|why| unread(why.to_string()))
}

// Whether a shared room is the account's one-to-one with a supervisor.
async fn sole_person(receiver: &Receiver, room: i64, account: i64) -> Result<bool, Fault> {
  Ok(
    accounts::person_and_supervisor(receiver, room, Privacy::Shared).await?
      && accounts::members(receiver.db(), room)
        .await?
        .iter()
        .any(|member| member.account == account),
  )
}

// What was heard, cut at whatever is no letter or digit.
fn words(text: &str) -> Vec<String> {
  text
    .to_lowercase()
    .split(|c: char| !c.is_alphanumeric())
    .filter(|word| !word.is_empty())
    .map(str::to_owned)
    .collect()
}

// Whether every word of what was heard is one of the passing words; with no passing words nothing passes.
fn only_passing(text: &str, passing: &[String]) -> bool {
  let passing: HashSet<String> = passing.iter().flat_map(|entry| words(entry)).collect();

  !passing.is_empty() && words(text).iter().all(|word| passing.contains(word))
}

// Whether what was heard is one of the names the agent is called by and nothing else.
fn only_called(text: &str, called: &[String]) -> bool {
  let said = words(text);

  !said.is_empty() && called.iter().any(|name| words(name) == said)
}

// When what the hearing told of happened: `ago` before it told it, which the caller held `lag` before this call.
fn heard_at(received: i64, lag: Option<i64>, ago: Option<u64>) -> i64 {
  let ago = i64::try_from(ago.unwrap_or_default()).unwrap_or(i64::MAX);

  received.saturating_sub(lag.unwrap_or_default().max(0)).saturating_sub(ago)
}

// A sound as the voice engine's hearing stream tells it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sounded {
  sounds: Vec<live::Label>,
  // How long before the event it began and was last heard.
  #[serde(default)]
  began_ms: Option<u64>,
  #[serde(default)]
  quiet_ms: Option<u64>,
}

// A part as the voice engine's hearing stream tells it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Heard {
  text: String,
  // Where its sound begins and ends, as sample numbers of the sound of the stream.
  from: u64,
  to: u64,
  #[serde(default)]
  more: bool,
  #[serde(default)]
  speaks_on: Option<bool>,
  // How long before the event its speaker began and stopped it.
  #[serde(default)]
  began_ms: Option<u64>,
  #[serde(default)]
  quiet_ms: Option<u64>,
  #[serde(default)]
  after_ms: Option<u64>,
  #[serde(default)]
  timings: Value,
  #[serde(default)]
  speaker: Option<Speaker>,
}

fn written<T: serde::de::DeserializeOwned>(field: &str, text: &str) -> Result<T, Refusal> {
  serde_json::from_str(text)
    .map_err(|why| refused(StatusCode::BAD_REQUEST, "bad-request", &format!("{field}: {why}")))
}

/// `POST /rooms/{roomId}/live-parts`: a form of `talk`, `part`, `passing?`, `cut?` and the part's sound, answered
/// with `messageId` once the part is in the room and handed to its agents, with `speaker`, the name of the
/// voice recognised, or `unknown`, the number of an unrecognised one, and with `withdrawn`, the lines it took back.
pub async fn part(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let received = now_ms();
  let room = writable.room;
  let receiver: Receiver = (*served.receiver).clone();
  let (mut form, talk) = posted(&receiver, writable).await?;
  let bad = |why: &str| refused(StatusCode::BAD_REQUEST, "bad-request", why);
  let heard: Heard = written("part", form.part.as_deref().ok_or_else(|| bad("part is required"))?)?;
  let cut = form.cut.as_deref().map(|cut| written::<live::Cut>("cut", cut)).transpose()?;
  let file = audio_of(&mut form).ok_or_else(|| bad("a live part carries one sound file"))?;

  let began = heard_at(received, form.lag, heard.began_ms);
  let ended = heard_at(received, form.lag, heard.quiet_ms);

  if heard.text.trim().is_empty() || only_passing(&heard.text, &form.passing) {
    talk.floor.heard(ended);

    return answered(json!({ "messageId": null, "speaker": null, "unknown": null, "withdrawn": [] }));
  }

  // Its own task, so a caller that lets go never leaves a part kept and not handed on.
  let name = form.talk.unwrap_or_default();
  let taken = tokio::spawn(taken(receiver, name, talk, heard, (began, ended), cut, file));
  let labelled = taken.await.map_err(|why| store(Fault::new(why.to_string())))?.map_err(|why| {
    eprintln!("chat {room}: a live part was not kept: {why}");
    refused(StatusCode::INTERNAL_SERVER_ERROR, "unkept", "The part was not kept")
  })?;

  answered(json!({
    "messageId": labelled.message,
    "speaker": labelled.speaker,
    "unknown": labelled.unknown,
    "withdrawn": labelled.withdrawn.iter().map(|line| json!({ "messageId": line })).collect::<Vec<_>>(),
  }))
}

// The form posted to a talk held in the room, with the talk it names.
async fn posted(
  receiver: &Receiver,
  writable: WritableRoom,
) -> Result<(FilesForm, Arc<live::Talk>), Refusal> {
  let room = writable.room;
  let mut writer = writable.writer;
  let form = files_form(writer.form().await?, receiver.data_root()).await?;
  let talk = held(receiver, room, form.talk.as_deref().unwrap_or_default())?;

  writer.for_account(Some(talk.account))?.room(receiver, room).await?;
  sendable(receiver, room, &form).await?;

  Ok((form, talk))
}

fn audio_of(form: &mut FilesForm) -> Option<Incoming> {
  form
    .take_files()
    .pop()
    .filter(|file| file.mime().trim().to_ascii_lowercase().starts_with("audio/"))
}

/// `POST /rooms/{roomId}/live-sounds`: a form of `talk`, `sound` and the sound itself, answered with `messageId` once
/// it is in the room. It wakes the room's agents only shortly after a part of the talk.
pub async fn sound(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let received = now_ms();
  let room = writable.room;
  let receiver: Receiver = (*served.receiver).clone();
  let (mut form, talk) = posted(&receiver, writable).await?;
  let bad = |why: &str| refused(StatusCode::BAD_REQUEST, "bad-request", why);
  let sounded: Sounded = written("sound", form.sound.as_deref().ok_or_else(|| bad("sound is required"))?)?;

  if sounded.sounds.is_empty() {
    return Err(bad("a live sound carries its labels"));
  }

  let file = audio_of(&mut form).ok_or_else(|| bad("a live sound carries one sound file"))?;

  // Its own task, so a caller that lets go never leaves a sound kept and not handed on.
  let name = form.talk.unwrap_or_default();
  let began = heard_at(received, form.lag, sounded.began_ms);
  let ended = heard_at(received, form.lag, sounded.quiet_ms);
  // A sound is no speech, so what was heard up to its end brings no words.
  talk.floor.heard(ended);

  let taken = tokio::spawn(heard(receiver, name, talk, sounded.sounds, (began, ended), file));
  let message = taken.await.map_err(|why| store(Fault::new(why.to_string())))?.map_err(|why| {
    eprintln!("chat {room}: a live sound was not kept: {why}");
    refused(StatusCode::INTERNAL_SERVER_ERROR, "unkept", "The sound was not kept")
  })?;

  answered(json!({ "messageId": message }))
}

// The sound kept in the room, in order with the talk's parts, and handed to the room's agents where it wakes them.
// It is carried to none of the room's other providers.
async fn heard(
  receiver: Receiver,
  name: String,
  talk: Arc<live::Talk>,
  sounds: Vec<live::Label>,
  (began, ended): (i64, i64),
  file: Incoming,
) -> Result<i64, String> {
  let _ordered = talk.order.lock().await;
  let room = talk.room;
  let said = live::last_said(receiver.db(), room, &name).await.map_err(|why| why.detail)?;
  let noise = live::Noise {
    talk: name,
    sounds,
    // One over before the speaker stopped, only told of since, is no answer to what was said.
    woke: said.is_some_and(|at| ended >= at && began - at <= CHAT_ROUND.live_lane.sound_wake_ms),
  };
  let text = fill_marks(&CHAT_ROUND.shape.sound, &[("names", &noise.names().join(", "))]);
  let message = Inbound {
    text,
    ..spoken_in(&receiver, &talk, began).await?
  };
  let (kept, context) = recorded(&receiver, message, &file).await?;
  let message = kept.message_id;

  live::keep_sound(receiver.db(), room, message, &noise).await.map_err(|why| why.detail)?;
  receiver.news().publish(&crate::events::message_changed(room, message));

  if noise.woke
    && let Err(why) = woken(&receiver, &kept, &context).await
  {
    eprintln!("chat {room}: live sound {message} did not wake the room: {why}");
  }

  Ok(message)
}

async fn woken(receiver: &Receiver, kept: &Inbound, context: &Context) -> Result<(), String> {
  let room = receiver.roads().room_facts(kept.chat_id).await?;

  receiver.attachment_woken(kept, context, room).await.map_err(|why| why.to_string())
}

// A message of the talk's speaker under the room's next number, begun at `sent_at`, nothing said in it yet.
async fn spoken_in(receiver: &Receiver, talk: &live::Talk, sent_at: i64) -> Result<Inbound, String> {
  Ok(Inbound {
    chat_id: talk.room,
    message_id: record::next_number(receiver.db(), talk.room).await.map_err(|why| why.detail)?,
    sender_id: Some(talk.sender_id),
    sender_name: talk.name.clone(),
    sent_at,
    text: String::new(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via: Road::Record.key().to_owned(),
    mode: None,
    via_reader: None,
    agents_own: None,
    reader_account: None,
    album: None,
  })
}

// The message kept in the room with its one recording, waking nobody.
async fn recorded(
  receiver: &Receiver,
  message: Inbound,
  file: &Incoming,
) -> Result<(Inbound, Context), String> {
  let context = Context {
    carries_file: true,
    ..Context::default()
  };
  let facts = receiver.roads().room_facts(message.chat_id).await?;
  let kept = receiver
    .attachment_kept(&message, &context, facts, std::slice::from_ref(file))
    .await
    .map_err(|why| why.to_string())?
    .ok_or("the room keeps no such message")?;

  Ok((kept, context))
}

// A kept part and who it was labelled as said by.
struct Labelled {
  message: i64,
  speaker: Option<String>,
  unknown: Option<i64>,
  withdrawn: Vec<i64>,
}

// The part kept and handed to the room's agents, the talk's parts one at a time, and the one line it leaves in the
// log.
struct HeardOut<'a>(&'a live::Talk, i64);

impl Drop for HeardOut<'_> {
  fn drop(&mut self) {
    self.0.floor.heard(self.1);
  }
}

async fn taken(
  receiver: Receiver,
  name: String,
  talk: Arc<live::Talk>,
  heard: Heard,
  span: (i64, i64),
  cut: Option<live::Cut>,
  file: Incoming,
) -> Result<Labelled, String> {
  let _ordered = talk.order.lock().await;
  // Heard out however this ends, the part handed to the room by then where it is kept at all.
  let _heard = HeardOut(&talk, span.1);
  let spoken_over = cut.as_ref().map(|cut| cut.message_id);
  let file = file.as_kind(ChatFileKind::VoiceNote);
  let started = Instant::now();
  let (kept, context, more) = kept(&receiver, &name, &talk, &heard, span, cut, &file).await?;
  let message = kept.message_id;
  let speaker = heard.speaker.unwrap_or_default();
  let shown = match speaker.key.as_deref() {
    Some(key) => voices::named(&receiver, key).await,
    None => None,
  };
  let unknown = speaker.unknown.filter(|_| shown.is_none());

  if let Err(why) = live::mark_speaker(receiver.db(), talk.room, message, shown.as_deref(), unknown).await {
    eprintln!("chat {}: the voice of a live part was not kept: {}", talk.room, why.detail);
  }

  receiver.news().publish(&crate::events::message_changed(talk.room, message));
  receiver.live_voices().keep(
    talk.room,
    message,
    voices::Spoken {
      talk: name.clone(),
      agent: talk.supervisor.clone(),
      account: talk.account,
      caller: talk.name.clone(),
      speaker: speaker.clone(),
    },
  );

  // Before the room is woken, so its round reads the earlier lines under the name.
  if let Some(key) = speaker.key.as_deref() {
    voices::name_lines(&receiver, talk.room, message, key).await;
  }

  let kept_ms = started.elapsed().as_millis() as i64;
  if let Err(why) = woken(&receiver, &kept, &context).await {
    eprintln!("chat {}: live part {message} did not wake the room: {why}", talk.room);
  }

  talk.floor.came(message, &heard.text);

  let outdated = talk.floor.outdated(spoken_over);

  let withdrawn = if outdated.is_empty() {
    Vec::new()
  } else {
    talk_lane::withdraw(&receiver, &talk, &outdated, message, &heard.text).await
  };

  eprintln!(
    "chat {}: live part {}",
    talk.room,
    json!({
      "messageId": message,
      "hearMs": heard.timings["settledMs"],
      "cardWaitMs": heard.timings["cardWaitMs"],
      "keptMs": kept_ms,
      "wokenMs": started.elapsed().as_millis() as i64 - kept_ms,
      "more": more,
    })
  );

  let carrying = receiver.clone();
  let said_by = talk.said_by.clone();

  tokio::spawn(async move {
    let carried = Carried::Voice {
      audio: file.body(),
      caption: String::new(),
    };

    carried_after_keeping(&carrying, &kept, said_by, carried).await;
  });
  tokio::spawn(async move { voices::learn_recognised(&receiver, &name, &speaker).await });

  Ok(Labelled {
    message,
    speaker: shown,
    unknown,
    withdrawn,
  })
}

// The part kept as the person's voice message with its words on it, waking nobody, with the sounds heard before it.
async fn kept(
  receiver: &Receiver,
  name: &str,
  talk: &live::Talk,
  heard: &Heard,
  (began, ended): (i64, i64),
  cut: Option<live::Cut>,
  file: &Incoming,
) -> Result<(Inbound, Context, bool), String> {
  let room = talk.room;
  let message = Inbound {
    text: ROADS.marks.voice.clone(),
    transcript: Some(heard.text.trim().to_owned()),
    voice_seconds: Some(heard.to.saturating_sub(heard.from) as f64 / SAMPLE_RATE),
    voice_state: Some("heard".to_owned()),
    ..spoken_in(receiver, talk, began).await?
  };
  let (kept, context) = recorded(receiver, message, file).await?;
  // A call by name and then quiet is the whole of what is to be answered, whatever it sounded like.
  let called = heard.speaks_on == Some(false) && only_called(&heard.text, &talk.called);
  let part = live::Part {
    after_ms: heard.after_ms,
    more: heard.more && !called,
    cut,
    settled: heard.speaker.as_ref().is_none_or(|speaker| speaker.settled),
    talk: name.to_owned(),
    ended_at: Some(ended),
    quiet_ms: heard.quiet_ms.and_then(|quiet| i64::try_from(quiet).ok()),
    hear_ms: heard.timings["settledMs"].as_i64(),
    rested: false,
    sounds: live::held_sounds(receiver.db(), room, Some(name)).await.map_err(|why| why.detail)?,
  };

  live::keep_part(receiver.db(), room, kept.message_id, &part)
    .await
    .map_err(|why| why.detail)?;

  Ok((kept, context, part.more))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rested {
  talk: String,
  message_id: i64,
}

/// `POST /rooms/{roomId}/live-rests`: `talk` and `messageId`, a part told with more to come after which nobody has
/// spoken. Answered with `woke`, whether the talk's session was told to answer it.
pub async fn rest(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let asked = read::<Rested>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let room = writable.room;
  let talk = held(&receiver, room, &asked.talk)?;
  let writer = writable.writer;

  writer.for_account(Some(talk.account))?.room(&receiver, room).await?;

  let _ordered = talk.order.lock().await;
  let woke = talk_lane::rested(&receiver, room, &talk.supervisor, &asked.talk, asked.message_id)
    .await
    .map_err(store)?;

  answered(json!({ "woke": woke }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sounding {
  talk: String,
  // How long before this call the line began to sound.
  #[serde(default)]
  ago_ms: Option<u64>,
  // How long the listener held its first sound before playing it.
  #[serde(default)]
  play_ms: Option<u64>,
}

// What is kept of a line heard sounding.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Aloud {
  spoke_at: i64,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  answers: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  stages: Option<talk_times::Stages>,
}

/// `PUT /rooms/{roomId}/live-lines/{messageId}/sounded`: `talk`, `agoMs?` and `playMs?`, a line of the talk's agent
/// as it was heard. The line is timed by that moment from here on; answered with `sentAt` and, for the first line
/// that answers a part, `stages`.
pub async fn sounded(
  State(served): State<Served>,
  Path((_, message)): Path<(i64, i64)>,
  writable: WritableRoom,
) -> Answered {
  let received = now_ms();
  let asked = read::<Sounding>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let room = writable.room;
  let talk = held(&receiver, room, &asked.talk)?;
  let writer = writable.writer;

  writer.for_account(Some(talk.account))?.room(&receiver, room).await?;

  let no_line = || refused(StatusCode::NOT_FOUND, "no-line", "The talk's agent said no such line lately");
  let ordered = talk.order.lock().await;
  let line = live::said_line(receiver.db(), room, message, &talk.supervisor)
    .await
    .map_err(store)?
    .ok_or_else(no_line)?;

  if let Some(kept) = line.kept {
    let kept: Aloud = serde_json::from_str(&kept).map_err(|why| store(Fault::new(why.to_string())))?;

    return answered(json!({ "messageId": message, "sentAt": line.sent_at, "stages": kept.stages }));
  }

  if received - line.sent_at > CHAT_ROUND.live_lane.sounded_within_ms {
    return Err(no_line());
  }

  talk.floor.sounded(message);
  drop(ordered);

  let ago = i64::try_from(asked.ago_ms.unwrap_or_default()).unwrap_or(i64::MAX);
  let at = received.saturating_sub(ago).max(line.sent_at);
  let play = asked.play_ms.and_then(|play| i64::try_from(play).ok());
  let sounding = talk_times::Sounding {
    chat_id: room,
    talk: &asked.talk,
    message_id: message,
    spoke: line.sent_at,
    sounded: at,
    play_ms: play,
  };
  let (answers, stages) = talk_times::of(&receiver, sounding).await.map_err(store)?;
  let kept = Aloud {
    spoke_at: line.sent_at,
    answers,
    stages,
  };

  live::keep_said(receiver.db(), room, message, at, &kept).await.map_err(store)?;
  receiver.news().publish(&crate::events::message_changed(room, message));

  answered(json!({ "messageId": message, "sentAt": at, "stages": kept.stages }))
}

// The talk held in the room under the name.
fn held(receiver: &Receiver, room: i64, name: &str) -> Result<Arc<live::Talk>, Refusal> {
  receiver.live_talks().named(name).filter(|talk| talk.room == room).ok_or_else(|| {
    refused(StatusCode::NOT_FOUND, "no-talk", "No live talk of that name is held in this room")
  })
}

#[derive(Deserialize)]
struct Hearing {
  talk: String,
  on: bool,
  // How long before this call the speech began.
  #[serde(default, rename = "agoMs")]
  ago_ms: Option<u64>,
}

/// `PUT /rooms/{roomId}/live-hearing`: `talk`, `on` and `agoMs?`, whether words are being heard that are yet to be told as a
/// part. A send of the talk's agent into the room waits for them.
pub async fn hearing(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let received = now_ms();
  let asked = read::<Hearing>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let room = writable.room;
  let talk = held(&receiver, room, &asked.talk)?;
  let writer = writable.writer;

  writer.for_account(Some(talk.account))?.room(&receiver, room).await?;

  match asked.on {
    true => talk.floor.hearing(heard_at(received, None, asked.ago_ms)),
    false => talk.floor.unheard(),
  }

  answered(json!({}))
}

#[derive(Deserialize)]
struct Claim {
  asker: Asker,
  #[serde(default)]
  name: Option<String>,
}

/// `PUT /rooms/{roomId}/live-parts/{messageId}/claim`: the asking agent's round saying the part's speaker claimed
/// the voice, with the name they gave where it is not the account's own.
pub async fn claim(
  State(served): State<Served>,
  Path((_, message)): Path<(i64, i64)>,
  writable: WritableRoom,
) -> Answered {
  let asked = read::<Claim>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let agent = asked
    .asker
    .agent_name
    .as_deref()
    .filter(|_| handed::own_round(&receiver, &asked.asker))
    .ok_or_else(|| {
      refused(
        StatusCode::FORBIDDEN,
        "not-own-round",
        "A voice is claimed by a supervisor's own working round",
      )
    })?;
  let claimed = voices::claim(&receiver, writable.room, message, agent.trim(), asked.name.as_deref()).await;

  claimed.map_err(|why| match why {
    voices::Unclaimed::NoPart => {
      refused(StatusCode::NOT_FOUND, "no-part", "No part of a live talk is held under that message")
    }
    voices::Unclaimed::NotTheirs => {
      refused(StatusCode::FORBIDDEN, "not-their-part", "The part was said to another supervisor")
    }
    voices::Unclaimed::Unjudged => {
      refused(StatusCode::CONFLICT, "unjudged", "The part's voice was not judged, so nothing is saved")
    }
    voices::Unclaimed::NotSaved(why) => refused(StatusCode::CONFLICT, "not-saved", &why),
  })?;

  answered(json!({}))
}

#[derive(Deserialize)]
struct Report {
  asker: Asker,
  kind: TalkReportKind,
  content: String,
}

/// `POST /rooms/{roomId}/talk-reports`: what a live talk's own session hands the supervisor's working session, sent
/// at once with what has gathered of the talk.
pub async fn talk_report(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let asked = read::<Report>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let room = writable.room;
  let not_talking = || {
    refused(
      StatusCode::FORBIDDEN,
      "not-talk-session",
      "Only a live talk's own session hands words over",
    )
  };
  let agent = asked.asker.agent_name.as_deref().map(str::trim).ok_or_else(not_talking)?;
  let talks = asked
    .asker
    .session
    .as_deref()
    .and_then(|session| Lane::of_session(agent, session))
    .is_some_and(|lane| lane.live_room() == Some(room));

  if !talks || !handed::own_round(&receiver, &asked.asker) {
    return Err(not_talking());
  }

  let (_, setup) = receiver
    .talk_lanes()
    .standing_in(room)
    .filter(|(held, _)| held == agent)
    .ok_or_else(not_talking)?;

  if !setup.exchange {
    return Err(refused(
      StatusCode::CONFLICT,
      "exchange-off",
      "The exchange with the working session is off, so nothing is passed to it",
    ));
  }

  let content = asked.content.trim();

  if content.is_empty() {
    return Err(refused(StatusCode::BAD_REQUEST, "bad-request", "What is handed over holds no words"));
  }

  let sending = Sending::Now(HandedOver {
    kind: asked.kind.word(),
    content,
  });

  talk_report::report(&receiver, room, agent, sending).await.map_err(store)?;

  answered(json!({}))
}
