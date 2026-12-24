//! The designated agents of a room as the wake judges them (docs/wake.md, 「Who reaches the session」): who
//! answers there, by the room's own record, what each is called by and keeps a window for, and the number its
//! own words are filed under. The agents themselves are the agency's registrations, read through its port, so
//! an agent added as a row is judged the same way with nothing here naming it.

use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{Map, Value};

use receiver_policy::scripts::{SCRIPTS, holds_any};
use receiver_ports::agency::{Agency, Agent, Agents};
use receiver_ports::http::Answer;
use sea_orm::DatabaseConnection;
use tokio::task::JoinHandle;

use super::asked;
use crate::accounts::Privacy;
use crate::kept::Kept;
use crate::listings::{Asked, Holds, Read};
use crate::receiver::{NotReceived, Receiver, Room};
use crate::roads::{RecordPrivacy, RecordPrivate, SendingAccount};
use crate::{all, now_ms, one, run};

/// One designated agent of a room: its registration name, the words a room calls it by, how long a room it
/// answered keeps it listening where it keeps a window at all, the account or the organisation unit its
/// registration names as its owner where it names one, and whether the default answerer setting names it, so it answers the rooms that name
/// nobody of their own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Designated {
  pub name: String,
  pub call_names: Vec<String>,
  pub window_seconds: Option<i64>,
  pub owner_account: Option<i64>,
  /// The organisation unit it is filed under, where its registration names one (the agency's `ownerUnit`).
  pub owner_unit: Option<i64>,
  /// The one room a supervisor of one room answers, reads and speaks in (the agency's `boundRoom`); none for any
  /// other agent.
  pub bound_room: Option<i64>,
  pub default_answerer: bool,
  /// What its words carry before them in the owner's own account: its own name tag, else the policy's default
  /// made of its label (docs/receiver.md, 「A room's chat providers」).
  pub name_tag: String,
  /// Its accounts on chat services, each a service's key and the account's number there (the agency's
  /// `docs/supervisors.md`, 「Its accounts on chat services」).
  pub accounts: Vec<(String, String)>,
}

/// The name tag of an agent whose registration names none: the policy's default made of its shown name.
pub fn default_name_tag(name: &str) -> String {
  receiver_policy::fill_marks(&receiver_policy::roads::ROADS.name_tag.default, &[("name", name)])
}

/// The name tag a line's words begin with among `tags`, each an agent's name and its tag, compared as written: the
/// longest that stands alone, followed by white space or by nothing, with the agent it names (docs/messages.md,
/// 「The archive」).
pub fn tag_beginning<'a>(tags: &'a [(String, String)], words: &str) -> Option<&'a (String, String)> {
  tags
    .iter()
    .filter(|(_, tag)| begins_with_tag(tag, words))
    .max_by_key(|(_, tag)| tag.len())
}

/// Whether `words` begin with the name tag `tag` standing alone, followed by white space or by nothing.
pub fn begins_with_tag(tag: &str, words: &str) -> bool {
  !tag.is_empty()
    && words
      .strip_prefix(tag)
      .is_some_and(|rest| rest.chars().next().is_none_or(char::is_whitespace))
}

/// `words` without the name tag `tag` they begin with and the one white space character after it, the line break
/// a send puts there.
pub fn untagged<'a>(tag: &str, words: &'a str) -> &'a str {
  let rest = words.strip_prefix(tag).unwrap_or(words);
  let mut after = rest.chars();

  match after.next() {
    Some(space) if space.is_whitespace() => after.as_str(),
    _ => rest,
  }
}

/// A message's words without the name tag `tag` its typed words `typed` begin with: taken off the front where the
/// words begin with it, else off the typed words where a placeholder the service wrote stands before them.
pub fn words_untagged(tag: &str, typed: &str, words: &str) -> String {
  if words.starts_with(tag) {
    return untagged(tag, words).to_owned();
  }

  match words.strip_suffix(typed) {
    Some(before) => format!("{before}{}", untagged(tag, typed)),
    None => words.to_owned(),
  }
}

/// The agents registered with the account each of a room's services answers it by, each beside the service's key:
/// the one whose words there go in the service's own voice. None where the agency's list cannot be read.
pub async fn service_holders(receiver: &Receiver, chat_id: i64) -> Result<Vec<(String, String)>, String> {
  let Ok(listed) = listed_designated(receiver).await else {
    return Ok(Vec::new());
  };
  let roads = receiver.roads();
  let mut holders = Vec::new();

  for key in roads.chats().names() {
    let Some(identity) = roads.room_of(key, chat_id).await?.flatten().and_then(|room| room.identity) else {
      continue;
    };

    holders.extend(
      listed
        .iter()
        .filter(|agent| agent.holds(key, identity))
        .map(|agent| (key.to_owned(), agent.name.clone())),
    );
  }

  Ok(holders)
}

/// Every registered agent's name tag, each with the agent's name, as the agency's list of agents is kept; none where
/// that list cannot be read.
pub async fn name_tags(receiver: &Receiver) -> Vec<(String, String)> {
  listed_designated(receiver)
    .await
    .map(|named| named.into_iter().map(|designated| (designated.name, designated.name_tag)).collect())
    .unwrap_or_default()
}

/// What an agent's words carry before them in the owner's own account, a line break after it: its registration's
/// name tag, else the default made of its name where the agency cannot be read (docs/receiver.md, 「A room's chat
/// providers」).
pub async fn prefix_of(receiver: &Receiver, agent: &str) -> String {
  let tag = match registered(receiver, agent).await {
    Ok(Some(designated)) => designated.name_tag,
    _ => default_name_tag(agent),
  };

  format!("{tag}\n")
}

/// The same prefix read off the name tags `name_tags` gives, each an agent's name and its tag.
pub fn prefix_in(tags: &[(String, String)], agent: &str) -> String {
  let tag = tags
    .iter()
    .find(|(name, _)| name == agent)
    .map_or_else(|| default_name_tag(agent), |(_, tag)| tag.clone());

  format!("{tag}\n")
}

/// The same prefix read off the agency's list of agents as it was answered, for what holds no receiver.
pub fn prefix_among(listed: Option<&Agents>, agent: &str) -> String {
  let tag = listed
    .and_then(|listed| listed.agents.iter().find(|one| one.name == agent))
    .map_or_else(|| default_name_tag(agent), |one| Designated::of(one, "").name_tag);

  format!("{tag}\n")
}

