//! The receiver's room and message nouns as an agent works them (docs/verbs.md): each noun worked through one
//! grammar of steps, `list`, `show`, `add`, `set` and `remove`, a `set` changing only what it names and a list field
//! one member at a time. Both roads, the hosted tool and the `bmo` command, ask the running receiver's own routes as
//! the account the call acts as, so every refusal a route makes for the console stands for them; what the console
//! judges before it calls, the step judges the same way, and a step the agent road cannot judge is refused with who
//! may do it and where.

mod answerers;
mod avatars;
mod members;
mod messages;
mod rooms;
mod settings;

use receiver_client::sent_under;
use reqwest::Method;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

/// A step of the one grammar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Step {
  List,
  Show,
  Add,
  Set,
  Remove,
}

impl Step {
  /// The step as a call names it.
  pub fn word(self) -> &'static str {
    match self {
      Self::List => "list",
      Self::Show => "show",
      Self::Add => "add",
      Self::Set => "set",
      Self::Remove => "remove",
    }
  }

  /// The step a word names, none for a word that names none.
  pub fn of(word: &str) -> Option<Self> {
    [Self::List, Self::Show, Self::Add, Self::Set, Self::Remove]
      .into_iter()
      .find(|step| step.word() == word)
  }
}

/// One step asked of a noun: the room it acts in where the noun lives in a room, the row it acts on, the fields a
/// `set` changes, the list members it adds or removes, the narrowing of a `list`, and whether a removal only
/// previews what it would take.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
  /// The step: list, show, add, set or remove.
  pub step: Step,
  /// The room the step acts in, by its number, for a noun that lives in a room.
  #[serde(default)]
  pub room: Option<i64>,
  /// The row the step acts on: an account's key, a supervisor's name, a message's number, a notice switch's kind,
  /// a picture's `<kind>/<subject>`, or a list of accounts for a member added.
  #[serde(default)]
  pub key: Option<Value>,
  /// The fields changed, each to its value; a field not named is left as it stands.
  #[serde(default)]
  pub set: Map<String, Value>,
  /// Members added to list fields: each list field to one member or a list of members.
  #[serde(default)]
  pub add: Map<String, Value>,
  /// Members removed from list fields: each list field to one member or a list of members.
  #[serde(default)]
  pub remove: Map<String, Value>,
  /// What a list is narrowed by.
  #[serde(default)]
  pub filter: Map<String, Value>,
  /// For a room removed: false to remove it; a removal only previews what it would take where this is not false.
  #[serde(default)]
  pub dry_run: Option<bool>,
}

/// The account a call acts as, whether the web unit answers it as the platform administrator, and the folders
/// of this machine that account may open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Actor {
  pub account: i64,
  /// The one room the call is held to, for a supervisor of one room: it reads that room of the account's alone.
  pub room: Option<i64>,
  pub administrator: bool,
  /// The folders that are this account's own ground, as the receiver answered them; none where the caller
  /// keeps the machine whole, which reaches every folder (`reach`).
  pub folders: Vec<std::path::PathBuf>,
}

impl Actor {
  /// How far this caller reaches on this machine, which is what judges every path its verbs name.
  pub fn reach(&self) -> crate::reach::Reach {
    if self.administrator {
      return crate::reach::Reach::whole_machine();
    }

    crate::reach::Reach::own(self.folders.clone())
  }
}

/// A step refused: why, who may do it, and the step that does the work instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
  pub why: String,
  pub who: String,
  pub next: String,
}

impl Refusal {
  pub fn new(why: impl Into<String>, who: impl Into<String>, next: impl Into<String>) -> Self {
    Self {
      why: why.into(),
      who: who.into(),
      next: next.into(),
    }
  }
}

impl std::fmt::Display for Refusal {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(f, "{}. Who may: {}. Next: {}.", self.why.trim_end_matches('.'), self.who, self.next)
  }
}

/// A route that did not answer with success: where, its status and code where it answered, and its sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unanswered {
  pub route: String,
  pub status: Option<u16>,
  pub code: Option<String>,
  pub sentence: String,
}

impl Unanswered {
  /// Whether the route answered with this code.
  pub fn is(&self, code: &str) -> bool {
    self.code.as_deref() == Some(code)
  }

