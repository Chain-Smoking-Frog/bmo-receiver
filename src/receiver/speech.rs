//! The lines the receiver says itself in a room (docs/receiver.md, 「Where it stands」): a shut room's, and any line
//! said straight to the owner. Each goes where a line nobody asked for goes in its room — the room's record where a
//! road reaching the room shows it, the room's own road elsewhere — its words handed to the room's chat service as
//! they stand, for its dialect to carry. Nothing
//! is said in a read-only room (docs/receiver.md, 「A read-only room」).

use std::sync::Arc;

use bmo_chat_client::{ChatSend, ChatSendRequest, ChatSent, ChatVoice, ClientFailure, ErrorCode};
use receiver_codes::FixedLine;
use receiver_policy::fill_marks;
use receiver_policy::fixed_lines::FIXED_LINES;
use receiver_ports::web::Render;
use sea_orm::DatabaseConnection;
use serde_json::{Map, Value, json};

use super::chain::Barred;
use super::default_answerer::DefaultAnswerer;
use super::{Deployment, News, Units, resends};
use crate::Fault;
use crate::chat::reply::{Voiceless, voiceless};
use crate::chat::shape::zoned_clock;
use crate::data_root::DataRoot;
use crate::roads::providers::{self, Carried, Delivery, Outcome, SaidBy};
use crate::roads::{Road, added, record};

/// Why a line was not said.
#[derive(Debug, thiserror::Error)]
pub enum NotSaid {
  #[error("no road holds the room {chat_id}, so nothing was said there")]
  NoRoad { chat_id: i64 },
  #[error("the room {chat_id} is read-only, read in the owner's account alone, so nothing was said there")]
  ReadOnly { chat_id: i64 },
  #[error("the room {chat_id} is archived and locked, so nothing was kept there")]
  Archived { chat_id: i64 },
  #[error("{}", voiceless(.agent, *.chat_id, *.why))]
  Voiceless {
    agent: String,
    chat_id: i64,
    why: Voiceless,
  },
  #[error("nothing was said in the room {chat_id}: {why}")]
  Barred { chat_id: i64, why: Barred },
  #[error("the {road} road is not among the configured chat services")]
  Unlisted { road: String },
  #[error("the {road} road did not carry the line: {why}")]
  Chat { road: String, why: ClientFailure },
  #[error("the {road} road refused the line: {refusal}")]
  Refused {
    road: String,
    code: ErrorCode,
    refusal: String,
  },
  #[error(transparent)]
  Store(#[from] Fault),
}

impl From<String> for NotSaid {
  fn from(why: String) -> Self {
    Self::Store(Fault::new(why))
  }
}

impl NotSaid {
  /// Whether the line may have reached the chat service though the send failed: the request broke after it may
  /// have been read, or the service answered success in a shape the route does not have.
  pub fn may_have_reached(&self) -> bool {
    matches!(
      self,
      NotSaid::Chat {
        why: ClientFailure::Transport { .. } | ClientFailure::Undecodable { .. },
        ..
      }
    )
  }