/// The account that owns an agent, as the agency's list registers it: the one its words go out in where they go in a
/// person's account (docs/receiver.md, 「A room's chat providers」); none where the list cannot be read or names none.
pub fn owner_among(listed: Option<&Agents>, agent: &str) -> Option<i64> {
  let one = listed?.agents.iter().find(|one| one.name == agent)?;

  Designated::of(one, "").owner_account
}

impl Designated {
  /// The agent as its registration gives it: its label and the words its row names, held as one line
  /// separated by commas; `default` is the name the default answerer setting holds.
  pub fn of(agent: &Agent, default: &str) -> Self {
    let words = text(&agent.row, "aliases").unwrap_or_default();
    let named = agent.label.clone().into_iter().chain(words.split(',').map(str::to_owned));

    Self {
      name: agent.name.clone(),
      call_names: named.map(trim).filter(|word| !word.is_empty()).collect(),
      window_seconds: count(&agent.row, "windowSeconds"),
      owner_account: count(&agent.row, "ownerAccount"),
      owner_unit: count(&agent.row, "ownerUnit"),
      bound_room: count(&agent.row, "boundRoom"),
      default_answerer: agent.name == default,
      name_tag: text(&agent.row, "nameTag")
        .map(trim)
        .filter(|tag| !tag.is_empty())
        .unwrap_or_else(|| default_name_tag(agent.label.as_deref().unwrap_or(&agent.name))),
      accounts: agent
        .row
        .get("accounts")
        .and_then(serde_json::Value::as_array)
        .map(|accounts| {
          accounts
            .iter()
            .filter_map(|one| {
              Some((one.get("service")?.as_str()?.to_owned(), one.get("number")?.as_str()?.to_owned()))
            })
            .collect()
        })
        .unwrap_or_default(),
    }
  }

  /// Whether one of its accounts is a member a room's chat service lists, by the service's key and the member's
  /// number.
  pub fn stands_among(&self, service: &str, members: &[i64]) -> bool {
    self.accounts.iter().any(|(key, number)| {
      key == service && number.parse::<i64>().is_ok_and(|number| members.contains(&number))
    })
  }

  /// Whether one of its accounts is the account numbered `number` on the chat service under `service`.
  pub fn holds(&self, service: &str, number: i64) -> bool {
    self.stands_among(service, &[number])
  }

  /// Whether the words call it: its label or one of its call names stands in them as a word, in either case
  /// (docs/wake.md, 「The names and the window」).
  pub fn called_by(&self, text: &str) -> bool {
    self.called_at(text).is_some()
  }

  /// Whether it may stand in the room: a supervisor of one room in that room alone, any other agent anywhere.
  pub fn may_stand_in(&self, room: i64) -> bool {
    self.bound_room.is_none_or(|own| own == room)
  }

  /// Where in the words it is first called, and by how long a name; none where the words do not call it.
  pub fn called_at(&self, text: &str) -> Option<(usize, usize)> {
    let lowered = text.to_lowercase();

    self
      .call_names
      .iter()
      .filter_map(|name| {
        let name = name.to_lowercase();

        word_at(&lowered, &name).map(|at| (at, name.len()))
      })
      .min_by_key(|(at, length)| (*at, std::cmp::Reverse(*length)))
  }

  /// Whether it answers the rooms that name nobody.
  pub fn answers_unnamed(&self) -> bool {
    self.default_answerer
  }
}

/// Whether `name` stands in `text` as a word: no letter right before it, and after it the end of the text, a
/// character that is no letter, or a Hangul letter, so a Korean particle may follow it.
pub fn names_word(text: &str, name: &str) -> bool {
  word_at(text, name).is_some()
}

// Where `name` first stands in `text` as a word.
fn word_at(text: &str, name: &str) -> Option<usize> {
  if name.is_empty() {
    return None;
  }

  text.match_indices(name).map(|(at, _)| at).find(|&at| {
    let before = text[..at].chars().next_back();
    let after = text[at + name.len()..].chars().next();

    !before.is_some_and(char::is_alphabetic)
      && !after.is_some_and(|next| next.is_alphabetic() && !holds_any(&SCRIPTS.hangul_letters, next))
  })
}

fn trim(word: String) -> String {
  word.trim().to_owned()
}

fn text(row: &Map<String, Value>, key: &str) -> Option<String> {
  row.get(key).and_then(|value| value.as_str()).map(|word| word.to_owned())
}

fn count(row: &Map<String, Value>, key: &str) -> Option<i64> {
  match row.get(key) {
    Some(value) => value.as_i64().or_else(|| value.as_bool().map(|on| if on { 1 } else { 0 })),
    None => None,
  }
}

/// Every awake agent, as the agency registers it, by name.
pub async fn awake(receiver: &Receiver) -> Result<Vec<Designated>, NotReceived> {
  Ok(
    listed(receiver)
      .await?
      .iter()
      .filter(|(_, _, awake)| *awake)
      .map(|(_, designated, _)| designated.clone())
      .collect(),
  )
}

/// How an agent's owner account stands (docs/wake.md, 「Who reaches the session」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Account {
  /// No account, or one that has not left: the agent is woken, whatever machine the account is bound to.
  Stands,
  /// The account has left: nothing wakes the agent again.
  Left,
}

/// How an agent's owner account stands. Every supervisor's session stands on this machine, so the machine an account
/// is bound to decides nothing; only an account that has left stops it. A web unit that cannot be asked leaves the
/// account standing.
pub async fn account_of(receiver: &Receiver, agent: &str) -> Account {
  let account = match registered(receiver, agent).await {
    Ok(Some(designated)) => designated.owner_account,
    _ => None,
  };
  let Some(account) = account else { return Account::Stands };

  match receiver.units.web.node_of(&account.to_string()).await {
    Ok(node) if node.left => Account::Left,
    Ok(_) => Account::Stands,
    Err(why) => {
      eprintln!("whether account {account} has left could not be read, so {agent} stands: {why}");
      Account::Stands
    }
  }
}

/// Whether an agent's owner account stands, so the agent is woken.
pub async fn account_stands(receiver: &Receiver, agent: &str) -> bool {
  account_of(receiver, agent).await == Account::Stands
}

/// The agent as the agency registers it, awake or not, by name; none where no row names it.
pub async fn registered(receiver: &Receiver, name: &str) -> Result<Option<Designated>, NotReceived> {
  Ok(
    listed(receiver)
      .await?
      .iter()
      .find(|(agent, _, _)| agent == name)
      .map(|(_, designated, _)| designated.clone()),
  )
}

