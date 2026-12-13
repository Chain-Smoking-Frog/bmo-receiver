//! The web unit's port: the account model, a sender's user, a user, an organisation unit's people, the chat services
//! the delegation chain lets an account use, a person's messenger account on each, and the words of a fixed line (`docs/boundary-api.md`, 「The web
//! unit」). The web unit's `docs/boundary.md` states these routes in the common wire format, so every body here is
//! camelCase.

use std::time::Duration;

use bmo_chain::{Chain, Resolution, Subject};
pub use bmo_chain::{Designed, Refused as Declined, Verdict, identity_key, read_designed};
use bmo_chat_client::ChatMessengerAccount;
use futures_util::future::BoxFuture;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::http::{Answer, Caller, Peer, PortFailure};

/// A user, and whether it is the deployment's administrator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
  pub user: String,
  pub administrator: bool,
}

/// A fixed line asked in a language: its code and its fields beside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Render {
  pub code: String,
  #[serde(flatten)]
  pub fields: Map<String, Value>,
  pub language: String,
}

/// An organisation unit as the receiver reads it: its number, its name, and the people standing in it as they stand
/// now, each by the key of their account, those whose home unit it is first and the holders of a post in it after,
/// each once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrganisationUnit {
  pub id: i64,
  pub name: String,
  pub people: Vec<i64>,
}

#[derive(Deserialize)]
struct UnitView {
  id: i64,
  name: String,
  #[serde(default)]
  members: Vec<String>,
  #[serde(default)]
  concurrent: Vec<ConcurrentPost>,
}

#[derive(Deserialize)]
struct ConcurrentPost {
  user: String,
}

impl From<UnitView> for OrganisationUnit {
  fn from(view: UnitView) -> Self {
    let mut people: Vec<i64> = vec![];
    let users = view.members.iter().chain(view.concurrent.iter().map(|post| &post.user));

    // A user is an account's key as decimal text; one that reads as no key names no account the receiver holds.
    for account in users.filter_map(|user| user.trim().parse::<i64>().ok()) {
      if !people.contains(&account) {
        people.push(account);
      }
    }

    OrganisationUnit {
      id: view.id,
      name: view.name,
      people,
    }
  }
}

/// One relation tuple of the web unit's relation store (the web unit's `docs/accounts.md`, 「Relations」):
/// a subject (`user:<id>` or `unit:<id>`), a relation (`owner`, `member`, `viewer`, `editor`, `admin`) and an
/// object named `<service>/<kind>:<id>`, or `platform:root` for the platform's own standing.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Relation {
  pub subject: String,
  pub relation: String,
  pub object: String,
}

#[derive(Serialize)]
struct RelationChecks<'a> {
  checks: &'a [Relation],
}

#[derive(Deserialize)]
struct RelationsAllowed {
  allowed: Vec<bool>,
}

/// The subjects asked for: those holding a relation on an object.
#[derive(Serialize)]
struct HoldersOf<'a> {
  relation: &'a str,
  object: &'a str,
}

#[derive(Deserialize)]
struct Holders {
  subjects: Vec<String>,
}

/// Every call the receiver makes on the web unit.
pub trait Web: Send + Sync {
  /// Whether the account model is in force.
  fn model_in_force(&self) -> BoxFuture<'_, Answer<bool>>;

  /// The user a sender is linked to, or none where none is linked.
  fn user_of_sender(&self, sender: i64) -> BoxFuture<'_, Answer<Option<String>>>;

  fn user<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<User>>;

  /// The senders linked to a user, in the order the model gives them.
  fn senders_of_user<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<Vec<i64>>>;

  /// A fixed line's words in a language.
  fn render<'a>(&'a self, line: &'a Render) -> BoxFuture<'a, Answer<String>>;

  /// The rooms the console has open now, from the web unit's watching route.
  fn watched_rooms(&self) -> BoxFuture<'_, Answer<Vec<i64>>>;

  /// The machine a user's account is bound to and whether the hub has it attached.
  fn node_of<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<UserNode>>;

  /// An organisation unit and the people standing in it now; none where the web unit holds no such unit.
  fn organisation_unit(&self, unit: i64) -> BoxFuture<'_, Answer<Option<OrganisationUnit>>>;