  /// What the line came to, as saying it again reads it (docs/receiver.md, 「Sending again」).
  pub fn outcome(&self) -> Outcome {
    match self {
      Self::Chat { why, .. } => Outcome::of(why),
      Self::Refused { code, .. } => Outcome::of_code(*code),
      Self::Store(_)
      | Self::Barred {
        why: Barred::Unread(_),
        ..
      } => Outcome::Again,
      Self::Barred {
        why: Barred::Narrowed(_),
        ..
      }
      | Self::NoRoad { .. }
      | Self::ReadOnly { .. }
      | Self::Archived { .. }
      | Self::Voiceless { .. }
      | Self::Unlisted { .. } => Outcome::Refused,
    }
  }
}

/// A line the room's record keeps as an agent's: its room and words, the message it answers, the road it was
/// already sent on with the number that road gave it, the agent whose words it holds, the voice it went out in, and
/// the fixed line it was said from, its code and fields, where it is one. Where `files_follow`, its asker keeps its
/// files after it (`record::Kept`).
#[derive(Clone, Copy)]
pub struct KeptLine<'a> {
  pub chat_id: i64,
  pub text: &'a str,
  pub reply_to: Option<i64>,
  pub sent: Option<(&'a str, Option<i64>)>,
  pub agent: Option<&'a str>,
  pub voice: Option<ChatVoice>,
  pub line: Option<&'a Value>,
  pub files_follow: bool,
}

/// What saying a line stands on: the database a record keeps it in, the deployment it speaks for, the units its
/// words go through, and where a room's screen hears of a line kept.
#[derive(Clone)]
pub struct Speech {
  db: DatabaseConnection,
  deployment: Arc<Deployment>,
  default_answerer: DefaultAnswerer,
  units: Units,
  news: Arc<dyn News>,
  data_root: DataRoot,
  sends: resends::InFlight,
}

impl Speech {
  pub fn new(
    db: DatabaseConnection,
    deployment: Arc<Deployment>,
    default_answerer: DefaultAnswerer,
    units: Units,
    news: Arc<dyn News>,
    data_root: DataRoot,
    sends: resends::InFlight,
  ) -> Self {
    Self {
      db,
      deployment,
      default_answerer,
      units,
      news,
      data_root,
      sends,
    }
  }

  // The same speech over roads reading strictly (`Roads::strictly`).
  pub(super) fn strictly(&self) -> Self {
    let mut strict = self.clone();

    strict.units.roads = self.units.roads.strictly();
    strict
  }

  /// A line in a room, where a line nobody asked for goes there: the number of its first message, where its road
  /// gives one.
  pub async fn say(&self, chat_id: i64, text: &str) -> Result<Option<i64>, NotSaid> {
    self.said_as(chat_id, text, None).await
  }

  /// A fixed line said in a room as `say` says a line, in the rooms' language, and kept as the line it was said from
  /// (docs/voiced-notices.md, 「Lines that stay fixed」); nothing where no sentence can be made of it.
  pub async fn say_line(&self, chat_id: i64, line: &FixedLine) -> Result<Option<i64>, NotSaid> {
    let Some((text, kept)) = self.sentence(line).await else {
      return Ok(None);
    };

    self.said_as(chat_id, &text, Some(&kept)).await
  }

  /// A fixed line kept in the room's record alone, in the rooms' language and as the line it was said from, and
  /// sent to no chat service whatever road the room has (docs/voiced-notices.md, 「Lines that stay fixed」): the
  /// screens reading the room are told, and nothing goes on to its providers. A read-only room keeps it too,
  /// since nothing is sent anywhere; an archived room is locked and keeps nothing, nor does a room no road holds.
  /// The number it was kept as; none where no sentence can be made of it.
  pub async fn keep_line(&self, chat_id: i64, line: &FixedLine) -> Result<Option<i64>, NotSaid> {
    if crate::roads::archived::archived(&self.db, chat_id).await?.is_some() {
      return Err(NotSaid::Archived { chat_id });
    }

    if self.units.roads.unasked(chat_id).await?.is_none() {
      return Err(NotSaid::NoRoad { chat_id });
    }

    let Some((text, kept)) = self.sentence(line).await else {
      return Ok(None);
    };
    // Kept in the road's own voice, under the number the room's road gave it where it gave one, as a line nobody
    // asked for is.
    let default = self.default_answerer.name();
    let numbered = match self.units.roads.room_road(chat_id).await? {
      Some(road) => record::agent_number(&self.db, &road, &default).await?,
      None => None,
    };
    let sender_id = match numbered {
      Some(number) => Some(number),
      None => self.units.roads.identity_in(chat_id).await?,
    };
    let name = self.name_of(&default).await;
    let kept = record::Kept {
      chat_id,
      number: None,
      text: &text,
      reply_to: None,
      via: Road::Record.key(),
      sender_id,
      name: &name,
      // The line is said in the default answerer's voice, and kept as its send: the row says whose it is
      // (docs/messages.md, 「The archive」).
      agent: Some(&default),
      voice: None,
      line: Some(&kept),
      files_follow: false,
    };

    record::keep(&self.db, self.news.as_ref(), &self.people(), kept)
      .await
      .map(Some)
      .map_err(NotSaid::from)
  }