/// The one room the agent is bound to; none for an agent bound to none, and for a name the agency registers no
/// supervisor under.
pub async fn bound_room(receiver: &Receiver, name: &str) -> Result<Option<i64>, NotReceived> {
  Ok(registered(receiver, name).await?.and_then(|agent| agent.bound_room))
}

/// Every agent the agency registers, awake or not, in its designated form, by name.
pub async fn listed_designated(receiver: &Receiver) -> Result<Vec<Designated>, NotReceived> {
  Ok(listed(receiver).await?.into_iter().map(|(_, designated, _)| designated).collect())
}

/// Every agent the agency registers, awake or not, each by name with its designated form and whether it is
/// awake.
async fn listed(receiver: &Receiver) -> Result<Vec<(String, Designated, bool)>, NotReceived> {
  let listed: Agents = receiver.agents().await.map_err(NotReceived::from)?;
  let default = receiver.default_answerer();
  let mut agents = listed
    .agents
    .iter()
    .map(|agent| (agent.name.clone(), Designated::of(agent, &default), agent.awake))
    .collect::<Vec<(String, Designated, bool)>>();

  agents.sort_by(|one, other| one.0.cmp(&other.0));

  Ok(agents)
}

/// The agent that answers the rooms that name nobody: the one the default answerer setting names, as the agency
/// registers it where it is awake, and otherwise by its name alone, called by nothing and keeping no window.
pub async fn default_designated(receiver: &Receiver) -> Result<Designated, NotReceived> {
  Ok(
    awake(receiver)
      .await?
      .iter()
      .find(|agent| agent.default_answerer)
      .cloned()
      .unwrap_or_else(|| Designated {
        accounts: Vec::new(),
        name_tag: default_name_tag(&receiver.default_answerer()),
        name: receiver.default_answerer(),
        call_names: Vec::new(),
        window_seconds: None,
        owner_account: None,
        owner_unit: None,
        bound_room: None,
        default_answerer: true,
      }),
  )
}

/// A room's leaders (docs/api.md, 「Rooms」): the accounts that own one of its named agents, each once, in order.
pub fn leaders_of(named: &[Designated]) -> Vec<i64> {
  let mut leaders: Vec<i64> = named.iter().filter_map(|agent| agent.owner_account).collect();

  leaders.sort_unstable();
  leaders.dedup();
  leaders
}

/// The organisation units that lead a room (docs/receiver.md, 「Who governs a room」): those its named agents are
/// filed under, each once, in order.
pub fn leading_units(named: &[Designated]) -> Vec<i64> {
  let mut units: Vec<i64> = named.iter().filter_map(|agent| agent.owner_unit).collect();

  units.sort_unstable();
  units.dedup();
  units
}

/// The account a send into a room goes out in, of the room's named agents (docs/receiver.md, 「A room's chat
/// providers」): the account of the agent the send speaks as where it is one of them and names one, else the one
/// leader of a room that has exactly one, and none otherwise.
pub fn sending_account(named: &[Designated], speaker: Option<&str>) -> Option<i64> {
  let speaking = speaker.and_then(|speaker| named.iter().find(|agent| agent.name == speaker));

  if let Some(account) = speaking.and_then(|agent| agent.owner_account) {
    return Some(account);
  }

  match leaders_of(named).as_slice() {
    [only] => Some(*only),
    _ => None,
  }
}

/// The agency's list of agents as the receiver keeps it for a moment (docs/receiver.md, 「What is kept for a
/// moment」), and the account each send goes out in, read from the room's leaders over that list. Where the list
/// or the room's record cannot be read, a send names no account, and the journal says why.
pub struct Leaders {
  db: DatabaseConnection,
  agency: Arc<dyn Agency>,
  agents: Kept<(), Agents>,
}

impl Leaders {
  /// The leaders read from the receiver's store and the agency, the agency's list kept for `span`.
  pub fn new(db: DatabaseConnection, agency: Arc<dyn Agency>, span: Duration) -> Self {
    Self {
      db,
      agency,
      agents: Kept::new(span),
    }
  }

  /// Every agent the agency registers, awake or not, as the agency last answered within the span, and asked of it
  /// where it has not.
  pub async fn agents(&self) -> Answer<Agents> {
    if let Some(kept) = self.agents.get(&()) {
      return Ok(kept);
    }

    let listed = self.agency.supervisors().await?;

    self.agents.keep((), listed.clone());

    Ok(listed)
  }

  /// The kept list let go, so the next read asks the agency.
  pub fn forget(&self) {
    self.agents.forget(|_| true);
  }
}

impl RecordPrivacy for Leaders {
  fn private_to<'a>(&'a self, chat_id: i64) -> BoxFuture<'a, RecordPrivate> {
    Box::pin(async move {
      let sealed = |why: String| {
        eprintln!("chat {chat_id}: whose private room it is could not be read, so it is sealed: {why}");
        RecordPrivate::Sealed
      };
      // Whose private room it is is the record's own row alone, never what the agency lists now.
      let account = match crate::accounts::kept_privacy(&self.db, chat_id).await {
        Ok(Some(Privacy::Of(account))) => account,
        Ok(Some(Privacy::Sealed)) => return RecordPrivate::Sealed,
        Ok(Some(Privacy::Shared) | None) => return RecordPrivate::Shared,
        Err(why) => return sealed(why.detail),
      };

      match crate::accounts::identity_of(&self.db, account).await {
        Ok(Some(person)) => RecordPrivate::To(person),
        Ok(None) => RecordPrivate::Sealed,
        Err(why) => sealed(why.detail),
      }
    })
  }
}

impl SendingAccount for Leaders {
  fn of<'a>(&'a self, chat_id: i64, speaker: Option<&'a str>) -> BoxFuture<'a, Option<i64>> {
    Box::pin(async move {
      let named = match self.agents().await {
        Ok(listed) => {
          let awake: Vec<Designated> = listed
            .agents
            .iter()
            .filter(|agent| agent.awake)
            .map(|agent| Designated::of(agent, ""))
            .collect();

          named_among(&self.db, chat_id, &awake).await.map_err(|why| why.to_string())
        }
        Err(why) => Err(why.to_string()),
      };

      match named {
        Ok(named) => sending_account(&named, speaker),
        Err(why) => {
          eprintln!(
            "chat {chat_id}: a send names no account, since the room's leaders could not be read: {why}"
          );
          None
        }
      }
    })
  }
}