  /// The refusal, with who may do the step and the next step beside the route's own words.
  pub fn refusal(&self, who: &str, next: &str) -> Refusal {
    Refusal::new(self.to_string(), who, next)
  }
}

impl std::fmt::Display for Unanswered {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match (self.status, &self.code) {
      (Some(status), Some(code)) => {
        write!(f, "the receiver refused {} ({status} {code}): {}", self.route, self.sentence)
      }
      (Some(status), None) => {
        write!(f, "the receiver refused {} ({status}): {}", self.route, self.sentence)
      }
      _ => write!(f, "the receiver did not answer {}: {}", self.route, self.sentence),
    }
  }
}

/// One call on a receiver route: its method, path segments, query, JSON body or form, and the account the relay
/// names as `Owner-Key` where the route reads who acts from there.
pub struct Call {
  method: Method,
  path: Vec<String>,
  query: Vec<(String, String)>,
  body: Option<Value>,
  form: Option<Form>,
  owner_key: Option<i64>,
}

/// One file handed as a `multipart/form-data` body of one field. The set's shared HTTP client declares no form
/// writer, so the body is written here: one part, its name and file name, and the boundary no byte of the file
/// holds.
pub struct Form {
  field: String,
  file_name: String,
  bytes: Vec<u8>,
}

impl Form {
  pub fn file(field: &str, file_name: &str, bytes: Vec<u8>) -> Self {
    Self {
      field: field.to_owned(),
      file_name: file_name.replace(['"', '\r', '\n'], "_"),
      bytes,
    }
  }

  // The content type and the body, the boundary chosen so the file's bytes never hold it.
  fn written(self) -> (String, Vec<u8>) {
    let mut boundary = String::from("room-verbs-form");

    while self.bytes.windows(boundary.len()).any(|window| window == boundary.as_bytes()) {
      boundary.push('x');
    }

    let mut body = format!(
      "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: \
       application/octet-stream\r\n\r\n",
      self.field, self.file_name
    )
    .into_bytes();

    body.extend_from_slice(&self.bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    (format!("multipart/form-data; boundary={boundary}"), body)
  }
}

impl Call {
  pub fn new(method: Method, path: &[&str]) -> Self {
    Self {
      method,
      path: path.iter().map(|segment| (*segment).to_owned()).collect(),
      query: vec![],
      body: None,
      form: None,
      owner_key: None,
    }
  }

  pub fn get(path: &[&str]) -> Self {
    Self::new(Method::GET, path)
  }

  pub fn query(mut self, name: &str, value: impl ToString) -> Self {
    self.query.push((name.to_owned(), value.to_string()));
    self
  }

  pub fn body(mut self, body: Value) -> Self {
    self.body = Some(body);
    self
  }

  pub fn form(mut self, form: Form) -> Self {
    self.form = Some(form);
    self
  }

  pub fn owner_key(mut self, account: i64) -> Self {
    self.owner_key = Some(account);
    self
  }

  fn route(&self) -> String {
    format!("{} /{}", self.method, self.path.join("/"))
  }
}

/// The running receiver, at its address and behind its token, or a unit's key before it.
#[derive(Clone, Debug)]
pub struct Receiver {
  base: reqwest::Url,
  token: String,
  key: Option<String>,
  http: reqwest::Client,
}

impl Receiver {
  /// The receiver at `base`, called with `token`; an error where the address does not read.
  pub fn new(base: &str, token: impl Into<String>) -> Result<Self, String> {
    let base = reqwest::Url::parse(base.trim()).map_err(|why| format!("{base} is no address: {why}"))?;

    if base.cannot_be_a_base() {
      return Err(format!("{base} is no base address"));
    }

    Ok(Self {
      base,
      token: token.into(),
      key: None,
      http: reqwest::Client::new(),
    })
  }

  /// The same receiver called under `key` first, as [`sent_under`] does.
  pub fn keyed(mut self, key: Option<String>) -> Self {
    self.key = key;
    self
  }

  /// The same receiver called through another HTTP client.
  pub fn with_http(mut self, http: reqwest::Client) -> Self {
    self.http = http;
    self
  }