  /// The company a user stands in, by its number; none where the web unit places the user in no unit, which is
  /// also all a web unit that serves no organisation answers.
  fn company_of<'a>(&'a self, _user: &'a str) -> BoxFuture<'a, Answer<Option<i64>>> {
    Box::pin(async { Ok(None) })
  }

  /// Whether the web unit's entry check lets `actor` let `user` into a room or take them out of it; a web unit
  /// that keeps no such check lets no one.
  fn entry_allowed<'a>(&'a self, _entry: &'a EntryCheck) -> BoxFuture<'a, Answer<bool>> {
    Box::pin(async { Ok(false) })
  }

  /// The chat services the delegation chain lets an account use, its setting `chat.services` resolved for the
  /// account (`docs/wake.md`, 「Who reaches the session」); a web unit that keeps no chain narrows nothing.
  fn chat_services_of(&self, _account: i64) -> BoxFuture<'_, Answer<Offered>> {
    Box::pin(async { Ok(Offered::Unnarrowed) })
  }

  /// The sender `sender` linked to the user `user`, asked as that user, whose own sender it is
  /// (`docs/boundary-api.md`, 「The web unit」): done where the link stands, already stood or the web unit keeps no
  /// links, and the failure where another user holds the sender.
  fn link_sender<'a>(&'a self, _user: &'a str, _sender: i64) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async { Ok(()) })
  }

  /// Every user the web unit holds, by the id each is keyed by, asked under the receiver's own service
  /// credential and no person's; none from a web unit that keeps no users.
  fn users(&self) -> BoxFuture<'_, Answer<Vec<String>>> {
    Box::pin(async { Ok(Vec::new()) })
  }

  /// The messenger account a person set on a chat service, their setting `chat.<service>.account` resolved for the
  /// account (`docs/boundary-api.md`, 「The web unit」); none where they set none, and none from a web unit that keeps
  /// no chain.
  fn messenger_account_of<'a>(
    &'a self,
    _account: i64,
    _service: &'a str,
  ) -> BoxFuture<'a, Answer<Option<ChatMessengerAccount>>> {
    Box::pin(async { Ok(None) })
  }

  /// Whether the web unit's relation store holds the relation, its own rules applied; a web unit that keeps
  /// no relations holds none.
  fn relation_allowed<'a>(&'a self, _relation: &'a Relation) -> BoxFuture<'a, Answer<bool>> {
    Box::pin(async { Ok(false) })
  }

  /// Each relation asked at once, answered in the order asked.
  fn relations_allowed<'a>(&'a self, relations: &'a [Relation]) -> BoxFuture<'a, Answer<Vec<bool>>> {
    Box::pin(async move {
      let mut allowed = Vec::with_capacity(relations.len());

      for relation in relations {
        allowed.push(self.relation_allowed(relation).await?);
      }

      Ok(allowed)
    })
  }

  /// Every subject the store holds the relation on the object for, as `user:<id>` or `unit:<id>`; none from a web
  /// unit that keeps no relations.
  fn relation_holders<'a>(
    &'a self,
    _relation: &'a str,
    _object: &'a str,
  ) -> BoxFuture<'a, Answer<Vec<String>>> {
    Box::pin(async { Ok(Vec::new()) })
  }

  /// A relation written, done where it already stood.
  fn relation_written<'a>(&'a self, _relation: &'a Relation) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async { Ok(()) })
  }

  /// A relation taken away, done where none stood.
  fn relation_removed<'a>(&'a self, _relation: &'a Relation) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async { Ok(()) })
  }

  /// What the unit behind `key` may do: the unit the key belongs to, none where the web unit does not know
  /// it, and whether that unit holds `relation` on `object`, for a person `user:<id>` also whether it acts for them
  /// and they hold it. A web unit that keeps no keys knows none.
  fn caller_verdict<'a>(
    &'a self,
    _key: &'a str,
    _relation: &'a str,
    _object: &'a str,
    _acting_for: Option<&'a str>,
  ) -> BoxFuture<'a, Answer<Verdict>> {
    Box::pin(async {
      Ok(Verdict {
        caller: None,
        holds: false,
      })
    })
  }

  /// The relations the receiver's own design holds, declared under its key as soon as the web unit answers: asked
  /// again after `pause` while the unit is not reached or fails, and refused where it refuses them. A web unit that
  /// keeps no relations takes none.
  fn declare_designed<'a>(
    &'a self,
    _key: &'a str,
    _lines: &'a [Designed],
    _pause: Duration,
  ) -> BoxFuture<'a, Result<(), Declined>> {
    Box::pin(async { Ok(()) })
  }
}