/// The awake agents a room records as its answerers; none where it names nobody.
pub async fn named_designated(
  receiver: &Receiver,
  chat_id: i64,
  asked: Asked,
) -> Result<Vec<Designated>, NotReceived> {
  let (answerers, unread) = named_if_read(receiver, chat_id, asked).await?;

  all_read(chat_id, &unread)?;

  Ok(answerers)
}

// The awake agents a room records as its answerers, and the names of those whose standing in it by their account was
// not read, as `Accounted` tells them.
async fn named_if_read(
  receiver: &Receiver,
  chat_id: i64,
  asked: Asked,
) -> Result<(Vec<Designated>, Vec<String>), NotReceived> {
  let awake = awake(receiver).await?;
  let mut answerers = named_among(receiver.db(), chat_id, &awake).await?;
  let accounted = accounts_in(receiver, chat_id, &awake, asked).await?;
  let mut unread = accounted.unread;

  unread.retain(|name| !answerers.iter().any(|one| one.name == *name));

  // A supervisor whose account stands in the room answers it beside the ones it names.
  for agent in accounted.standing {
    if !answerers.iter().any(|one| one.name == agent.name) {
      answerers.push(agent);
    }
  }

  // One the room turned off stands in it and answers nothing there.
  let off = turned_off(receiver.db(), chat_id).await?;

  answerers.retain(|agent| !off.contains(&agent.name));
  unread.retain(|name| !off.contains(name));

  Ok((answerers, unread))
}

// An error naming the agents whose standing in the room was not read, where there are any.
fn all_read(chat_id: i64, unread: &[String]) -> Result<(), String> {
  if unread.is_empty() {
    return Ok(());
  }

  Err(format!(
    "room {chat_id}: whether the accounts of {} stand in it was not read, since its road listed no members",
    unread.join(", ")
  ))
}

/// The supervisors a room turned off, each standing in it, named or by its account, and answering nothing there
/// (docs/wake.md, 「Who reaches the session」).
pub async fn turned_off(db: &DatabaseConnection, chat_id: i64) -> Result<Vec<String>, NotReceived> {
  let rows = crate::all(
    db,
    r#"SELECT "supervisor" FROM "room_supervisors_off" WHERE "chat_id" = $1 ORDER BY "supervisor""#,
    vec![chat_id.into()],
  )
  .await
  .map_err(NotReceived::from)?;

  Ok(rows.iter().filter_map(|row| row.try_get::<String>("", "supervisor").ok()).collect())
}

/// A supervisor turned off in a room, or on again.
pub async fn turn(
  db: &DatabaseConnection,
  chat_id: i64,
  supervisor: &str,
  on: bool,
) -> Result<(), crate::Fault> {
  if on {
    crate::run(
      db,
      r#"DELETE FROM "room_supervisors_off" WHERE "chat_id" = $1 AND "supervisor" = $2"#,
      vec![chat_id.into(), supervisor.into()],
    )
    .await?;
  } else {
    crate::run(
      db,
      r#"INSERT INTO "room_supervisors_off" ("chat_id", "supervisor") VALUES ($1, $2) ON CONFLICT DO NOTHING"#,
      vec![chat_id.into(), supervisor.into()],
    )
    .await?;
  }

  Ok(())
}

/// Of the awake agents given, those a room records as its answerers; none where it names nobody. A read that
/// walks many rooms reads the awake agents once and hands them to each room.
pub async fn named_among(
  db: &DatabaseConnection,
  chat_id: i64,
  awake: &[Designated],
) -> Result<Vec<Designated>, NotReceived> {
  let rows = all(
    db,
    r#"SELECT "supervisor" FROM "room_supervisors" WHERE "chat_id" = $1 ORDER BY "supervisor""#,
    vec![chat_id.into()],
  )
  .await?;
  let named: Vec<String> = rows
    .iter()
    .map(|row| row.try_get::<String>("", "supervisor"))
    .collect::<Result<_, _>>()?;

  Ok(
    awake
      .iter()
      .filter(|agent| named.contains(&agent.name) && agent.may_stand_in(chat_id))
      .cloned()
      .collect(),
  )
}

/// What the chat service under `road` lists of a room's members: the last listing kept in the store answers at
/// once, and the listing itself is asked beside this call, once a span for the room and once at a time
/// (docs/receiver.md, 「A listing is read beside the call」). None where the configuration lists no such road.
pub async fn members_on(
  receiver: &Receiver,
  road: &str,
  chat_id: i64,
  asked: Asked,
  wait: Duration,
) -> Option<Read<bmo_chat_client::ChatMembers>> {
  let service = receiver.roads().chats().road(road).cloned()?;
  let subject = format!("room {chat_id}");
  let spans = receiver.listings().spans().clone();

  Some(
    receiver
      .listings()
      .read(
        crate::listings::Asking {
          key: "members",
          said: "the members",
          road,
          subject: &subject,
          through: None,
          room: Some(chat_id),
          asked,
          span: spans.members,
          wait,
        },
        service,
        move |service| Box::pin(async move { service.members(chat_id).await }),
      )
      .await,
  )
}

/// The room's own road and what it lists of its members; none where the room stands on no chat service.
pub async fn members_of(
  receiver: &Receiver,
  chat_id: i64,
  asked: Asked,
  wait: Duration,
) -> Result<Option<(String, Read<bmo_chat_client::ChatMembers>)>, String> {
  let Some(crate::roads::Road::Service(key)) = receiver.roads().own(chat_id).await? else {
    return Ok(None);
  };

  Ok(members_on(receiver, &key, chat_id, asked, wait).await.map(|listed| (key, listed)))
}

/// The two people a room's last kept member list holds, in the order the road lists them, where it holds exactly two
/// and each has a number: who a one-to-one on a chat service is between. It reads the store alone and asks no chat
/// service, so a screen drawing every room costs the services nothing. None for a room of any other count, a
/// listing never kept or no longer standing, and a room on no chat service.
pub async fn kept_pair(receiver: &Receiver, chat_id: i64) -> Result<Option<[i64; 2]>, String> {
  let Some(crate::roads::Road::Service(key)) = receiver.roads().own(chat_id).await? else {
    return Ok(None);
  };
  let Some(members) = receiver
    .listings()
    .standing::<bmo_chat_client::ChatMembers>("members", &key, &format!("room {chat_id}"))
    .await
  else {
    return Ok(None);
  };

  Ok(match members.members.as_slice() {
    [one, other] => one
      .person
      .zip(other.person)
      .map(|(one, other)| [one, other])
      .filter(|[one, other]| one != other),
    _ => None,
  })
}