  /// One call answered: the route's JSON, null for an answer with no body, or why it did not answer.
  pub async fn ask(&self, call: Call) -> Result<Value, Unanswered> {
    let route = call.route();
    let mut url = self.base.clone();

    url
      .path_segments_mut()
      .expect("the base address takes segments")
      .pop_if_empty()
      .extend(&call.path);

    let mut request = self.http.request(call.method, url).query(&call.query);

    if let Some(account) = call.owner_key {
      request = request.header("Owner-Key", account.to_string());
    }
    if let Some(body) = call.body {
      request = request.json(&body);
    }
    if let Some(form) = call.form {
      let (kind, body) = form.written();

      request = request.header(reqwest::header::CONTENT_TYPE, kind).body(body);
    }

    let answer = sent_under(request, self.key.as_deref(), &self.token).await.map_err(|why| Unanswered {
      route: route.clone(),
      status: None,
      code: None,
      sentence: why.to_string(),
    })?;
    let status = answer.status();
    let bytes = answer.bytes().await.unwrap_or_default();
    let written: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);

    if status.is_success() {
      return Ok(written);
    }

    Err(Unanswered {
      route,
      status: Some(status.as_u16()),
      code: written.get("code").and_then(Value::as_str).map(str::to_owned),
      sentence: written.get("error").and_then(Value::as_str).unwrap_or("no reason given").to_owned(),
    })
  }

  /// The account an agent's verbs act as: its own owner account alone; a call naming no agent acts as none
  /// (`GET /acting-account`).
  pub async fn actor(&self, supervisor: Option<&str>) -> Result<Actor, Refusal> {
    let mut call = Call::get(&["acting-account"]);

    if let Some(supervisor) = supervisor.map(str::trim).filter(|name| !name.is_empty()) {
      call = call.query("supervisor", supervisor);
    }

    let acting = self.ask(call).await.map_err(|why| {
      why.refusal(
        "an agent acts as its own owner account alone, and a call naming no agent acts as no account",
        "have the agent's owner account registered in the console, and call from the agent's own round",
      )
    })?;
    let account = acting.get("account").and_then(Value::as_i64).ok_or_else(|| {
      Refusal::new(
        "the receiver named no account the call acts as",
        "the receiver's GET /acting-account",
        "call again once the receiver answers",
      )
    })?;

    let room = match acting.get("room") {
      None | Some(Value::Null) => None,
      Some(room) => Some(room.as_i64().ok_or_else(|| {
        Refusal::new(
          "the receiver's room the agent is held to is no room number",
          "the receiver's GET /acting-account",
          "call again once the receiver answers",
        )
      })?),
    };
    let administrator = acting.get("administrator").and_then(Value::as_bool).unwrap_or(false);
    // A caller keeping the machine whole is answered no folders, and reaches every path without them.
    let folders = if administrator { Vec::new() } else { crate::reach::folders(&acting) };

    Ok(Actor {
      account,
      room,
      administrator,
      folders,
    })
  }
}

const RECEIVER_WHO: &str = "the receiver";

/// A noun of the room and message verbs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Noun {
  Room,
  RoomMember,
  RoomAnswerer,
  Avatar,
  NoticeSwitch,
  DefaultAnswerer,
  Message,
}

/// Every noun, in the order the tool's manifest lists them.
pub const NOUNS: [Noun; 7] = [
  Noun::Room,
  Noun::RoomMember,
  Noun::RoomAnswerer,
  Noun::Avatar,
  Noun::NoticeSwitch,
  Noun::DefaultAnswerer,
  Noun::Message,
];