  /// A fixed line's sentence in the rooms' language, and the line it was said from as the record keeps it; none
  /// where no sentence can be made of it.
  pub async fn sentence(&self, line: &FixedLine) -> Option<(String, Value)> {
    let (code, fields) = code_and_fields(line)?;
    let text = self.rendered_code(&code, fields.clone()).await?;

    Some((text, json!({ "code": code, "fields": fields })))
  }

  /// The road a line nobody asked for goes on in a room, or why nothing is said there: a read-only room, an
  /// archived one, or one no road holds.
  pub async fn unasked_road(&self, chat_id: i64) -> Result<Road, NotSaid> {
    if providers::read_only(&self.db, &self.units.roads, chat_id).await? {
      return Err(NotSaid::ReadOnly { chat_id });
    }

    if crate::roads::archived::archived(&self.db, chat_id).await?.is_some() {
      return Err(NotSaid::ReadOnly { chat_id });
    }

    self.units.roads.unasked(chat_id).await?.ok_or(NotSaid::NoRoad { chat_id })
  }

  // A line in a room as `say` says it, kept as the fixed line `line` names where it names one.
  async fn said_as(&self, chat_id: i64, text: &str, line: Option<&Value>) -> Result<Option<i64>, NotSaid> {
    match self.unasked_road(chat_id).await? {
      Road::Record | Road::Federation => self.kept_as(chat_id, text, None, line).await.map(Some),
      Road::Service(key) => self.sent(&key, chat_id, text, line).await,
    }
  }

  /// A room just shut told so, in the one fixed line; nothing where no sentence can be made of it.
  pub async fn denied(&self, chat_id: i64) -> Result<Option<i64>, NotSaid> {
    self.say_line(chat_id, &FixedLine::ChatDenied).await
  }

  /// A fixed line's words in the rooms' language: the policy's sentence for a code the receiver says itself,
  /// else as the web unit's language packs render it, or the policy's plain sentence for it where they cannot;
  /// none where neither can, and the journal says so. A person never reads a line's code or its fields.
  pub async fn rendered(&self, line: &FixedLine) -> Option<String> {
    let (code, fields) = code_and_fields(line)?;

    self.rendered_code(&code, fields).await
  }

  /// A line's words where its code and fields are the caller's, as `rendered` words them.
  pub async fn rendered_code(&self, code: &str, mut fields: Map<String, Value>) -> Option<String> {
    if FIXED_LINES.is_own(code) {
      if let Some(said) = own(&self.deployment.language, code, &fields, crate::now_ms()) {
        return Some(said);
      }

      // The packs write a moment without its time zone, so it is left out of what they are asked for.
      if let Some(until) = fields.get_mut("until") {
        *until = Value::Null;
      }
    }

    let asked = Render {
      code: code.to_owned(),
      fields: fields.clone(),
      language: self.deployment.language.clone(),
    };

    match self.units.web.render(&asked).await {
      Ok(text) if !text.trim().is_empty() => Some(text),
      Ok(_) => self.plain_named(code, fields).await,
      Err(why) => {
        eprintln!("bmo-receiver: the {code} line went unrendered by the web unit: {why}");

        self.plain_named(code, fields).await
      }
    }
  }