/// The room's chat service and the numbers of the members it lists, read off what it last listed. Where no listing
/// answers, only a reading that carries words into the room — the wake, and the send answering it — reads the room
/// off its own record, so a first message there is not lost and the answer goes out in the account that woke: what
/// the record names leads no room, governs none and reads none. It calls nobody in once a listing has stood and its
/// road has gone quiet past the bound the policy names, nor where the road refuses to list them
/// (docs/wake.md, 「Who reaches the session」).
pub async fn room_members(
  receiver: &Receiver,
  chat_id: i64,
  asked: Asked,
) -> Result<Option<(String, Vec<i64>)>, String> {
  let Some((key, listed)) = members_of(receiver, chat_id, asked, receiver.listings().spans().first).await?
  else {
    return Ok(None);
  };

  let carries_words_in = asked.holds() == Holds::Record;

  Ok(match listed {
    Read::Listed(members, _) => Some((key, numbers_of(&members))),
    // Only a reading that carries words into the room, and only where the road never refused the listing, reads it
    // off its own record.
    Read::Pending if carries_words_in => Some((key.clone(), record_names(receiver, chat_id, &key).await)),
    Read::Failed(denial) if carries_words_in && !denial.lasting() => {
      Some((key.clone(), record_names(receiver, chat_id, &key).await))
    }
    // A road that refuses to list, and a listing whose road has gone quiet past its bound, call nobody in, and no
    // other reading reads a room off its own record.
    Read::Failed(_) | Read::Pending | Read::Aged => None,
  })
}

/// The people the room's own record keeps words of on `road`: who the receiver knows handed words over there, which
/// is wider than the members the road lists, since it holds whoever left. It answers a reading that carries words
/// into a room whose members were never listed — the wake and the send — and gives nobody the leading, the
/// governing or the reading of a room.
async fn record_names(receiver: &Receiver, chat_id: i64, road: &str) -> Vec<i64> {
  crate::receiver::reads::senders_on(receiver.db(), chat_id, road)
    .await
    .unwrap_or_else(|why| {
      eprintln!("bmo-receiver: room {chat_id}: who its record names there was not read: {}", why.detail);

      Vec::new()
    })
}

/// The numbers of the people a road listed, each once, in order.
pub fn numbers_of(members: &bmo_chat_client::ChatMembers) -> Vec<i64> {
  let mut people: Vec<i64> = members.members.iter().filter_map(|member| member.person).collect();

  people.sort_unstable();
  people.dedup();
  people
}

/// Whether an agent's own account stands in a room: none where the agent holds no account at all, so its words go
/// as they always have; else whether one of its accounts is among the room's members (docs/wake.md, 「Who reaches
/// the session」). To a receiver reading strictly, members the road did not list are an error where the agent holds an
/// account on it.
pub async fn account_in_room(
  receiver: &Receiver,
  agent: &str,
  chat_id: i64,
  asked: Asked,
) -> Result<Option<bool>, String> {
  let Some(designated) = registered(receiver, agent).await.ok().flatten() else {
    return Ok(None);
  };

  if designated.accounts.is_empty() {
    return Ok(None);
  }

  let listed = if receiver.roads().is_strict() {
    match members_if_read(receiver, chat_id, asked).await? {
      Some((service, None)) if designated.accounts.iter().any(|(held, _)| *held == service) => {
        return Err(format!("room {chat_id}: whether {agent}'s own account stands there was not read"));
      }
      listed => listed.map(|(service, members)| (service, members.unwrap_or_default())),
    }
  } else {
    room_members(receiver, chat_id, asked).await?
  };
  let Some((service, members)) = listed else {
    return Ok(None);
  };

  Ok(Some(designated.stands_among(&service, &members)))
}

/// Of the awake agents given, those with an account standing among a room's members on its chat service: inviting
/// the account called the supervisor in (docs/wake.md, 「Who reaches the session」). Where the receiver reads
/// strictly, members the road did not list are an error while one of the agents holds an account there.
pub async fn accounted_in(
  receiver: &Receiver,
  chat_id: i64,
  awake: &[Designated],
  asked: Asked,
) -> Result<Vec<Designated>, String> {
  let Accounted { standing, unread } = accounts_in(receiver, chat_id, awake, asked).await?;

  all_read(chat_id, &unread)?;

  Ok(standing)
}

// The agents whose own account may call them into a room.
#[derive(Default)]
struct Accounted {
  // Those whose account stands among the room's members.
  standing: Vec<Designated>,
  // The names of those holding an account on the room's chat service while its members were not read; none but where
  // the receiver reads strictly.
  unread: Vec<String>,
}

async fn accounts_in(
  receiver: &Receiver,
  chat_id: i64,
  awake: &[Designated],
  asked: Asked,
) -> Result<Accounted, String> {
  if !awake.iter().any(|agent| !agent.accounts.is_empty()) {
    return Ok(Accounted::default());
  }

  let listed = if receiver.roads().is_strict() {
    members_if_read(receiver, chat_id, asked).await?
  } else {
    room_members(receiver, chat_id, asked)
      .await?
      .map(|(service, members)| (service, Some(members)))
  };
  let Some((service, members)) = listed else {
    return Ok(Accounted::default());
  };
  // In a one-to-one the service's own account, the room's identity, is in every person's private chat with it, so
  // the agent registered with it is called by nobody there: the person's own supervisor or the default answerer
  // answers it as ever.
  let facts = receiver.roads().room_facts(chat_id).await?;
  let service_own = facts.identity.filter(|_| facts.one_to_one());
  let callable = awake
    .iter()
    .filter(|agent| agent.bound_room.is_none())
    .filter(|agent| !service_own.is_some_and(|identity| agent.holds(&service, identity)));

  Ok(match members {
    Some(members) => Accounted {
      standing: callable.filter(|agent| agent.stands_among(&service, &members)).cloned().collect(),
      unread: vec![],
    },
    None => Accounted {
      standing: vec![],
      unread: callable
        .filter(|agent| agent.accounts.iter().any(|(key, _)| *key == service))
        .map(|agent| agent.name.clone())
        .collect(),
    },
  })
}

// The room's chat service and the numbers of the members it lists, none within where the service has not answered
// who they are; none at all where the room is on no chat service or its service refuses to list them.
async fn members_if_read(
  receiver: &Receiver,
  chat_id: i64,
  asked: Asked,
) -> Result<Option<(String, Option<Vec<i64>>)>, String> {
  let Some((key, listed)) = members_of(receiver, chat_id, asked, receiver.listings().spans().first).await?
  else {
    return Ok(None);
  };

  Ok(match listed {
    Read::Listed(members, _) => Some((key, Some(numbers_of(&members)))),
    Read::Failed(denial) if denial.lasting() => None,
    Read::Failed(_) | Read::Pending | Read::Aged => Some((key, None)),
  })
}