/// The chain's setting a person's messenger account on `service` is kept under.
pub fn messenger_account_setting(service: &str) -> String {
  format!("chat.{service}.account")
}

/// What a resolution of a person's messenger account says: the account a link of their chain set, else none. A kind
/// declared by no unit, a person not on the chain and a resolution no link said a word in all set none; a value set
/// that is no messenger account is answered as why.
pub fn messenger_account(resolution: Resolution) -> Result<Option<ChatMessengerAccount>, String> {
  let Resolution::Resolved(answer) = resolution else {
    return Ok(None);
  };
  let said = answer.get("layers").and_then(Value::as_array).is_some_and(|layers| !layers.is_empty());

  match answer.get("value") {
    Some(value) if said && !value.is_null() => serde_json::from_value(value.clone())
      .map(Some)
      .map_err(|why| format!("the messenger account set is no messenger account: {why}")),
    _ => Ok(None),
  }
}

/// The chain's setting that names the chat services an account may use.
pub const CHAT_SERVICES: &str = "chat.services";

/// What the delegation chain lets an account use of a setting that lists keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offered {
  /// Nothing narrows it: the chain declares no such setting, does not hold the account, or no link of the account's
  /// chain says a word of it.
  Unnarrowed,
  /// The keys the chain's links leave the account.
  Keys(Vec<String>),
}

impl Offered {
  /// Whether `key` is left to the account.
  pub fn holds(&self, key: &str) -> bool {
    match self {
      Self::Unnarrowed => true,
      Self::Keys(keys) => keys.iter().any(|one| one == key),
    }
  }

  /// What a resolution of a setting of keys says: the list it resolved to where a link of the account's chain said
  /// a word, else nothing narrowing. With no link's word the chain answers the setting's default, the list it was
  /// declared with, which narrows nothing and may predate a key listed since.
  fn of(resolution: Resolution) -> Self {
    let Resolution::Resolved(answer) = resolution else {
      return Self::Unnarrowed;
    };
    let said = answer.get("layers").and_then(Value::as_array).is_some_and(|layers| !layers.is_empty());

    match answer.get("value").and_then(Value::as_array) {
      Some(keys) if said => Self::Keys(keys.iter().filter_map(Value::as_str).map(str::to_owned).collect()),
      _ => Self::Unnarrowed,
    }
  }
}

/// One entry asked of the web unit's entry check: who acts, on whom, in which room, letting in or taking out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EntryCheck {
  pub room: i64,
  pub actor: String,
  pub user: String,
  pub act: EntryAct,
}

/// Which way an entry goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EntryAct {
  LetIn,
  TakeOut,
}

#[derive(Deserialize)]
struct CompanyOf {
  company: UnitId,
}

#[derive(Deserialize)]
struct UnitId {
  id: i64,
}

#[derive(Deserialize)]
struct UnitAllowed {
  allowed: bool,
}

/// The machine an account is bound to, none for an account bound to none, and whether it is attached.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct UserNode {
  #[serde(default)]
  pub agent: Option<String>,
  #[serde(default)]
  pub attached: bool,
  /// Whether the account has left.
  #[serde(default)]
  pub left: bool,
}

impl UserNode {
  /// Whether the account stands: not left, and bound to no machine or to one that is attached.
  pub fn stands(&self) -> bool {
    !self.left && (self.agent.is_none() || self.attached)
  }
}

/// The web unit over HTTP.
#[derive(Debug, Clone)]
pub struct HttpWeb {
  caller: Caller,
  chain: Chain,
}

/// The header naming the user a web unit call is made as.
const OWNER_KEY: &str = "Owner-Key";

/// The header naming the role a web unit call is made in, and the role a platform administrator's call names.

