//! A live voice talk's turns (docs/api.md, 「The live talk」): one recording heard, kept as the person's voice message
//! and answered aloud by the supervisor's live talk as a stream of server-sent events, and the answer cut down to
//! what was heard of it.

use std::collections::HashSet;
use std::convert::Infallible;
use std::time::Instant;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use bmo_chat_client::ChatFileKind;
use futures_util::StreamExt;
use receiver_ports::agency::LiveEvent;
use receiver_ports::http::PortFailure;
use receiver_ports::voice::{Service, Speaker};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::accounts::speaker;
use super::say::{Speaking, carried_after_keeping, files_form, sendable};
use super::writable::WritableRoom;
use super::{Answered, Refusal, Served, answered, read, refused, store};
use crate::Fault;
use crate::accounts::{self, Privacy};
use crate::chat::{live, voices};
use crate::listings::Asked;
use crate::now_ms;
use crate::receiver::files::Handed;
use crate::receiver::incoming::Incoming;
use crate::receiver::wake::agents;
use crate::receiver::{Context, Inbound, Receiver};
use crate::roads::providers::Carried;
use crate::roads::{Road, record};
use receiver_policy::roads::ROADS;

// What a turn tells its caller: an event's name and data.
type Told = mpsc::Sender<(&'static str, Value)>;

/// `POST /rooms/{roomId}/live-turns`: a form of `account`, `name`, `since`, `language?`, `passing?`, `hearing?` and
/// one recording, answered with the events `heard`, `words`, `handed`, then `ended` or `failed`.
pub async fn turn(State(served): State<Served>, writable: WritableRoom) -> Result<Response, Refusal> {
  let room = writable.room;
  let receiver: Receiver = (*served.receiver).clone();
  let mut writer = writable.writer;
  let mut form = files_form(writer.form().await?, receiver.data_root()).await?;
  let bad = |why: &str| refused(StatusCode::BAD_REQUEST, "bad-request", why);
  let name = form.name.as_deref().map(str::trim).filter(|name| !name.is_empty());
  let (Some(account), Some(name), Some(since)) = (form.account, name.map(str::to_owned), form.since) else {
    return Err(bad("account, name and since are required"));
  };

  writer.for_account(Some(account))?.room(&receiver, room).await?;
  sendable(&receiver, room, &form).await?;

  let supervisor = talked_to(&receiver, room, account).await?;
  let file = match (form.take_files().pop(), form.account) {
    (Some(file), _) if file.mime().trim().to_ascii_lowercase().starts_with("audio/") => file,
    _ => return Err(bad("a live turn carries one sound file")),
  };
  let speaking = speaker(&receiver, account, &name).await?;
  let language = form.language.take().unwrap_or_else(|| receiver.deployment().language.clone());
  let (tell, told) = mpsc::channel(32);
  let turn = Utterance {
    receiver,
    room,
    supervisor,
    since,
    account,
    speaking,
    language,
    passing: std::mem::take(&mut form.passing),
    service: form.hearing.map(|id| Service { id, account }),
  };

  tokio::spawn(turn.run(file.as_kind(ChatFileKind::VoiceNote), tell));

  let frames = futures_util::stream::unfold(told, |mut told| async move {
    let (name, data) = told.recv().await?;

    Some((Ok::<_, Infallible>(Event::default().event(name).data(data.to_string())), told))
  });

  Ok(Sse::new(frames).keep_alive(KeepAlive::default()).into_response())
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

// Whether every word of what was heard is one of the passing words, each side cut at whatever is no letter or
// digit; with no passing words nothing passes.
fn only_passing(text: &str, passing: &[String]) -> bool {
  let words = |text: &str| -> Vec<String> {
    text
      .to_lowercase()
      .split(|c: char| !c.is_alphanumeric())
      .filter(|word| !word.is_empty())
      .map(str::to_owned)
      .collect()
  };
  let passing: HashSet<String> = passing.iter().flat_map(|entry| words(entry)).collect();

  !passing.is_empty() && words(text).iter().all(|word| passing.contains(word))
}

struct Utterance {
  receiver: Receiver,
  room: i64,
  supervisor: String,
  since: i64,
  // The account that sent the recording.
  account: i64,
  speaking: Speaking,
  language: String,
  passing: Vec<String>,
  // The registered speech service the recording is heard by.
  service: Option<Service>,
}

// What the live talk answered before it ended or its caller let go.
#[derive(Default)]
struct Answer {
  words: String,
  first_word_ms: Option<i64>,
  handed: bool,
  // Whether the answer came to its end, which alone says what was passed or claimed.
  ended: bool,
  passed: bool,
  claimed: Option<Option<String>>,
  // The words the speaker corrected, each as heard and as meant.
  misheard: Vec<(String, String)>,
  failed: Option<String>,
}

impl Answer {
  // An answer that neither ended nor failed was let go by its caller.
  fn outcome(&self) -> String {
    match &self.failed {
      Some(code) => format!("failed {code}"),
      None if !self.ended => "cut by the caller".to_owned(),
      None if self.passed => "passed".to_owned(),
      None if self.claimed.is_some() => "claimed".to_owned(),
      None if self.handed => "handed".to_owned(),
      None => "answered".to_owned(),
    }
  }
}

impl Utterance {
  // The turn to its end, and the one line it leaves in the log.
  async fn run(self, file: Incoming, tell: Told) {
    let mut line = json!({});

    line["outcome"] = json!(self.taken(file, tell, &mut line).await);
    eprintln!("chat {}: live turn {line}", self.room);
  }

  // A caller that lets go cuts the answering alone: what was said stays in the room, and what was handed on is handed
  // on. What the turn came to is answered.
  async fn taken(&self, file: Incoming, tell: Told, line: &mut Value) -> String {
    let started = Instant::now();
    let heard = match self.receiver.units().voice.clone() {
      Some(voice) => match file.bytes().await {
        Ok(wav) => voice
          .hear(wav, Some(&self.language), Some(&self.talk()), self.service)
          .await
          .map_err(|why| (why.to_string(), why.code().map(str::to_owned))),
        Err(why) => Err((why.to_string(), None)),
      },
      None => Err(("no voice engine is configured".to_owned(), None)),
    };
    let heard = match heard {
      Ok(heard) => heard,
      Err((why, reason)) => {
        eprintln!("chat {}: a live turn was not heard: {why}", self.room);
        let _ = tell.send(("failed", json!({ "code": "unheard", "reason": reason }))).await;

        return "failed unheard".to_owned();
      }
    };
    let text = heard.text.trim().to_owned();
    let hear_ms = started.elapsed().as_millis() as i64;

    line["hearMs"] = json!(hear_ms);
    line["device"] = heard.timings["device"].clone();
    line["nodeMs"] = heard.timings["nodeMs"].clone();

    if let Some(speaker) = &heard.speaker {
      line["speaker"] = json!({
        "key": speaker.key,
        "unknown": speaker.unknown,
        "score": speaker.score,
        "voices": speaker.voices,
      });
    }

    if text.is_empty() || only_passing(&text, &self.passing) {
      let _ = tell
        .send(("heard", json!({ "messageId": null, "text": text, "hearMs": hear_ms })))
        .await;
      let _ = tell.send(("ended", json!({ "answerId": null, "firstWordMs": null }))).await;

      return "no words".to_owned();
    }

    let (kept, context) = match self.kept(&file, &text, heard.seconds).await {
      Ok(kept) => kept,
      Err(why) => {
        eprintln!("chat {}: what was said in a live turn was not kept: {why}", self.room);
        let _ = tell.send(("failed", json!({ "code": "unkept" }))).await;

        return "failed unkept".to_owned();
      }
    };

    line["messageId"] = json!(kept.message_id);

    let named = self.shown(heard.speaker.as_ref()).await;

    if let Some(name) = named.as_deref() {
      let marked = live::mark_speaker(self.receiver.db(), self.room, kept.message_id, name);

      if let Err(why) = marked.await {
        eprintln!("chat {}: the voice of a live turn was not kept: {}", self.room, why.detail);
      }
    }

    let turn = self.receiver.live_turns().open(self.room, kept.message_id, &self.supervisor);
    let _ = tell
      .send((
        "heard",
        json!({
          "messageId": kept.message_id,
          "text": text,
          "hearMs": hear_ms,
          "heardSpeaker": named,
          "heardUnknown": null,
        }),
      ))
      .await;
    let carried = Carried::Voice {
      audio: file.body(),
      caption: String::new(),
    };
    let ((), answer) = tokio::join!(
      carried_after_keeping(&self.receiver, &kept, self.speaking.said_by.clone(), carried),
      self.answered(&kept, text, &tell),
    );
    let written = turn.lock().await.written(&self.receiver, &answer.words).await;
    let answer_id = written.unwrap_or_else(|why| {
      eprintln!("chat {}: {}", self.room, why.detail);
      None
    });

    let hand_on = !answer.passed && (answer.handed || answer.failed.is_some());
    // Only what the agent took as said to it feeds a voice: never side talk, nor a turn it did not judge.
    let said_to_it = answer.ended
      && !answer.passed
      && (!answer.words.trim().is_empty() || answer.handed || answer.claimed.is_some());
    // A correction rewrites every later hearing, so another person's recognised voice teaches none.
    let own_or_unknown = heard
      .speaker
      .as_ref()
      .and_then(|speaker| speaker.key.as_deref())
      .is_none_or(|key| key == self.account.to_string());
    let corrects = answer.ended && !answer.passed && own_or_unknown;
    let outcome = answer.outcome();
    let last = match answer.failed {
      Some(code) => ("failed", json!({ "code": code })),
      None => ("ended", json!({ "answerId": answer_id, "firstWordMs": answer.first_word_ms })),
    };
    let _ = tell.send(last).await;

    if corrects && !answer.misheard.is_empty() {
      line["corrected"] = json!(self.corrected(&answer.misheard).await);
    }

    if !answer.passed {
      self.woken(&kept, &context, hand_on).await;
    }

    if let Some(speaker) = heard.speaker.as_ref().filter(|_| said_to_it) {
      let said = voices::Said {
        talk: &self.talk(),
        agent: &self.supervisor,
        account: self.account,
        caller: &self.speaking.name,
        speaker,
        claim: answer.claimed.as_ref().map(Option::as_deref),
      };

      voices::heard(&self.receiver, said).await;
    }

    outcome
  }

  // Each correction recorded with the voice engine, answered with how many it took.
  async fn corrected(&self, misheard: &[(String, String)]) -> usize {
    let Some(voice) = self.receiver.units().voice.clone() else {
      return 0;
    };
    let mut taken = 0;

    for (heard, meant) in misheard {
      match voice.correct_hearing(heard, meant).await {
        Ok(()) => taken += 1,
        Err(why) => eprintln!("chat {}: a corrected mishearing was not recorded: {why}", self.room),
      }
    }

    taken
  }

  // What names a talk to the voice engine: the room and the moment the talk began.
  fn talk(&self) -> String {
    format!("{}-{}", self.room, self.since)
  }

  // Who to show as the speaker: the shown name of another account's recognised voice. The sender's own voice and an
  // unrecognised one show nothing.
  async fn shown(&self, speaker: Option<&Speaker>) -> Option<String> {
    let key = speaker?.key.as_deref()?;

    if key == self.account.to_string() {
      return None;
    }

    voices::named(&self.receiver, key).await
  }

  // The recording kept as the person's voice message with what was heard already on it, waking nobody.
  async fn kept(
    &self,
    file: &Incoming,
    text: &str,
    seconds: Option<f64>,
  ) -> Result<(Inbound, Context), String> {
    let receiver = &self.receiver;
    let message = Inbound {
      chat_id: self.room,
      message_id: record::next_number(receiver.db(), self.room).await.map_err(|why| why.detail)?,
      sender_id: Some(self.speaking.sender_id),
      sender_name: self.speaking.name.clone(),
      sent_at: now_ms(),
      text: ROADS.marks.voice.clone(),
      image_path: None,
      image_state: None,
      transcript: Some(text.to_owned()),
      voice_seconds: seconds,
      voice_state: Some("heard".to_owned()),
      reply_to_message_id: None,
      quoted_passage: None,
      via: Road::Record.key().to_owned(),
      mode: None,
      via_reader: None,
      agents_own: None,
      reader_account: None,
      album: None,
    };
    let context = Context {
      carries_file: true,
      ..Context::default()
    };
    let room = receiver.roads().room_facts(self.room).await?;
    let kept = receiver
      .attachment_kept(&message, &context, room, std::slice::from_ref(file))
      .await
      .map_err(|why| why.to_string())?
      .ok_or("the room keeps no such message")?;

    live::mark(receiver.db(), self.room, kept.message_id, live::LIVE)
      .await
      .map_err(|why| why.detail)?;
    receiver.news().publish(&crate::events::message_changed(self.room, kept.message_id));

    Ok((kept, context))
  }

  async fn answered(&self, kept: &Inbound, text: String, tell: &Told) -> Answer {
    let mut answer = Answer::default();

    tokio::select! {
      () = tell.closed() => {}
      () = self.converse(kept, text, tell, &mut answer) => {}
    }

    answer
  }

  async fn converse(&self, kept: &Inbound, text: String, tell: &Told, answer: &mut Answer) {
    let asked = Instant::now();
    let ask = match live::ask(&self.receiver, &self.supervisor, self.since, kept, text).await {
      Ok(ask) => ask,
      Err(why) => {
        eprintln!("chat {}: a live turn's lines were not read: {}", self.room, why.detail);
        answer.failed = Some("unread".to_owned());

        return;
      }
    };
    let mut events = match self.receiver.units().agency.live_answer(&self.supervisor, &ask).await {
      Ok(events) => events,
      Err(why) => {
        eprintln!("chat {}: the live talk was not asked: {why}", self.room);
        answer.failed = Some(match why {
          PortFailure::Answered {
            answer: Some(said), ..
          } => said.code,
          _ => "unreachable".to_owned(),
        });

        return;
      }
    };

    while let Some(event) = events.next().await {
      match event {
        LiveEvent::Words(words) => {
          answer.first_word_ms.get_or_insert_with(|| asked.elapsed().as_millis() as i64);
          answer.words.push_str(&words);
          let _ = tell.send(("words", json!({ "text": words }))).await;
        }
        LiveEvent::Handed(request) => {
          answer.handed = true;
          let _ = tell.send(("handed", json!({ "request": request }))).await;
        }
        LiveEvent::Passed => answer.passed = true,
        LiveEvent::Claimed(name) => answer.claimed = Some(name),
        LiveEvent::Misheard { heard, meant } => answer.misheard.push((heard, meant)),
        LiveEvent::Ended => {
          answer.ended = true;

          return;
        }
        LiveEvent::Failed(code) => {
          answer.failed = Some(code);

          return;
        }
      }
    }

    answer.failed = Some("cut".to_owned());
  }

  // What was said told to the room's agents, once the live answer stands before them; marked handed first where the
  // live answer gave it on or could not answer it.
  async fn woken(&self, kept: &Inbound, context: &Context, handed_on: bool) {
    let receiver = &self.receiver;
    let handed = async {
      if handed_on {
        live::mark(receiver.db(), self.room, kept.message_id, live::LIVE_HANDED)
          .await
          .map_err(|why| why.detail)?;
      }

      let room = receiver.roads().room_facts(self.room).await?;

      receiver.attachment_woken(kept, context, room).await.map_err(|why| why.to_string())
    };

    if let Err(why) = handed.await {
      eprintln!("chat {}: live turn {} did not wake the room: {why}", self.room, kept.message_id);
    }
  }
}

#[derive(Deserialize)]
struct Said {
  #[serde(default)]
  text: String,
}

/// `PUT /rooms/{roomId}/live-turns/{messageId}/said`: the turn's answer as far as it was heard.
pub async fn said(
  State(served): State<Served>,
  Path((_, message)): Path<(i64, i64)>,
  writable: WritableRoom,
) -> Answered {
  let room = writable.room;
  let asked = read::<Said>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let turn = receiver
    .live_turns()
    .of(room, message)
    .ok_or_else(|| refused(StatusCode::NOT_FOUND, "no-turn", "No live turn stands under that message"))?;
  let answer = turn.lock().await.heard(&receiver, &asked.text).await.map_err(store)?;

  answered(json!({ "answerId": answer }))
}