/// Who answers in a room, and whether one of them answers it alone: the awake agents the room records as its
/// answerers or whose messenger account carries it; where it records none, the supervisor the room's private person
/// owns where one stands, and otherwise the platform's own BMO, the receiver's configured agent, whose account is the
/// road's own voice that carries the owner's private chat and every room no other account carries. No setting moves
/// it. A room that records none is answered alone where it is the owner's private chat or a user's own
/// private chat. Where whose private room it is cannot be read, it is answered as no user's own.
pub async fn room_designated(
  receiver: &Receiver,
  chat_id: i64,
  room: Room,
  asked: Asked,
) -> Result<(Vec<Designated>, bool), NotReceived> {
  let answerers = named_designated(receiver, chat_id, asked).await?;

  designated_with(receiver, chat_id, room, answerers, one_to_one_user(receiver, room)).await
}

/// Who answers in a room, as `room_designated` answers it, but an error where whose private room it is decides and
/// cannot be read: for a caller that lets something go for an agent that answers the room no more. Beside them, the
/// names of the agents of which it was not read whether they answer it by an account standing there, which a
/// receiver reading strictly alone tells (`Receiver::strictly`); where they alone could answer the room, an error.
pub async fn room_designated_if_read(
  receiver: &Receiver,
  chat_id: i64,
  room: Room,
  asked: Asked,
) -> Result<(Vec<Designated>, Vec<String>), NotReceived> {
  let (answerers, unread) = named_if_read(receiver, chat_id, asked).await?;

  if answerers.is_empty() {
    all_read(chat_id, &unread)?;
  }

  let private = read_one_to_one_user(receiver, room);
  let (answerers, _) = designated_with(receiver, chat_id, room, answerers, private).await?;

  Ok((answerers, unread))
}

// Who answers in a room, `answerers` being those it records and `private` answering the user whose private room it
// is, awaited only where it records none.
async fn designated_with(
  receiver: &Receiver,
  chat_id: i64,
  room: Room,
  answerers: Vec<Designated>,
  private: impl Future<Output = Result<Option<String>, NotReceived>>,
) -> Result<(Vec<Designated>, bool), NotReceived> {
  if !answerers.is_empty() {
    if group_room(room) {
      said_group_answerer(
        chat_id,
        &answerers,
        "the supervisors the room names or whose accounts stand in it",
      );
    }

    // A one-to-one answers its one answerer alone, as a one-to-one with a supervisor's own account does, and a room on
    // the record alone answers alone where it names one supervisor and nobody else answers it. A chat service's group
    // room is never answered alone, whoever it names: words there wake on a call, a reply or an open window
    // (docs/wake.md, 「Who reaches the session」), and a supervisor its account called into a group is called by name
    // as the default answerer of a group room is.
    let off = turned_off(receiver.db(), chat_id).await?;
    let named = named_among(receiver.db(), chat_id, &awake(receiver).await?).await?;
    let service_group = group_room(room) && on_chat_service(receiver, chat_id).await?;
    let alone = answerers.len() == 1
      && (room.one_to_one()
        || (!service_group && named.iter().filter(|agent| !off.contains(&agent.name)).count() == 1));

    return Ok((answerers, alone));
  }

  // A room whose supervisors are all turned off is answered by nobody, never by the default answerer in their
  // place.
  if !turned_off(receiver.db(), chat_id).await?.is_empty() {
    return Ok((Vec::new(), false));
  }

  let private = private.await?;

  if let Some(user) = private.as_deref() {
    if let Some(owner) = owned_by(receiver, user).await? {
      return Ok((vec![owner], true));
    }

    said_fallback(chat_id, user);
  }

  let alone = private.is_some();

  // A chat service's group room that names nobody and holds no supervisor's account is answered by nobody: the
  // default answerer would answer a room nobody called it into, which a room is kept from by naming nobody
  // (docs/wake.md, 「Who reaches the session」).
  if group_room(room) && on_chat_service(receiver, chat_id).await? {
    said_group_answerer(chat_id, &[], "nobody: it names no supervisor and holds no supervisor's account");

    return Ok((Vec::new(), false));
  }

  let default = default_designated(receiver).await?;

  if group_room(room) {
    said_group_answerer(chat_id, std::slice::from_ref(&default), "the default answerer");
  }

  Ok((vec![default], alone))
}

/// Whether a room stands on a chat service, its own road being one rather than the record alone.
pub async fn on_chat_service(receiver: &Receiver, chat_id: i64) -> Result<bool, String> {
  Ok(matches!(receiver.roads().own(chat_id).await?, Some(crate::roads::Road::Service(_))))
}

/// Whether a room is a group room: no one-to-one with a person.
pub fn group_room(room: Room) -> bool {
  !room.one_to_one()
}

// The group rooms whose answerer the journal last named, so a change of it is said once more.
static ANSWERED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<(i64, String)>>> =
  std::sync::LazyLock::new(Default::default);

/// The journal's line naming the BMO a group room is answered by, said once for the room and the answerer.
fn said_group_answerer(chat_id: i64, answerers: &[Designated], whose: &str) {
  let names = answerers.iter().map(|agent| agent.name.clone()).collect::<Vec<String>>().join(", ");
  let first = ANSWERED
    .lock()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .insert((chat_id, format!("{names}:{whose}")));

  if first {
    println!("bmo-receiver: chat {chat_id}: the group room is answered by {names} ({whose})");
  }
}

/// The supervisor a room's own private person owns, where the room is a user's one-to-one with the road's own
/// voice and one of that user's supervisors is awake; none where the room is no one's own private chat or its
/// person owns none.
pub async fn private_answerer(
  receiver: &Receiver,
  chat_id: i64,
) -> Result<Option<Designated>, NotReceived> {
  let room = receiver.roads().room_facts(chat_id).await?;
  let Some(user) = one_to_one_user(receiver, room).await? else {
    return Ok(None);
  };

  owned_by(receiver, &user).await
}

/// The user the account model links to the person a room is a one-to-one with, where its road says it is one; none,
/// with the journal told, where the web unit cannot be asked.
async fn one_to_one_user(receiver: &Receiver, room: Room) -> Result<Option<String>, NotReceived> {
  Ok(asked("whose user the sender is", read_one_to_one_user(receiver, room).await).flatten())
}