  // The policy's plain sentence for a line, the agent it names standing as the label it is shown by, as the web
  // unit's rendering names it.
  async fn plain_named(&self, code: &str, mut fields: Map<String, Value>) -> Option<String> {
    if let Some(Value::String(agent)) = fields.get("agent").cloned() {
      fields.insert("agent".to_owned(), Value::String(self.name_of(&agent).await));
    }

    plain(&self.deployment.language, code, &fields)
  }

  /// The line kept in the room's record as an agent's own, the default answerer's where it names none: filed under
  /// the number the room's road gave the agent where it numbered it, and under who the agent is in the room
  /// otherwise. A line already `sent` on a road
  /// is kept under the number that road gave it, the record's own where it gave none (docs/unified-bmo.md, 「The
  /// cases」), and goes on to the room's other providers but that road (docs/receiver.md, 「A room's chat
  /// providers」).
  pub async fn kept(
    &self,
    chat_id: i64,
    text: &str,
    sent: Option<(&str, Option<i64>)>,
    agent: Option<&str>,
    voice: Option<ChatVoice>,
  ) -> Result<i64, NotSaid> {
    self.kept_replying(chat_id, text, None, sent, agent, voice).await
  }

  /// The line kept as `kept` keeps it, as a reply to the message it is pinned to where it is pinned to one
  /// (docs/wake.md, 「Replies」).
  pub async fn kept_replying(
    &self,
    chat_id: i64,
    text: &str,
    reply_to: Option<i64>,
    sent: Option<(&str, Option<i64>)>,
    agent: Option<&str>,
    voice: Option<ChatVoice>,
  ) -> Result<i64, NotSaid> {
    let said = KeptLine {
      chat_id,
      text,
      reply_to,
      sent,
      agent,
      voice,
      line: None,
      files_follow: false,
    };

    self.kept_carrying(&said, Carried::words(text)).await
  }

  // A line nobody asked for kept in the room's record in the road's own voice, as the fixed line `line` names where
  // it names one.
  async fn kept_as(
    &self,
    chat_id: i64,
    text: &str,
    sent: Option<(&str, Option<i64>)>,
    line: Option<&Value>,
  ) -> Result<i64, NotSaid> {
    let said = KeptLine {
      chat_id,
      text,
      reply_to: None,
      sent,
      agent: None,
      voice: None,
      line,
      files_follow: false,
    };

    self.kept_carrying(&said, Carried::words(text)).await
  }

  /// The line kept as `kept_replying` keeps it, `carried` being what goes on to the room's other providers: the
  /// send itself, where a send that is more than words put it in the room (docs/messages.md, 「What an agent can
  /// send back」).
  pub async fn kept_carrying(&self, said: &KeptLine<'_>, carried: Carried) -> Result<i64, NotSaid> {
    let delivery = self.kept_uncarried(said, carried).await?;

    self.deliver(&delivery).await;

    Ok(delivery.message_id)
  }