#[derive(Deserialize)]
struct UserList {
  users: Vec<UserSummary>,
}

#[derive(Deserialize)]
struct UserSummary {
  user: String,
}

/// The name the receiver asks the delegation chain under.
const ASKED_BY: &str = "receiver";

/// How long one question to the delegation chain waits.
const CHAIN_WAIT: Duration = Duration::from_secs(10);

impl HttpWeb {
  /// The web unit at the peer's address, its delegation chain asked at the same address and token through the
  /// chain's client (bmo-chat's `docs/chain.md`).
  pub fn new(peer: &Peer) -> Self {
    Self {
      caller: Caller::new(peer),
      chain: Chain::new(&peer.base, &peer.token, ASKED_BY, CHAIN_WAIT).with_road(bmo_app_transport::apply),
    }
  }

  /// The same, naming the receiver by its `key` in a `Caller-Key` header on every call it makes, the delegation
  /// chain's asks among them, so the web unit answers who is calling; the bearer is taken as before.
  #[must_use]
  pub fn with_caller_key(mut self, key: &str) -> Self {
    self.caller = self.caller.with_key(key);
    self.chain = self.chain.keyed(key.to_owned());
    self
  }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Model {
  in_force: bool,
}

#[derive(Deserialize)]
struct Linked {
  user: Option<String>,
}

#[derive(Deserialize)]
struct Senders {
  senders: Vec<i64>,
}

#[derive(Deserialize)]
struct Rendered {
  text: String,
}

#[derive(Deserialize)]
struct Watching {
  #[serde(default)]
  rooms: Vec<i64>,
}

impl Web for HttpWeb {
  fn model_in_force(&self) -> BoxFuture<'_, Answer<bool>> {
    Box::pin(async move {
      let model: Model = self.caller.get(&["accounts", "model"], &[]).await?;

      Ok(model.in_force)
    })
  }