impl Noun {
  /// The noun's entry in the hosted tool, under the namespace `bmo`.
  pub fn entry(self) -> &'static str {
    match self {
      Self::Room => "room",
      Self::RoomMember => "room_member",
      Self::RoomAnswerer => "room_answerer",
      Self::Avatar => "avatar",
      Self::NoticeSwitch => "notice_switch",
      Self::DefaultAnswerer => "default_answerer",
      Self::Message => "message",
    }
  }

  /// The noun as the `bmo` command names it.
  pub fn command(self) -> &'static str {
    match self {
      Self::Room => "room",
      Self::RoomMember => "room member",
      Self::RoomAnswerer => "room answerer",
      Self::Avatar => "avatar",
      Self::NoticeSwitch => "notice-switch",
      Self::DefaultAnswerer => "default-answerer",
      Self::Message => "message",
    }
  }

  /// The noun an entry names, none for an entry that is no noun's.
  pub fn of_entry(entry: &str) -> Option<Self> {
    NOUNS.into_iter().find(|noun| noun.entry() == entry)
  }

  /// Whether the noun's rows stand in a room, so a step names the room first.
  pub fn in_room(self) -> bool {
    matches!(self, Self::RoomMember | Self::RoomAnswerer | Self::Message)
  }

  /// One step worked as the actor, answered as the route answered it.
  pub async fn run(self, receiver: &Receiver, actor: &Actor, asked: &Request) -> Result<Value, Refusal> {
    match self {
      Self::Room => rooms::run(receiver, actor, asked).await,
      Self::RoomMember => members::run(receiver, actor, asked).await,
      Self::RoomAnswerer => answerers::run(receiver, actor, asked).await,
      Self::Avatar => avatars::run(receiver, actor, asked).await,
      Self::NoticeSwitch => settings::notice_switch(receiver, actor, asked).await,
      Self::DefaultAnswerer => settings::default_answerer(receiver, actor, asked).await,
      Self::Message => messages::run(receiver, actor, asked).await,
    }
  }
}

/// The step refused as one the noun does not take, naming those it does and what does the work instead.
fn untaken(noun: &str, step: Step, taken: &str, next: &str) -> Refusal {
  Refusal::new(
    format!("{noun} takes no step {}; it takes {taken}", step.word()),
    "no one on this road",
    next,
  )
}

/// The room a step names, refused where it names none.
fn room_of(noun: &str, asked: &Request) -> Result<i64, Refusal> {
  asked.room.ok_or_else(|| {
    Refusal::new(
      format!("{noun} {} names no room", asked.step.word()),
      "the caller",
      "call again with room, the room's number",
    )
  })
}

/// The row's key as text, refused where the step names none.
fn key_text(noun: &str, asked: &Request, what: &str) -> Result<String, Refusal> {
  let key = match &asked.key {
    Some(Value::String(text)) => text.trim().to_owned(),
    Some(Value::Number(number)) => number.to_string(),
    _ => String::new(),
  };

  if key.is_empty() {
    return Err(Refusal::new(
      format!("{noun} {} names no key", asked.step.word()),
      "the caller",
      format!("call again with key, {what}"),
    ));
  }

  Ok(key)
}

/// The row's key as a number, refused where the step names none or names text.
fn key_number(noun: &str, asked: &Request, what: &str) -> Result<i64, Refusal> {
  let text = key_text(noun, asked, what)?;

  text.parse::<i64>().map_err(|_| {
    Refusal::new(
      format!("{noun} {} names the key {text}, which is no number", asked.step.word()),
      "the caller",
      format!("call again with key, {what}"),
    )
  })
}

/// A `set` that names nothing, or a field it does not take, refused before anything is asked.
fn fields_taken(noun: &str, asked: &Request, taken: &[&str]) -> Result<(), Refusal> {
  if asked.set.is_empty() && asked.add.is_empty() && asked.remove.is_empty() {
    return Err(Refusal::new(
      format!("{noun} set names nothing to change"),
      "the caller",
      format!("call again naming one of {} under set", taken.join(", ")),
    ));
  }

  if let Some(field) = asked.set.keys().find(|field| !taken.contains(&field.as_str())) {
    return Err(Refusal::new(
      format!("{noun} set takes no field {field}"),
      "the caller",
      format!("name one of {}", taken.join(", ")),
    ));
  }

  Ok(())
}

/// A list field's members, one or several.
fn members_of(value: &Value) -> Vec<Value> {
  match value {
    Value::Array(members) => members.clone(),
    one => vec![one.clone()],
  }
}

/// A field's value as a boolean, refused where it is none.
fn flag(noun: &str, field: &str, value: &Value) -> Result<bool, Refusal> {
  value.as_bool().ok_or_else(|| {
    Refusal::new(
      format!("{noun} set {field} is {value}, not true or false"),
      "the caller",
      format!("call again with {field} true or false"),
    )
  })
}

/// The actor refused a step the console leaves to the platform administrator alone.
fn administrator_only(actor: &Actor, what: &str, next: &str) -> Result<(), Refusal> {
  if actor.administrator {
    return Ok(());
  }

  Err(Refusal::new(
    format!("{what} is the platform administrator's alone, and account {} is not his", actor.account),
    "the platform administrator, in the console",
    next,
  ))
}