  /// The line kept in the room's record and not yet carried on: the delivery that carries it when its asker hands
  /// it to `deliver`.
  pub async fn kept_uncarried(&self, said: &KeptLine<'_>, carried: Carried) -> Result<Delivery, NotSaid> {
    let KeptLine {
      chat_id,
      text,
      reply_to,
      sent,
      agent,
      voice,
      line,
      files_follow,
    } = *said;
    let roads = &self.units.roads;
    // The words are the speaking agent's: under its own number in the room, the room's road's or else the
    // record's, and its own name (docs/receiver.md, 「Identity, and whose account acts」).
    let default = self.default_answerer.name();
    let speaker = agent.unwrap_or(&default);
    // The default answerer is the road's own voice there; the configured agent's words stand under the
    // deployment's sender name, every other agent's under its label.
    let road_voice = speaker == default;
    let mut numbered = match roads.room_road(chat_id).await? {
      Some(road) => record::agent_number(&self.db, &road, speaker).await?,
      None => None,
    };

    if numbered.is_none() && !road_voice {
      numbered = record::agent_number(&self.db, Road::Record.key(), speaker).await?;
    }

    let sender_id = match numbered {
      Some(number) => Some(number),
      None if road_voice => roads.identity_in(chat_id).await?,
      None => None,
    };
    let name = self.name_of(speaker).await;
    // The speaker's name tag, which its words carry where a room's other service sends them in the owner's account.
    let listed = self.units.agency.supervisors().await.ok();
    let prefix = super::wake::agents::prefix_among(listed.as_ref(), speaker);
    let voice = voice.and_then(added::voice_key);
    // The one number the message stands under: the road's, where the road it went out on gave one.
    let (number, via) = match sent {
      Some((road, Some(number))) => (Some(number), road),
      _ => (None, Road::Record.key()),
    };
    let kept = record::Kept {
      chat_id,
      number,
      text,
      reply_to,
      via,
      sender_id,
      name: &name,
      // Every line kept here is the speaking agent's: its own where it names one, the default answerer's
      // where a line nobody asked for names none (docs/messages.md, 「The archive」).
      agent: Some(speaker),
      voice: voice.as_deref(),
      line,
      files_follow,
    };

    let message_id = record::keep(&self.db, self.news.as_ref(), &self.people(), kept).await?;
    let mut standing = vec![Road::Record.key().to_owned()];

    if let Some((road, copy)) = sent {
      providers::stood(&self.db, chat_id, message_id, road, copy).await?;
      standing.push(road.to_owned());
    }

    let delivery = Delivery {
      quoted_passage: None,
      chat_id,
      message_id,
      reply_to,
      // A line no agent said is the room's own.
      said_by: agent.map_or(SaidBy::Room, |agent| SaidBy::Agent {
        account: super::wake::agents::owner_among(listed.as_ref(), agent),
      }),
      prefix: Some(prefix),
      standing,
      barred: vec![],
      carried,
    };

    Ok(delivery)
  }

  /// A kept message carried to its room's chat services. Where it was said on this side, each that did not take it is
  /// kept beside it and the room's screens are told, so whoever wrote it reads why (docs/receiver.md, 「A room's chat
  /// providers」).
  /// A console account's message is kept before it goes, to be sent again where it does not (`resends`), and is
  /// sent to the end though the request that brought it is given up.
  pub async fn deliver(&self, delivery: &Delivery) {
    if !delivery.resendable() {
      self.handed_on(delivery, delivery.said_here()).await;

      return;
    }

    let speech = self.clone();
    let delivery = delivery.clone();
    let going = speech.sends.going();
    let sent = tokio::spawn(async move {
      let _going = going;
      let rest =
        resends::first(&speech.db, &speech.units.roads, speech.news.as_ref(), &speech.data_root, delivery)
          .await;

      speech.handed_on(&rest, true).await;
    });

    if let Err(why) = sent.await {
      eprintln!("bmo-receiver: a message's sends broke off: {why}");
    }
  }

  async fn handed_on(&self, delivery: &Delivery, said_here: bool) {
    let held_back = providers::deliver(&self.db, &self.units.roads, delivery).await;

    if held_back.is_empty() || !said_here {
      return;
    }

    let at = (delivery.chat_id, delivery.message_id);

    match providers::keep_undelivered(&self.db, at, &held_back).await {
      Ok(()) => self.news.publish(&crate::events::message_changed(at.0, at.1)),
      Err(why) => eprintln!("chat {}: why message {} did not go was not kept: {}", at.0, at.1, why.detail),
    }
  }

  /// The name an agent's words stand under in a room's record, whichever way they came to it: the label its own
  /// registration carries, as the console shows it; where it carries none, the deployment's sender name for the
  /// configured agent and its registration name for every other.
  // What the receiver reads a person by, for the picture an agent's kept line puts on its number.
  fn people(&self) -> super::agent_pictures::People<'_> {
    super::agent_pictures::People::new(self.deployment.owner_id, self.units.web.as_ref())
  }