  fn user_of_sender(&self, sender: i64) -> BoxFuture<'_, Answer<Option<String>>> {
    Box::pin(async move {
      let linked: Option<Linked> =
        self.caller.found(&["senders", &sender.to_string(), "user"], &[]).await?;

      Ok(linked.and_then(|linked| linked.user))
    })
  }

  fn user<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<User>> {
    Box::pin(async move { self.caller.get(&["users", user], &[]).await })
  }

  fn senders_of_user<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<Vec<i64>>> {
    Box::pin(async move {
      let linked: Senders = self.caller.get(&["users", user, "senders"], &[]).await?;

      Ok(linked.senders)
    })
  }

  fn render<'a>(&'a self, line: &'a Render) -> BoxFuture<'a, Answer<String>> {
    Box::pin(async move {
      let rendered: Rendered = self.caller.post(&["words", "render"], line).await?;

      Ok(rendered.text)
    })
  }

  fn watched_rooms(&self) -> BoxFuture<'_, Answer<Vec<i64>>> {
    Box::pin(async move {
      let watching: Watching = self.caller.get(&["watching"], &[]).await?;

      Ok(watching.rooms)
    })
  }

  fn node_of<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<UserNode>> {
    Box::pin(async move { self.caller.get(&["users", user, "node"], &[]).await })
  }

  fn organisation_unit(&self, unit: i64) -> BoxFuture<'_, Answer<Option<OrganisationUnit>>> {
    Box::pin(async move {
      let found: Option<UnitView> = self.caller.found(&["units", &unit.to_string()], &[]).await?;

      Ok(found.map(OrganisationUnit::from))
    })
  }

  fn company_of<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<Option<i64>>> {
    Box::pin(async move {
      let found: Option<CompanyOf> = self.caller.found(&["users", user, "unit"], &[]).await?;

      Ok(found.map(|standing| standing.company.id))
    })
  }

  fn entry_allowed<'a>(&'a self, entry: &'a EntryCheck) -> BoxFuture<'a, Answer<bool>> {
    Box::pin(async move {
      let checked: UnitAllowed = self.caller.post(&["checks", "entry"], entry).await?;

      Ok(checked.allowed)
    })
  }

  fn relation_allowed<'a>(&'a self, relation: &'a Relation) -> BoxFuture<'a, Answer<bool>> {
    Box::pin(async move {
      self.caller.token_given()?;

      let checked: UnitAllowed = self.caller.post(&["relations", "check"], relation).await?;

      Ok(checked.allowed)
    })
  }

  fn relations_allowed<'a>(&'a self, relations: &'a [Relation]) -> BoxFuture<'a, Answer<Vec<bool>>> {
    Box::pin(async move {
      if relations.is_empty() {
        return Ok(Vec::new());
      }

      self.caller.token_given()?;

      let checked: RelationsAllowed = self
        .caller
        .post(&["relations", "checks"], &RelationChecks { checks: relations })
        .await?;

      // An answer of another count than the checks asked is no answer to them.
      if checked.allowed.len() != relations.len() {
        return Err(PortFailure::Undecodable {
          url: self.caller.url(&["relations", "checks"])?.to_string(),
          why: format!("{} checks were asked and {} answered", relations.len(), checked.allowed.len()),
        });
      }

      Ok(checked.allowed)
    })
  }

  fn relation_holders<'a>(
    &'a self,
    relation: &'a str,
    object: &'a str,
  ) -> BoxFuture<'a, Answer<Vec<String>>> {
    Box::pin(async move {
      self.caller.token_given()?;

      let held: Holders =
        self.caller.post(&["relations", "subjects"], &HoldersOf { relation, object }).await?;

      Ok(held.subjects)
    })
  }

  fn relation_written<'a>(&'a self, relation: &'a Relation) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move {
      self.caller.token_given()?;
      self.caller.done(Method::PUT, &["relations"], relation).await
    })
  }

  fn relation_removed<'a>(&'a self, relation: &'a Relation) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move {
      self.caller.token_given()?;
      self.caller.done(Method::DELETE, &["relations"], relation).await
    })
  }

  fn caller_verdict<'a>(
    &'a self,
    key: &'a str,
    relation: &'a str,
    object: &'a str,
    acting_for: Option<&'a str>,
  ) -> BoxFuture<'a, Answer<Verdict>> {
    Box::pin(async move {
      self.caller.token_given()?;

      self.chain.check_caller(key, relation, object, acting_for).await.map_err(|why| {
        PortFailure::Transport {
          url: "callers/check".to_owned(),
          why,
        }
      })
    })
  }

  fn declare_designed<'a>(
    &'a self,
    key: &'a str,
    lines: &'a [Designed],
    pause: Duration,
  ) -> BoxFuture<'a, Result<(), Declined>> {
    Box::pin(async move { self.chain.declare_when_answered(key, lines, pause).await })
  }

  fn chat_services_of(&self, account: i64) -> BoxFuture<'_, Answer<Offered>> {
    Box::pin(async move {
      let resolution =
        self.chain.resolve(CHAT_SERVICES, Subject::Person(account)).await.map_err(|why| {
          PortFailure::Transport {
            url: format!("chain/kinds/{CHAT_SERVICES}/resolve?person={account}"),
            why,
          }
        })?;

      Ok(Offered::of(resolution))
    })
  }

  fn users(&self) -> BoxFuture<'_, Answer<Vec<String>>> {
    Box::pin(async move {
      let listed: UserList = self.caller.get(&["users"], &[]).await?;

      Ok(listed.users.into_iter().map(|user| user.user).collect())
    })
  }

  fn link_sender<'a>(&'a self, user: &'a str, sender: i64) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move {
      self
        .caller
        .without_headed(
          Method::PUT,
          &["users", user, "senders", &sender.to_string()],
          &[(OWNER_KEY, user.to_owned())],
        )
        .await
    })
  }

  fn messenger_account_of<'a>(
    &'a self,
    account: i64,
    service: &'a str,
  ) -> BoxFuture<'a, Answer<Option<ChatMessengerAccount>>> {
    Box::pin(async move {
      let setting = messenger_account_setting(service);
      let url = format!("chain/kinds/{setting}/resolve?person={account}");
      let resolution = self.chain.resolve(&setting, Subject::Person(account)).await.map_err(|why| {
        PortFailure::Transport {
          url: url.clone(),
          why,
        }
      })?;

      messenger_account(resolution).map_err(|why| PortFailure::Undecodable { url, why })
    })
  }
}