// The user `one_to_one_user` answers, or why the web unit could not say.
async fn read_one_to_one_user(receiver: &Receiver, room: Room) -> Result<Option<String>, NotReceived> {
  let Some(person) = room.private_to else {
    return Ok(None);
  };

  receiver.units.web.user_of_sender(person).await.map_err(NotReceived::from)
}

/// The awake supervisor whose registration names `user` as its owner, a supervisor of one room left out; the
/// first by name where more than one does.
pub async fn owned_by(receiver: &Receiver, user: &str) -> Result<Option<Designated>, NotReceived> {
  let Ok(account) = user.trim().parse::<i64>() else {
    return Ok(None);
  };

  Ok(
    awake(receiver)
      .await?
      .into_iter()
      .find(|agent| agent.owner_account == Some(account) && agent.bound_room.is_none()),
  )
}

// The rooms whose private person owned no awake supervisor, so the journal says it once for each.
static UNOWNED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<i64>>> =
  std::sync::LazyLock::new(Default::default);

/// The journal's line that a private room's person owns no awake supervisor, so the default answerer answers
/// the room as it did before, said once for the room.
fn said_fallback(chat_id: i64, user: &str) {
  let first = UNOWNED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(chat_id);

  if first {
    println!(
      "bmo-receiver: chat {chat_id}: the user {user} of the private room owns no awake supervisor, so the default answerer answers it"
    );
  }
}

/// Whether an agent answers in a room: a room that names it among its awake answerers; for a room that names
/// nobody, the supervisor its private person owns where one stands, and otherwise the default answerer.
pub async fn answers(
  receiver: &Receiver,
  agent: &str,
  chat_id: i64,
  asked: Asked,
) -> Result<bool, NotReceived> {
  let named = named_designated(receiver, chat_id, asked).await?;

  if named.is_empty() {
    if let Some(owner) = private_answerer(receiver, chat_id).await? {
      return Ok(owner.name == agent);
    }

    if unanswered_group(receiver, chat_id).await? {
      return Ok(false);
    }

    return Ok(default_designated(receiver).await?.name == agent);
  }

  Ok(named.iter().any(|one| one.name == agent))
}

/// Whether the agent takes what is queued for a room: it answers the room, or it is the default answerer of a room
/// that names nobody and is linked to a program it serves.
pub async fn takes(
  receiver: &Receiver,
  agent: &str,
  chat_id: i64,
  asked: Asked,
) -> Result<bool, NotReceived> {
  if answers(receiver, agent, chat_id, asked).await? {
    return Ok(true);
  }

  let link = crate::roads::program_room::in_effect(receiver.db(), agent, chat_id)
    .await
    .map_err(NotReceived::Store)?;

  if link.is_none() || !named_designated(receiver, chat_id, asked).await?.is_empty() {
    return Ok(false);
  }

  Ok(default_designated(receiver).await?.name == agent)
}

// Whether a room naming nobody is a chat service's group room, which nobody answers then.
async fn unanswered_group(receiver: &Receiver, chat_id: i64) -> Result<bool, NotReceived> {
  let room = receiver.roads().room_facts(chat_id).await?;

  Ok(group_room(room) && on_chat_service(receiver, chat_id).await?)
}

/// The first of the rooms given, in their order, that the agent answers; none where it answers none of them.
pub async fn first_answered(
  receiver: &Receiver,
  agent: &str,
  rooms: &[i64],
  asked: Asked,
) -> Result<Option<i64>, NotReceived> {
  for &room in rooms {
    if answers(receiver, agent, room, asked).await? {
      return Ok(Some(room));
    }
  }

  Ok(None)
}

/// The rooms that name a supervisor among their answerers, by number, whether it is turned off there or not.
pub async fn rooms_naming(db: &DatabaseConnection, agent: &str) -> Result<Vec<i64>, NotReceived> {
  let rows = all(
    db,
    r#"SELECT "chat_id" FROM "room_supervisors" WHERE "supervisor" = $1 ORDER BY "chat_id""#,
    vec![agent.into()],
  )
  .await
  .map_err(NotReceived::from)?;

  Ok(rows.iter().filter_map(|row| row.try_get::<i64>("", "chat_id").ok()).collect())
}

/// The first agent a room records as its answerer, where it records one; none where it records nobody.
pub async fn answerer(
  receiver: &Receiver,
  chat_id: i64,
  asked: Asked,
) -> Result<Option<String>, NotReceived> {
  Ok(
    named_designated(receiver, chat_id, asked)
      .await?
      .first()
      .map(|agent| agent.name.clone()),
  )
}

/// The agent that says the system's own lines in a room (docs/voiced-notices.md, 「The rule」): the first
/// supervisor the room names where it names none of the default answerer's, the supervisor a private room's
/// person owns where one stands, and otherwise the default answerer.
pub async fn voice_of(receiver: &Receiver, chat_id: i64, asked: Asked) -> Result<String, NotReceived> {
  let default = default_designated(receiver).await?;
  let named: Vec<String> = named_designated(receiver, chat_id, asked)
    .await?
    .iter()
    .map(|agent| agent.name.clone())
    .collect();

  if let Some(first) = named.first() {
    return Ok(if named.contains(&default.name) { default.name } else { first.clone() });
  }

  Ok(match private_answerer(receiver, chat_id).await? {
    Some(owner) => owner.name,
    None => default.name,
  })
}

/// The sender number an agent's words are filed under in a room. For the agent registered with the account the
/// room's road answers the room by, the road's own voice, it is that identity; so it is for the default answerer,
/// whose words in a room read through a person's account share that person's number, the room's identity. An
/// answer said on another road there is filed under the number that road gave the agent, not the one a console
/// gave it for its own rooms. Every other agent's, and theirs where the road names no identity, is the number the
/// road gave it.
pub async fn own_number(
  receiver: &Receiver,
  agent: &Designated,
  via: &str,
  identity: Option<i64>,
) -> Result<Option<i64>, NotReceived> {
  if let Some(identity) = identity.filter(|identity| agent.holds(via, *identity) || agent.answers_unnamed())
  {
    return Ok(Some(identity));
  }

  let given = one(
    receiver.db(),
    r#"SELECT "sender_id" FROM "provider_users" WHERE "provider" = $1 AND "user_id" = $2"#,
    vec![via.into(), agent.name.clone().into()],
  )
  .await?;

  Ok(given.map(|row| row.try_get("", "sender_id")).transpose()?)
}