  pub async fn name_of(&self, agent: &str) -> String {
    let listed = self.units.agency.supervisors().await.ok();
    let label = listed
      .and_then(|listed| listed.agents.into_iter().find(|one| one.name == agent))
      .and_then(|registered| registered.label)
      .filter(|label| !label.trim().is_empty());

    label.unwrap_or_else(|| {
      if agent == self.deployment.agent {
        self.deployment.sender_name.clone()
      } else {
        agent.to_owned()
      }
    })
  }

  // A line nobody asked for sent on a chat service's road, kept in the room's record under the number the road
  // gave it, in the road's own voice.
  async fn sent(
    &self,
    key: &str,
    chat_id: i64,
    text: &str,
    line: Option<&Value>,
  ) -> Result<Option<i64>, NotSaid> {
    let send = ChatSend::Text {
      text: text.to_owned(),
      silent: false,
      fold: false,
      mentions: Vec::new(),
    };
    let number = self.act(key, &ChatSendRequest::new(chat_id, send)).await?;

    // The line is in the room either way; a record that could not keep it is said in the journal.
    if let Err(why) = self.kept_as(chat_id, text, Some((key, number)), line).await {
      eprintln!("chat {chat_id}: a line said on {key} was not kept: {why}");
    }

    Ok(number)
  }

  /// One send carried on a road: the number of the message it went out as, where the road gives one.
  pub async fn act(&self, key: &str, request: &ChatSendRequest) -> Result<Option<i64>, NotSaid> {
    self.carried(key, request).await.map(|sent| sent.message_id)
  }

  /// An agent's send carried on a road: a send naming the agent as its speaker that the service refuses stays
  /// unsent, never going again in a person's account, so the words go out in the account the agent answers in or
  /// not at all (docs/receiver.md, 「A room's chat providers」); the refusal names the account turned down.
  pub async fn act_as_agent(&self, key: &str, request: &ChatSendRequest) -> Result<Option<i64>, NotSaid> {
    match self.act(key, request).await {
      Err(NotSaid::Refused {
        road,
        code,
        refusal,
      }) if request.speaker.is_some() => {
        let speaker = request.speaker.as_deref().unwrap_or_default();

        eprintln!(
          "chat {}: {key} refused the send in {speaker}'s own account ({refusal}), so it stays unsent",
          request.room_id
        );

        Err(NotSaid::Refused {
          road,
          code,
          refusal: format!("{speaker}'s own account was turned down, so nothing was sent: {refusal}"),
        })
      }
      said => said,
    }
  }

  /// One send carried on a road, its result as the road answers it: what went and its number, or the refusal. A
  /// send that names no voice and no speaker goes in the one the road answers its room by (docs/receiver.md, 「A
  /// room's chat providers」), and a speaker named speaks in its own account; a road that reads the room in the
  /// owner's account alone is sent nothing but in the owner's own voice.
  pub async fn carried(&self, key: &str, request: &ChatSendRequest) -> Result<ChatSent, NotSaid> {
    let service = self.units.roads.chats().road(key).ok_or_else(|| NotSaid::Unlisted {
      road: key.to_owned(),
    })?;
    let mut request = request.clone();

    if request.mode.is_none() && request.speaker.is_none() {
      request.mode = added::voice_in(&self.units.roads, key, request.room_id).await?;
    }

    if request.mode != Some(ChatVoice::HumanReader)
      && self.units.roads.reads_only(key, request.room_id).await?
    {
      return Err(NotSaid::ReadOnly {
        chat_id: request.room_id,
      });
    }

    match self.units.roads.send(key, service.as_ref(), &request).await {
      Ok(sent) => Ok(sent),
      Err(ClientFailure::Answered {
        answer: Some(answer),
        ..
      }) => Err(NotSaid::Refused {
        road: key.to_owned(),
        code: answer.code,
        refusal: answer.error,
      }),
      Err(why) => Err(NotSaid::Chat {
        road: key.to_owned(),
        why,
      }),
    }
  }
}