/// Who reads a room, as the console judges a reader for every account alike: an account reads the rooms it is a
/// member of, its own private rooms and the rooms its linked messenger identities reach, and the administrator reads
/// beside them the platform's own rooms, those no account and no unit leads that are no one's private room.
async fn readable(receiver: &Receiver, actor: &Actor, room: i64) -> Result<(), Refusal> {
  if reads_as_member(receiver, actor, room).await? || platform_room(receiver, actor, room).await? {
    return Ok(());
  }

  Err(Refusal::new(
    format!("account {} does not read room {room}", actor.account),
    "a member of the room, its own account for a private room, an account whose linked messenger identity has \
     spoken in the room or is its one-to-one, and the administrator for a room no account or unit leads",
    "ask a member to let the account in from the console's room members screen, or act in a room the account reads",
  ))
}

/// The rooms the account reads as its own: those it is a member of, its own private rooms among them
/// (`GET /accounts/{account}/rooms`), and those its linked messenger identities reach
/// (`GET /accounts/{account}/linked-rooms`), which the receiver reads from the senders the web unit links to the
/// account, another account's private room and a sealed room left out.
async fn own_rooms(receiver: &Receiver, actor: &Actor) -> Result<Vec<i64>, Refusal> {
  let account = actor.account.to_string();
  let (memberships, linked) = tokio::try_join!(
    receiver.ask(Call::get(&["accounts", &account, "rooms"])),
    receiver.ask(Call::get(&["accounts", &account, "linked-rooms"])),
  )
  .map_err(|why| why.refusal("the receiver", "call again once the receiver answers"))?;
  let mut rooms: Vec<i64> = [memberships, linked]
    .iter()
    .flat_map(|answer| answer["rooms"].as_array().into_iter().flatten().filter_map(Value::as_i64))
    .collect();

  rooms.retain(|room| actor.room.is_none_or(|own| own == *room));
  rooms.sort_unstable();
  rooms.dedup();

  Ok(rooms)
}

async fn reads_as_member(receiver: &Receiver, actor: &Actor, room: i64) -> Result<bool, Refusal> {
  Ok(own_rooms(receiver, actor).await?.contains(&room))
}

/// Whether the room is the platform's own and the actor the administrator who reads it.
async fn platform_room(receiver: &Receiver, actor: &Actor, room: i64) -> Result<bool, Refusal> {
  if !actor.administrator {
    return Ok(false);
  }

  let held = receiver.ask(Call::get(&["rooms", &room.to_string()])).await;
  let held = match held {
    Ok(held) => held,
    Err(why) if why.is("not-found") => {
      return Err(why.refusal("no one", "name a room the receiver holds"));
    }
    Err(why) => return Err(why.refusal("the receiver", "call again once the receiver answers")),
  };

  platform_shaped(receiver, &held).await
}

/// Whether a room as the receiver reads it is no one's private room and led by no account and no unit.
async fn platform_shaped(receiver: &Receiver, room: &Value) -> Result<bool, Refusal> {
  if !room["privateOf"].is_null() || room["sealed"].as_bool().unwrap_or(false) {
    return Ok(false);
  }

  let Some(id) = room["id"].as_i64() else { return Ok(false) };
  let leaders = receiver
    .ask(Call::get(&["rooms", &id.to_string(), "leaders"]))
    .await
    .map_err(|why| why.refusal("the receiver", "call again once the receiver answers"))?;
  // A leaders answer that does not read as both lists is refused, never read as a room no one leads.
  let (Some(accounts), Some(units)) = (leaders["leaders"].as_array(), leaders["units"].as_array()) else {
    return Err(Refusal::new(
      format!("the receiver's leaders of room {id} do not read as accounts and units"),
      RECEIVER_WHO,
      "call again once the receiver answers its leaders",
    ));
  };

  Ok(accounts.is_empty() && units.is_empty())
}

/// The answer a step makes of several calls: each change's answer under its field.
fn answers(answers: Vec<(String, Value)>) -> Value {
  Value::Object(answers.into_iter().collect())
}

/// A call's answer, or its refusal with who may do the step and the next step.
async fn asked_of(receiver: &Receiver, call: Call, who: &str, next: &str) -> Result<Value, Refusal> {
  receiver.ask(call).await.map_err(|why| why.refusal(who, next))
}