/// The sender an agent's newest own words in a room's record are archived under, whatever road carried them; none
/// where the record holds no words of the agent's there.
pub async fn archived_number(
  db: &DatabaseConnection,
  chat_id: i64,
  agent: &str,
) -> Result<Option<i64>, NotReceived> {
  let row = one(
    db,
    r#"SELECT "sender_id" FROM "messages" WHERE "chat_id" = $1 AND "agent_name" = $2 AND "sender_id" IS NOT NULL
       ORDER BY "sent_at" DESC, "message_id" DESC LIMIT 1"#,
    vec![chat_id.into(), agent.into()],
  )
  .await?;

  Ok(row.map(|row| row.try_get("", "sender_id")).transpose()?)
}

/// The sender the agent's own words stand under in a room: the number the room's road gave it, else the one its
/// newest own words in the room's record are archived under; none where neither is.
pub async fn number_in(receiver: &Receiver, chat_id: i64, agent: &str) -> Result<Option<i64>, NotReceived> {
  let designated = registered(receiver, agent).await?;
  let given = match (&designated, receiver.roads().room_road(chat_id).await?) {
    (Some(designated), Some(road)) => {
      let identity = receiver.roads().identity_in(chat_id).await?;

      own_number(receiver, designated, &road, identity).await?
    }
    _ => None,
  };

  match given {
    Some(number) => Ok(Some(number)),
    None => archived_number(receiver.db(), chat_id, agent).await,
  }
}

/// Whether a message of a room's record holds an agent's own words (docs/wake.md, 「Who reaches the session」):
/// the row names the agent whose words it keeps, the one decision having written its verdict there
/// (`docs/messages.md`, 「The archive」). A sender's number says nothing of it: in a room read through a person's
/// account the person's lines and the agent's share one number.
pub async fn holds_own(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  agent: &str,
) -> Result<bool, NotReceived> {
  let row = one(
    db,
    r#"SELECT 1 AS "one" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2 AND "agent_name" = $3"#,
    vec![chat_id.into(), message_id.into(), agent.into()],
  )
  .await?;

  Ok(row.is_some())
}

/// Whether a message of a room's record holds any agent's words: its row names one.
pub async fn holds_agents(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
) -> Result<bool, NotReceived> {
  let row = one(
    db,
    r#"SELECT 1 AS "one" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2 AND "agent_name" IS NOT NULL"#,
    vec![chat_id.into(), message_id.into()],
  )
  .await?;

  Ok(row.is_some())
}

/// When an agent's window in a room closes, in epoch milliseconds; zero where none was opened.
pub async fn window_until(db: &DatabaseConnection, chat_id: i64, agent: &str) -> Result<i64, NotReceived> {
  let row = one(
    db,
    r#"SELECT "open_until" FROM "room_windows" WHERE "chat_id" = $1 AND "agent" = $2"#,
    vec![chat_id.into(), agent.into()],
  )
  .await?;

  Ok(row.map(|row| row.try_get("", "open_until")).transpose()?.unwrap_or(0))
}

/// An agent's window in a room watched to its end: once `until` passes, where it still stands as the window's end,
/// the room's screens are told the window closed then (docs/wake.md, 「The names and the window」). An end moved
/// meanwhile is another end, watched by whoever moved it. The watch runs on its own; its handle ends once it has
/// told the close or found the end moved.
pub fn watch_window(receiver: &Receiver, chat_id: i64, agent: &str, until: i64) -> JoinHandle<()> {
  let receiver = receiver.clone();
  let agent = agent.to_owned();

  tokio::spawn(async move {
    tokio::time::sleep(Duration::from_millis(u64::try_from(until - now_ms()).unwrap_or(0))).await;

    if window_until(receiver.db(), chat_id, &agent).await.ok() == Some(until) {
      receiver.news().window_closed(chat_id, &agent, until);
    }
  })
}

/// Every window end the database holds still to come, watched as the receiver starts.
pub async fn watch_windows(receiver: &Receiver) -> Result<(), NotReceived> {
  watch_windows_after(receiver, now_ms()).await.map(drop)
}

/// Every window end the database holds past `after`, in epoch milliseconds, watched; each watch's handle, in no
/// particular order.
pub async fn watch_windows_after(
  receiver: &Receiver,
  after: i64,
) -> Result<Vec<JoinHandle<()>>, NotReceived> {
  let rows = all(
    receiver.db(),
    r#"SELECT "chat_id", "agent", "open_until" FROM "room_windows" WHERE "open_until" > $1"#,
    vec![after.into()],
  )
  .await?;
  let mut watches = vec![];

  for row in rows {
    watches.push(watch_window(
      receiver,
      row.try_get("", "chat_id")?,
      &row.try_get::<String>("", "agent")?,
      row.try_get("", "open_until")?,
    ));
  }

  Ok(watches)
}

/// An agent's window in a room opened until `until`, in epoch milliseconds; a window already open longer keeps
/// its own end.
pub async fn open_window(
  db: &DatabaseConnection,
  chat_id: i64,
  agent: &str,
  until: i64,
) -> Result<(), NotReceived> {
  Ok(
    run(
      db,
      r#"INSERT INTO "room_windows" ("chat_id", "agent", "open_until") VALUES ($1, $2, $3)
         ON CONFLICT ("chat_id", "agent") DO UPDATE SET "open_until" = GREATEST("room_windows"."open_until", excluded."open_until")"#,
      vec![chat_id.into(), agent.into(), until.into()],
    )
      .await
      .map(drop)?,
  )
}

/// An agent's window in a room moved to its own end at `until`, in epoch milliseconds; zero closes it. A round of the
/// agent's sets the end it read, whatever was written before, so a window it did not open is not closed by it.
pub async fn set_window(
  db: &DatabaseConnection,
  chat_id: i64,
  agent: &str,
  until: i64,
) -> Result<(), NotReceived> {
  let written = if until <= 0 {
    run(
      db,
      r#"DELETE FROM "room_windows" WHERE "chat_id" = $1 AND "agent" = $2"#,
      vec![chat_id.into(), agent.into()],
    )
    .await
  } else {
    run(
      db,
      r#"INSERT INTO "room_windows" ("chat_id", "agent", "open_until") VALUES ($1, $2, $3)
         ON CONFLICT ("chat_id", "agent") DO UPDATE SET "open_until" = excluded."open_until""#,
      vec![chat_id.into(), agent.into(), until.into()],
    )
    .await
  };

  Ok(written.map(drop)?)
}