// A fixed line's code and its fields, as the web unit and the record read them; none, with the journal told, where
// the line does not read as its fields.
fn code_and_fields(line: &FixedLine) -> Option<(String, Map<String, Value>)> {
  let Ok(Value::Object(mut fields)) = serde_json::to_value(line) else {
    eprintln!("bmo-receiver: a fixed line did not read as its fields, so nothing was said");

    return None;
  };
  let code = fields
    .remove("code")
    .and_then(|code| code.as_str().map(str::to_owned))
    .unwrap_or_default();

  Some((code, fields))
}

/// The receiver's own sentence for a code it says itself, the moment its `until` names written with its time zone,
/// and its year where `now`, in epoch milliseconds, falls in another; an `until` no calendar holds is left unnamed.
/// None for any other code, and in a language the policy holds no sentence for.
pub fn own(language: &str, code: &str, fields: &Map<String, Value>, now: i64) -> Option<String> {
  if !FIXED_LINES.is_own(code) {
    return None;
  }

  let until = fields
    .get("until")
    .and_then(Value::as_i64)
    .and_then(|until| zoned_clock(until.saturating_mul(1_000), now));

  match until.zip(FIXED_LINES.timed(language, code)) {
    Some((until, sentence)) => Some(fill_marks(sentence, &[("until", &until)])),
    None => FIXED_LINES.sentence(language, code).map(str::to_owned),
  }
}

/// A fixed line as the policy's plain sentence for its code in the rooms' language, the one chosen by a field's
/// value where the policy keeps one, its fields filled in as words;
/// none, with the journal told, where the policy holds no sentence for it (docs/voiced-notices.md, 「Lines that
/// stay fixed」).
pub fn plain(language: &str, code: &str, fields: &Map<String, Value>) -> Option<String> {
  let value_of = |field: &str| fields.get(field).and_then(Value::as_str).map(str::to_owned);
  let Some(sentence) = FIXED_LINES.chosen(language, code, value_of) else {
    eprintln!("bmo-receiver: the {code} line has no sentence in {language}, so nothing was said");

    return None;
  };
  // Every mark the sentence names is filled, one whose field the line does not carry with nothing, so no mark
  // stands in the room.
  let mut words: Vec<(String, String)> =
    fields.iter().map(|(name, value)| (name.clone(), worded(value))).collect();

  for named in sentence
    .split('{')
    .skip(1)
    .filter_map(|after| after.split_once('}').map(|(name, _)| name))
  {
    if !named.is_empty()
      && named.chars().all(|character| character.is_ascii_alphanumeric() || character == '_')
      && !words.iter().any(|(name, _)| name == named)
    {
      words.push((named.to_owned(), String::new()));
    }
  }

  let marks: Vec<(&str, &str)> = words.iter().map(|(name, said)| (name.as_str(), said.as_str())).collect();
  let said = fill_marks(sentence, &marks);
  let said = said.split_whitespace().collect::<Vec<_>>().join(" ");

  (!said.is_empty()).then_some(said)
}

// A field as words: text as it stands, a number as its digits, a list as its members, an object as its values
// apart from the shape it names, and nothing for null.
fn worded(value: &Value) -> String {
  match value {
    Value::Null => String::new(),
    Value::String(text) => text.clone(),
    Value::Bool(flag) => flag.to_string(),
    Value::Number(number) => number.to_string(),
    Value::Array(members) => members
      .iter()
      .map(worded)
      .filter(|said| !said.is_empty())
      .collect::<Vec<_>>()
      .join(", "),
    Value::Object(fields) => fields
      .iter()
      .filter(|(name, _)| name.as_str() != "shape")
      .map(|(_, value)| worded(value))
      .filter(|said| !said.is_empty())
      .collect::<Vec<_>>()
      .join(" · "),
  }
}
