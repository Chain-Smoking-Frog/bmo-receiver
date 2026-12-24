//! The supervisor routes (docs/api.md, 「Supervisors」): a supervisor added with a room of the console's own, its
//! number there and the room's list naming it, written in one go once every field has passed; a supervisor taken
//! out again, its rooms' naming of it given up, never a seeded one nor the default answerer; a supervisor started
//! afresh with the rooms that name it; the rooms a supervisor answers; the default answerer setting; and a room's
//! supervisors, one named or taken off, or the whole list. A supervisor's row, its settings and its place are the
//! agency's, and go through it; its gate options are the gate's, copied from the default answerer's as they stand.

use axum::{
  body::Bytes,
  extract::{Path, RawQuery, State},
  http::{HeaderMap, StatusCode},
};
use serde::Deserialize;
use serde_json::{Value, json};

use receiver_codes::{RoomReadRefusal, RoomRemovalWarning, SupervisorFact, SupervisorRefusal};
use receiver_policy::roads::ROADS;
use receiver_ports::agency::{Agent, FieldRefusal, NewSupervisor, Removal};
use receiver_ports::http::PortFailure;
use room_calls::reach::Reach;

use sea_orm::DatabaseConnection;

use crate::accounts::{self, Privacy};
use crate::ground;
use crate::presence::taken;
use crate::receiver::wake::agents;
use crate::receiver::{NotReceived, Receiver, agent_pictures, figures, reads, rows};
use crate::roads::own_program;
use crate::roads::record::{next_room, next_sender};
use crate::room_record::{Facing, RoomHolding, Says};
use crate::routes::writable::{WritableRoom, keyed_account};
use crate::routes::{
  Accepted, Answered, Refusal, Served, answered, code, query, read, refused, room_unread, store, unit,
};
use crate::store::Fault;
use crate::{all, one, run};

use super::console;

/// A read of a group room's messages: the cursor the reader holds and how many it asks for.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MemberRead {
  #[serde(default)]
  before: Option<i64>,

  #[serde(default)]
  after: Option<i64>,

  #[serde(default)]
  limit: Option<i64>,
}

fn reached(why: NotReceived) -> Refusal {
  refused(StatusCode::BAD_GATEWAY, "upstream-failed", &why.to_string())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
  name: String,
  label: String,
  #[serde(default)]
  provider: Option<String>,
  #[serde(default)]
  model: Option<String>,
  #[serde(default)]
  repository: Option<String>,
  room: String,
  #[serde(default)]
  effort: Option<String>,
  #[serde(default)]
  thinking: Option<String>,
  #[serde(default)]
  answer_tokens: Option<i64>,
  /// The account the supervisor belongs to, whose private room its own room is.
  #[serde(default)]
  owner_account: Option<i64>,
  /// The organisation unit the supervisor is filed under, as the console judged the caller may file it.
  #[serde(default)]
  owner_unit: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Removed {
  #[serde(default)]
  by: Option<String>,
  #[serde(default)]
  forget_brain: bool,
  #[serde(default)]
  force: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetAsked {
  #[serde(default)]
  conversation: Option<bool>,
  #[serde(default)]
  person: Option<bool>,
  #[serde(default)]
  dry_run: Option<bool>,
  #[serde(default)]
  by: Option<String>,
}

#[derive(Deserialize)]
pub struct Named {
  supervisor: String,
}

#[derive(Deserialize)]
pub struct Listed {
  supervisors: Vec<String>,
}

/// A field the agency refused, as the refusal of that field: the console renders the code, never the agency's
/// sentence. A field the receiver has no refusal for is the agency's failure to answer the call.
fn refused_field(refusal: FieldRefusal, provider: &str, repository: &str) -> Refusal {
  match refusal.field.as_str() {
    "name" => code(&SupervisorRefusal::Name),
    "label" => code(&SupervisorRefusal::Label),
    "provider" => code(&SupervisorRefusal::Provider {
      provider: provider.to_owned(),
    }),
    "model" => code(&SupervisorRefusal::Model),
    "repository" => code(&SupervisorRefusal::Repository {
      repository: repository.to_owned(),
    }),
    field => refused(
      StatusCode::BAD_GATEWAY,
      "upstream-failed",
      &format!("The agency refused the field {field}: {}", refusal.error),
    ),
  }
}

// The road a console room is numbered under: the receiver's own record, which no chat service carries.
fn console_road() -> String {
  ROADS.record.key.clone()
}

// The one room a registration binds its supervisor to.
fn bound_room(agent: &Agent) -> Option<i64> {
  agents::Designated::of(agent, "").bound_room
}

fn is_bound(agent: &Agent) -> bool {
  bound_room(agent).is_some()
}

// What a supervisor is called on a screen: its label, else its name.
fn label(agent: &Agent) -> String {
  agent.label.clone().unwrap_or_else(|| agent.name.clone())
}

/// The console room already numbered for a supervisor's name, where one stands.
async fn room_of(db: &DatabaseConnection, name: &str) -> Result<Option<i64>, Fault> {
  Ok(
    one(
      db,
      r#"SELECT "chat_id" FROM "provider_rooms" WHERE "provider" = $1 AND "room_id" = $2"#,
      vec![console_road().into(), name.into()],
    )
    .await?
    .map(|row| row.try_get::<i64>("", "chat_id"))
    .transpose()?,
  )
}

/// Every room that names the supervisor, each with how many supervisors it names, in room order.
async fn naming(db: &DatabaseConnection, name: &str) -> Result<Vec<(i64, i64)>, Fault> {
  let rows = all(
    db,
    r#"SELECT s."chat_id", (SELECT count(*) FROM "room_supervisors" o WHERE o."chat_id" = s."chat_id") AS "named"
       FROM "room_supervisors" s WHERE s."supervisor" = $1 ORDER BY s."chat_id""#,
    vec![name.into()],
  )
  .await?;

  rows
    .iter()
    .map(|row| Ok((row.try_get::<i64>("", "chat_id")?, row.try_get::<i64>("", "named")?)))
    .collect()
}

/// The supervisor the agency registers under the name, or the refusal of a name it does not.
pub(super) async fn registered(receiver: &Receiver, name: &str) -> Result<Agent, Refusal> {
  receiver.units().agency.supervisor(name).await.map_err(unit)?.ok_or_else(|| {
    code(&SupervisorRefusal::UnknownSupervisor {
      supervisor: name.to_owned(),
    })
  })
}

/// `POST /supervisors`: a supervisor added with a room of the console's own.
pub async fn add(State(served): State<Served>, headers: HeaderMap, body: Bytes) -> Accepted {
  let asked = read::<Added>(&body)?;
  let receiver: Receiver = (*served.receiver).clone();

  // An account adds a supervisor for an account it governs as a person, by the relation store's answer: itself,
  // or one whose unit it heads (docs/receiver.md, 「Who may do what」). The person's own tuple is written first, as
  // this is a write. A call the relay names no account for is the deployment's own platform grant, judged by the
  // console before it calls.
  if let (Some(account), Some(caller)) = (asked.owner_account, keyed_account(&headers)?) {
    crate::relations::person_owned(&receiver, account).await.map_err(unit)?;

    if !super::governs(&receiver, &caller.to_string(), &crate::relations::person(account)).await? {
      return Err(code(&SupervisorRefusal::NotOwnersAccount { account }));
    }
  }

  // What a name may be is the agency's to say: a name it does not take is refused as the field `name`, before
  // anything of the room is written.
  if asked.name.trim().is_empty() {
    return Err(code(&SupervisorRefusal::Name));
  }

  if asked.label.trim().is_empty() {
    return Err(code(&SupervisorRefusal::Label));
  }

  if asked.room.trim().is_empty() {
    return Err(code(&SupervisorRefusal::Room));
  }

  let agents = receiver.agents().await.map_err(unit)?;

  if agents.agents.iter().any(|one| one.name == asked.name) {
    return Err(code(&SupervisorRefusal::NameTaken { name: asked.name }));
  }

  let repository = asked.repository.clone().filter(|named| !named.trim().is_empty());

  if let Some(named) = &repository {
    let repositories = receiver.units().agency.repositories().await.map_err(unit)?;

    if !repositories.iter().any(|one| &one.name == named) {
      return Err(code(&SupervisorRefusal::Repository {
        repository: named.clone(),
      }));
    }
  }

  let road = console_road();
  let standing = room_of(receiver.db(), &asked.name).await.map_err(store)?;

  // A room left standing under the name is taken back only for the account the record keeps it as the private room
  // of. Any other, a room the record keeps nothing of among them, is sealed against every account and the name is
  // refused as taken, so no supervisor added under a retired one's name reads what was said there.
  if let Some(room) = standing {
    let kept = accounts::kept_privacy(receiver.db(), room).await.map_err(store)?;

    if !matches!(kept, Some(Privacy::Of(own)) if Some(own) == asked.owner_account) {
      if kept.is_none() {
        accounts::keep_private(receiver.db(), room, None).await.map_err(store)?;
      }

      return Err(code(&SupervisorRefusal::NameTaken { name: asked.name }));
    }
  }

  let (chat_id, taken_back) = match standing {
    Some(room) => (room, true),
    None => (next_room(receiver.db()).await.map_err(store)?, false),
  };
  let half = RoomHalf {
    road: &road,
    name: &asked.name,
    title: &asked.room,
    chat_id,
    taken_back,
    owner_account: asked.owner_account,
  };

  // The room half is written before the agency is asked, so a failure of it leaves nothing in the agency, and it is
  // taken back again where the agency does not stand the supervisor.
  if let Err(why) = half.write(receiver.db()).await {
    half.release(receiver.db()).await;
    return Err(store(why));
  }

  let row = NewSupervisor {
    name: asked.name.clone(),
    label: asked.label.clone(),
    provider: asked.provider.clone(),
    model: asked.model.clone(),
    repository: repository.clone(),
    effort: asked.effort.clone(),
    thinking: asked.thinking.clone(),
    answer_tokens: asked.answer_tokens,
    owner_account: asked.owner_account,
    owner_unit: asked.owner_unit,
  };
  let added = receiver.units().agency.add_supervisor(&row).await;

  receiver.forget_agents();

  let added = match added {
    Ok(Ok(added)) => added,
    Ok(Err(refusal)) => {
      half.release(receiver.db()).await;
      return Err(refused_field(
        refusal,
        asked.provider.as_deref().unwrap_or_default(),
        repository.as_deref().unwrap_or_default(),
      ));
    }
    Err(failure) => {
      half.release(receiver.db()).await;

      if failure.code() == Some("name-taken") {
        return Err(code(&SupervisorRefusal::NameTaken { name: asked.name }));
      }

      return Err(unit(failure));
    }
  };
  let default = receiver.default_answerer();

  // The new room's owners and members written now the agency stands its supervisor.
  crate::relations::room_changed(&receiver, chat_id).await;

  if let Err(why) = receiver.units().gate.copy_options(&asked.name, &default).await {
    eprintln!(
      "supervisors: {} stands on the gate's own options, since they were not copied: {why}",
      asked.name
    );
  }

  // The number its room gave it wears the picture set on it before it stood anywhere.
  match crate::roads::record::agent_number(receiver.db(), &road, &asked.name).await {
    Ok(number) => {
      let numbers: Vec<i64> = number.into_iter().collect();

      let people = agent_pictures::People::of(&receiver);

      agent_pictures::worn_by(receiver.db(), receiver.news(), &people, &asked.name, None, &numbers).await;
    }
    Err(why) => eprintln!("supervisors: the number of {} was not read for its picture: {why}", asked.name),
  }

  let said = taken_back.then(|| {
    json!(SupervisorFact::RoomTakenBack {
      label: asked.label,
      title: asked.room
    })
  });

  Ok((
    StatusCode::CREATED,
    axum::Json(json!({
      "supervisor": added.get("supervisor").cloned().unwrap_or(Value::Null),
      "brain": added.get("brain").cloned().unwrap_or(Value::Null),
      "room": { "id": chat_id, "takenBack": taken_back, "said": said },
    })),
  ))
}

/// A supervisor's own room as the receiver writes it on an addition: its row on the record under the supervisor's
/// name, its one provider the record, its title, the supervisor named alone, the supervisor's number there, and the
/// account it is the private room of where the addition names one.
struct RoomHalf<'a> {
  road: &'a str,
  name: &'a str,
  title: &'a str,
  chat_id: i64,
  taken_back: bool,
  owner_account: Option<i64>,
}

impl RoomHalf<'_> {
  async fn write(&self, db: &DatabaseConnection) -> Result<(), Fault> {
    if !self.taken_back {
      run(
        db,
        r#"INSERT INTO "provider_rooms" ("provider", "room_id", "chat_id", "title") VALUES ($1, $2, $3, $4)"#,
        vec![self.road.into(), self.name.into(), self.chat_id.into(), self.title.into()],
      )
      .await?;
    }

    if let Some(account) = self.owner_account {
      accounts::keep_private(db, self.chat_id, Some(account)).await?;
    }

    // A console room is born on the record alone: its one provider is the record, so its answers stand there.
    crate::roads::providers::choose(db, self.chat_id, &[self.road.to_owned()]).await?;
    run(
      db,
      r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES ($1, $2) ON CONFLICT ("chat_id") DO UPDATE SET "title" = excluded."title""#,
      vec![self.chat_id.into(), self.title.into()],
    )
    .await?;
    name_alone(db, self.chat_id, &[self.name.to_owned()]).await?;

    let held = one(
      db,
      r#"SELECT 1 AS "one" FROM "provider_users" WHERE "provider" = $1 AND "user_id" = $2"#,
      vec![self.road.into(), self.name.into()],
    )
    .await?;

    if held.is_none() || !self.taken_back {
      number(db, self.road, self.name).await?;
    }

    Ok(())
  }

  // What the addition wrote taken back where the supervisor did not stand: a room made for it goes whole, and a room
  // taken back names no supervisor again. A failure is said in the journal, since the refusal it follows stands.
  async fn release(&self, db: &DatabaseConnection) {
    let mut statements =
      vec![(r#"DELETE FROM "room_supervisors" WHERE "chat_id" = $1"#, self.chat_id.into())];

    if !self.taken_back {
      statements.extend([
        (r#"DELETE FROM "room_providers" WHERE "chat_id" = $1"#, self.chat_id.into()),
        (r#"DELETE FROM "chat_titles" WHERE "chat_id" = $1"#, self.chat_id.into()),
        (r#"DELETE FROM "private_rooms" WHERE "chat_id" = $1"#, self.chat_id.into()),
        (r#"DELETE FROM "provider_rooms" WHERE "chat_id" = $1"#, self.chat_id.into()),
      ]);
    }

    for (statement, value) in statements {
      if let Err(why) = run(db, statement, vec![value]).await {
        eprintln!("supervisors: room {} was not taken back whole: {}", self.chat_id, why.detail);
      }
    }

    if !self.taken_back
      && let Err(why) = run(
        db,
        r#"DELETE FROM "provider_users" WHERE "provider" = $1 AND "user_id" = $2
           AND NOT EXISTS (SELECT 1 FROM "messages" m WHERE m."sender_id" = "provider_users"."sender_id")"#,
        vec![self.road.into(), self.name.into()],
      )
      .await
    {
      eprintln!("supervisors: {}'s number was not taken back: {}", self.name, why.detail);
    }
  }
}

// The number a supervisor's words are filed under on the road, the next one of that road.
async fn number(db: &DatabaseConnection, road: &str, name: &str) -> Result<(), Fault> {
  let sender = next_sender(db, road).await?;

  run(
    db,
    r#"INSERT INTO "provider_users" ("provider", "user_id", "sender_id") VALUES ($1, $2, $3)"#,
    vec![road.into(), name.into(), sender.into()],
  )
  .await
  .map(drop)
}

/// A supervisor as a room may seat it: a supervisor of one room is refused every other room.
pub(super) fn seatable(name: &str, bound_room: Option<i64>, room: i64) -> Result<(), Refusal> {
  match bound_room.filter(|own| *own != room) {
    Some(own) => Err(code(&SupervisorRefusal::RoomBound {
      supervisor: name.to_owned(),
      room: own,
    })),
    None => Ok(()),
  }
}

// A supervisor of one room given what an addition gives any other, the first time it is seated there: its number
// on the record, so its words are kept as its own, and the default answerer's gate options.
async fn settle(receiver: &Receiver, name: &str) -> Result<(), Refusal> {
  let road = console_road();

  if crate::roads::record::agent_number(receiver.db(), &road, name)
    .await
    .map_err(store)?
    .is_some()
  {
    return Ok(());
  }

  number(receiver.db(), &road, name).await.map_err(store)?;

  if let Err(why) = receiver.units().gate.copy_options(name, &receiver.default_answerer()).await {
    eprintln!("supervisors: {name} stands on the gate's own options, since they were not copied: {why}");
  }

  Ok(())
}

/// A room's list of supervisors written whole, in place of the one it held.
async fn name_alone(db: &DatabaseConnection, chat_id: i64, names: &[String]) -> Result<(), Fault> {
  run(db, r#"DELETE FROM "room_supervisors" WHERE "chat_id" = $1"#, vec![chat_id.into()]).await?;

  for name in names {
    rows::add_supervisor(db, chat_id, name).await?;
  }

  Ok(())
}

/// `DELETE /supervisors/{supervisorName}`: a supervisor taken out. One the deployment seeds, and the one the
/// default answerer setting names, are refused before the agency is asked anything.
pub async fn remove(State(served): State<Served>, Path(name): Path<String>, raw: RawQuery) -> Accepted {
  let asked = super::query::<Removed>(raw)?;
  let receiver: Receiver = (*served.receiver).clone();

  if name.trim().is_empty() {
    return Err(code(&SupervisorRefusal::Action));
  }

  let agent = registered(&receiver, &name).await?;

  if agent.seeded() {
    return Err(code(&SupervisorRefusal::Seeded {
      label: label(&agent),
    }));
  }

  if receiver.default_answerer() == name {
    return Err(code(&SupervisorRefusal::DefaultAnswerer {
      label: label(&agent),
    }));
  }

  let removal = Removal {
    rooms: naming(receiver.db(), &name)
      .await
      .map_err(store)?
      .into_iter()
      .map(|(room, _)| room)
      .collect(),
    forget_brain: asked.forget_brain,
    force: asked.force,
  };
  let removed = receiver.units().agency.remove_supervisor(&name, &removal).await;

  receiver.forget_agents();

  match removed {
    Ok(()) => {}
    Err(failure) if failure.code() == Some("seeded") => {
      return Err(code(&SupervisorRefusal::Seeded {
        label: label(&agent),
      }));
    }
    Err(failure) if failure.code() == Some("running") => {
      return Err(code(&SupervisorRefusal::Running {
        label: label(&agent),
      }));
    }
    Err(failure) if failure.status() == Some(404) => {
      return Err(code(&SupervisorRefusal::UnknownSupervisor { supervisor: name }));
    }
    Err(failure) => return Err(unit(failure)),
  }

  if let Some(by) = asked.by.as_deref().filter(|by| !by.trim().is_empty()) {
    println!("supervisor {name}: removed, as {by} asked");
  }

  // A number a kept message is still filed under stays, so it is never handed to anybody else.
  let numbers: Vec<i64> = all(
    receiver.db(),
    r#"SELECT u.sender_id FROM provider_users u WHERE u.user_id = $1
       AND NOT EXISTS (SELECT 1 FROM messages m WHERE m.sender_id = u.sender_id)"#,
    vec![name.clone().into()],
  )
  .await
  .map_err(store)?
  .iter()
  .map(|row| row.try_get::<i64>("", "sender_id"))
  .collect::<Result<Vec<i64>, _>>()
  .unwrap_or_default();

  for number in &numbers {
    let worn = one(
      receiver.db(),
      r#"DELETE FROM avatars WHERE kind = 'person' AND subject_id = $1 RETURNING path"#,
      vec![(*number).into()],
    )
    .await
    .map_err(store)?;

    if let Some(path) = worn.map(|row| row.try_get::<String>("", "path")).transpose().unwrap_or(None) {
      let _ = std::fs::remove_file(&path);
    }

    run(
      receiver.db(),
      r#"DELETE FROM "provider_users" WHERE "sender_id" = $1"#,
      vec![(*number).into()],
    )
    .await
    .map_err(store)?;
  }

  for statement in [
    r#"DELETE FROM "room_supervisors" WHERE "supervisor" = $1"#,
    r#"DELETE FROM "room_supervisors_off" WHERE "supervisor" = $1"#,
    r#"DELETE FROM "room_windows" WHERE "agent" = $1"#,
    r#"DELETE FROM "answer_watches" WHERE "agent" = $1"#,
  ] {
    run(receiver.db(), statement, vec![name.clone().into()]).await.map_err(store)?;
  }

  // Each room that named it leads differently now, so its owners are written as it stands.
  for room in &removal.rooms {
    crate::relations::room_changed(&receiver, *room).await;
  }

  Ok((StatusCode::NO_CONTENT, axum::Json(json!({}))))
}

/// `POST /supervisors/{supervisorName}/resets`: the agency's reset, with the rooms that name the supervisor alone
/// and those that name it beside another.
pub async fn reset(State(served): State<Served>, Path(name): Path<String>, body: Bytes) -> Answered {
  let asked = read::<ResetAsked>(&body)?;
  let receiver: Receiver = (*served.receiver).clone();

  registered(&receiver, &name).await?;

  let rooms = naming(receiver.db(), &name).await.map_err(store)?;
  let alone: Vec<i64> = rooms.iter().filter(|(_, named)| *named == 1).map(|(room, _)| *room).collect();
  let shared: Vec<i64> = rooms.iter().filter(|(_, named)| *named > 1).map(|(room, _)| *room).collect();
  let mut handed = json!({ "alone": alone, "shared": shared });

  for (field, value) in [
    ("conversation", asked.conversation.map(Value::Bool)),
    ("person", asked.person.map(Value::Bool)),
    ("dryRun", asked.dry_run.map(Value::Bool)),
    ("by", asked.by.map(Value::String)),
  ] {
    if let Some(value) = value {
      handed[field] = value;
    }
  }

  match receiver.units().agency.reset_supervisor(&name, &handed).await {
    Ok(answer) => answered(answer),
    Err(PortFailure::Answered {
      status: 400,
      answer: Some(answer),
      ..
    }) => Err(refused(StatusCode::BAD_REQUEST, "bad-request", &answer.error)),
    Err(failure) => Err(unit(failure)),
  }
}

/// `GET /supervisors/{supervisorName}/rooms`: the rooms the supervisor answers, those that name it and, for the
/// default answerer, every room that names none.
pub async fn rooms(State(served): State<Served>, Path(name): Path<String>) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();
  let db = receiver.db();
  let default = receiver.default_answerer() == name;
  let mut items: Vec<Value> = vec![];

  for room in reads::shown(db).await.map_err(store)? {
    let named = figures::answerers(db, room.chat_id).await.map_err(store)?;
    let answers = named.contains(&name) || (default && named.is_empty());

    if answers {
      items.push(json!({
        "id": room.chat_id,
        "title": room.title,
        "named": !named.is_empty(),
        "alone": named.len() <= 1,
      }));
    }
  }

  answered(json!({ "items": items, "more": false }))
}

/// `GET /supervisors/{supervisorName}/rooms/{roomId}/messages`: a group room's messages as a supervisor reads
/// them. The supervisor that answers the room reads it, and so does a member's own supervisor where one of the
/// member's senders has stood in the room. The read answers messages alone: it opens no window, wakes nobody and
/// makes no answerer of the supervisor.
pub async fn member_messages(
  State(served): State<Served>,
  Path((name, room)): Path<(String, i64)>,
  raw: RawQuery,
) -> Answered {
  let asked = query::<MemberRead>(raw)?;
  let receiver: Receiver = (*served.receiver).clone();

  membership(&receiver, &name, room).await?;

  let bound = console::window(asked.limit);
  let found = match (asked.before, asked.after) {
    (_, Some(after)) => reads::after(receiver.db(), room, after, bound).await,
    (Some(before), None) => reads::before(receiver.db(), room, before, bound).await,
    (None, None) => reads::latest(receiver.db(), room, bound).await,
  }
  .map_err(store)?;
  let more = i64::try_from(found.len()).unwrap_or(0) == bound;
  let kept = if !more {
    found
  } else if asked.after.is_some() && asked.before.is_none() {
    found.into_iter().take(usize::try_from(bound - 1).unwrap_or(0)).collect()
  } else {
    found.into_iter().skip(1).collect()
  };
  let items = console::pages(&receiver, room, kept).await.map_err(store)?;

  answered(json!({ "items": items, "more": more }))
}

/// Whether a supervisor may read a group room: the room is a group, and the supervisor answers it or belongs to
/// an account that is a member of the room or one of whose senders has stood in the room.
async fn membership(receiver: &Receiver, agent: &str, room: i64) -> Result<(), Refusal> {
  let facts = receiver.roads().room_facts(room).await.map_err(room_unread)?;

  if facts.one_to_one() {
    return Err(code(&RoomReadRefusal::NotAGroup { room }));
  }

  if agents::bound_room(receiver, agent)
    .await
    .map_err(reached)?
    .is_some_and(|own| own != room)
  {
    return Err(code(&RoomReadRefusal::NotAMember {
      agent: agent.to_owned(),
      room,
    }));
  }

  let (answerers, _) =
    agents::room_designated(receiver, room, facts, crate::listings::Asked::By("a room's membership"))
      .await
      .map_err(reached)?;

  if answerers.iter().any(|one| one.name == agent) {
    return Ok(());
  }

  let Some(registered) = agents::registered(receiver, agent).await.map_err(reached)? else {
    return Err(code(&SupervisorRefusal::UnknownSupervisor {
      supervisor: agent.to_owned(),
    }));
  };

  // A member by account reads it as it stands, whatever senders the account has spoken under.
  if let Some(account) = registered.owner_account
    && crate::accounts::member(receiver.db(), room, account).await.map_err(store)?.is_some()
  {
    return Ok(());
  }

  let senders = match registered.owner_account {
    Some(account) => receiver.units().web.senders_of_user(&account.to_string()).await.unwrap_or_default(),
    None => Vec::new(),
  };

  if reads::spoken_in(receiver.db(), room, &senders).await.map_err(store)?.is_empty() {
    return Err(code(&RoomReadRefusal::NotAMember {
      agent: agent.to_owned(),
      room,
    }));
  }

  Ok(())
}

/// Whose account an agent verb acts as: the supervisor it names, or none for the deployment's own command line.
#[derive(Deserialize, Default)]
pub struct Acting {
  #[serde(default)]
  supervisor: Option<String>,
}

/// What `GET /acting-account` is asked: the supervisor, and the room the call comes from where the caller knows it.
#[derive(Deserialize, Default)]
pub struct ActingCall {
  #[serde(default)]
  supervisor: Option<String>,
  #[serde(default)]
  room: Option<i64>,
}

/// Whether the round the named supervisor carries now answers the account it acts as and nobody else's; with a
/// room named, whether the rounds it carries in that room do (docs/api.md, 「Supervisors」).
async fn personal_round(receiver: &Receiver, supervisor: &str, account: i64, room: Option<i64>) -> bool {
  let runner = receiver.runner();
  let mut answering = runner.as_ref().map(|runner| runner.answering(supervisor)).unwrap_or_default();

  // A call naming its room comes from a round there and from no typed line or other room's round.
  if let Some(room) = room {
    answering.retain(|round| round.room == room);

    return !answering.is_empty() && rounds_personal(receiver, &answering, account).await;
  }

  // A line typed straight into the supervisor's program, which the agency reads as the line it is on now, is the
  // typist's own; the agency names the account that alone reaches the pane, and none where no one does. A room's
  // own program answering at the same time could be the one calling, so the typed line then opens nothing, and a
  // round the service carries into the same program must be that account's own as well. A typed line the agency
  // cannot read is none: the round is judged by its own record alone.
  if let Ok(Some(typed)) = receiver.units().agency.typed_line(supervisor).await {
    if typed.typed_by != Some(account)
      || runner.is_some_and(|runner| runner.room_lane_answering(supervisor))
    {
      return false;
    }

    return rounds_personal(receiver, &answering, account).await;
  }

  !answering.is_empty() && rounds_personal(receiver, &answering, account).await
}

// Whether every one of the rounds answers the account and nobody else's: a call that names no round of its own
// could be any one of them.
async fn rounds_personal(
  receiver: &Receiver,
  answering: &[crate::chat::conversation::Answering],
  account: i64,
) -> bool {
  for round in answering {
    if !round_personal(receiver, round, account).await {
      return false;
    }
  }

  true
}

/// Whether a round the runner carries answers the account and nobody else's.
async fn round_personal(
  receiver: &Receiver,
  answering: &crate::chat::conversation::Answering,
  account: i64,
) -> bool {
  // A word brought across from another room, kept under another agent's name, or whose agent the record could not
  // be read for is somebody else's wherever it stands. So is a people's word the record gives no sender to: its
  // speaker links to no account, since it is no number's speaker at all.
  if answering.brought_in || answering.unattributed {
    return false;
  }

  // A round holding no person's words — a notice, a quiet instruction or an agent's line — is one person's own
  // only in the room that is his alone.
  if answering.peoples.is_empty() {
    return accounts::private_account(receiver, answering.room).await.ok().flatten() == Some(account);
  }

  // Every speaker of the account it acts as, by whichever of its sender numbers the web unit links. A number it
  // links to nothing is somebody else, and a web unit that answers nothing links nothing: the round then reads as
  // not one person's own, rather than slowing or failing the round it stands in.
  for sender in &answering.peoples {
    if taken::linked(receiver, *sender).await != Some(account) {
      return false;
    }
  }

  true
}

/// `GET /acting-account`: the account the agent verbs of an agent act as (docs/verbs.md, 「Who may act」): the
/// account the agency registers as the named agent's owner and never another's, a call naming no agent refused;
/// whether that account is a platform administrator, the relation store's answer; and `personalRound`, whether the
/// round the agent carries now, in the room the call names where it names one, answers that account's own words
/// and nobody else's.
pub async fn acting_account(State(served): State<Served>, raw: RawQuery) -> Answered {
  let asked = query::<ActingCall>(raw)?;
  let receiver: Receiver = (*served.receiver).clone();
  let Acts { account, room } = acting_as(&receiver, asked.supervisor.as_deref()).await?;
  let supervisor = named(asked.supervisor.as_deref()).unwrap_or_default();
  // A supervisor of one room keeps no machine whole, whoever's account it acts as.
  let administrator = room.is_none() && super::is_administrator(&receiver, &account.to_string()).await?;
  // No round of another room's is one a supervisor of one room answers in.
  let elsewhere = room.zip(asked.room).is_some_and(|(own, named)| own != named);
  let personal = !elsewhere && personal_round(&receiver, &supervisor, account, asked.room).await;

  // Every account, a platform administrator's among them, is answered the folders that are its own, which a unit
  // opening a path a caller names judges the path against (docs/api.md, 「Supervisors」).
  let folders = own_folders(&receiver, account, room).await?;

  let mut acting = json!({
    "supervisor": supervisor,
    "account": account,
    "administrator": administrator,
    "personalRound": personal,
    "folders": folders,
  });

  if let Some(room) = room {
    acting["room"] = json!(room);
  }

  answered(acting)
}

/// `GET /acting-ground`: whose ground the named agent stands on and which folders are that ground (docs/api.md,
/// 「Supervisors」). A supervisor or an agent stands on its owner account's, an agent the agency files under an
/// organisation unit on its unit's, and a worker a job runs on now on the ground of the account that run acts as,
/// the one the agency hands the run itself. Nothing else is answered: a name none of these holds is refused.
pub async fn acting_ground(State(served): State<Served>, raw: RawQuery) -> Answered {
  let asked = query::<Acting>(raw)?;
  let receiver: Receiver = (*served.receiver).clone();
  let Some(name) = named(asked.supervisor.as_deref()) else {
    return Err(code(&SupervisorRefusal::NoAgent));
  };
  let designated = match receiver.units().agency.supervisor(&name).await.map_err(unit)? {
    Some(found) => Some(agents::Designated::of(&found, "")),
    None => agents::registered(&receiver, &name).await.map_err(reached)?,
  };

  let (holder, folders) = match designated {
    Some(designated) => match (designated.owner_account, designated.owner_unit) {
      (Some(account), _) => {
        (Holder::Account(account), own_folders(&receiver, account, designated.bound_room).await?)
      }
      (None, Some(held)) => {
        (Holder::Unit(held), ground::unit_folders(&receiver, held, &name).await.map_err(reached)?)
      }
      (None, None) => return Err(code(&SupervisorRefusal::NoOwnerAccount { supervisor: name })),
    },
    None => {
      let run = receiver.units().agency.run_ground(&name).await.map_err(unit)?.ok_or_else(|| {
        code(&SupervisorRefusal::UnknownSupervisor {
          supervisor: name.clone(),
        })
      })?;

      (
        Holder::Account(run.account),
        ground::run_folders(&receiver, run).await.map_err(reached)?,
      )
    }
  };

  let (subject, account, unit_held) = match holder {
    Holder::Account(account) => (format!("user:{account}"), Some(account), None),
    Holder::Unit(held) => (format!("unit:{held}"), None, Some(held)),
  };

  answered(json!({
    "supervisor": name,
    "subject": subject,
    "account": account,
    "unit": unit_held,
    "folders": folders,
  }))
}

/// Whose ground a call stands on: an account's, or an organisation unit's.
enum Holder {
  Account(i64),
  Unit(i64),
}

/// The supervisor a call names, as the record holds its name: blank is none.
fn named(supervisor: Option<&str>) -> Option<String> {
  supervisor.map(|name| name.trim().to_owned()).filter(|name| !name.is_empty())
}

/// Whom a call acts as: the account, and the one room it is held to where its agent is a supervisor of one room.
pub(super) struct Acts {
  account: i64,
  room: Option<i64>,
}

// The folders of the ground a call stands on: the account's own, and for a supervisor of one room that room's
// alone, never the account's home, its agents' work folders or its other rooms.
async fn own_folders(receiver: &Receiver, account: i64, room: Option<i64>) -> Result<Vec<String>, Refusal> {
  match room {
    Some(room) => Ok(ground::room_folders(receiver, &[room])),
    None => ground::folders(receiver, account).await.map_err(reached),
  }
}

/// The account a call acts as, in the one place that rule stands (docs/verbs.md, 「Who may act」): the owner account
/// the agency registers for the named supervisor, or for the named agent where the run's agent is no supervisor,
/// and never another's. A call naming no agent acts as no account.
pub(super) async fn acting_as(receiver: &Receiver, supervisor: Option<&str>) -> Result<Acts, Refusal> {
  let Some(name) = named(supervisor) else {
    return Err(code(&SupervisorRefusal::NoAgent));
  };
  let designated = match receiver.units().agency.supervisor(&name).await.map_err(unit)? {
    Some(found) => agents::Designated::of(&found, ""),
    None => agents::registered(receiver, &name).await.map_err(reached)?.ok_or_else(|| {
      code(&SupervisorRefusal::UnknownSupervisor {
        supervisor: name.clone(),
      })
    })?,
  };

  // The agency files an agent under an organisation unit or no owner instead of an account, and such an agent
  // stands for no account.
  match (designated.owner_account, designated.owner_unit) {
    (Some(account), _) => Ok(Acts {
      account,
      room: designated.bound_room,
    }),
    (None, Some(unit)) => Err(code(&SupervisorRefusal::UnitsSupervisor {
      supervisor: name,
      unit,
    })),
    (None, None) => Err(code(&SupervisorRefusal::NoOwnerAccount { supervisor: name })),
  }
}

/// How far a call reaches on this machine, judged by the account it acts as: every folder for the account that
/// keeps the machine whole, and the folders kept for the account of every other, which is what judges a path the
/// call names (docs/room-files.md, 「Tools that take a path」). A call naming no agent acts as no account and
/// reaches nothing.
pub(super) async fn reach(receiver: &Receiver, supervisor: Option<&str>) -> Result<Reach, Refusal> {
  let Acts { account, room } = acting_as(receiver, supervisor).await?;

  if room.is_none() && super::is_administrator(receiver, &account.to_string()).await? {
    return Ok(Reach::whole_machine());
  }

  Ok(Reach::own(
    own_folders(receiver, account, room)
      .await?
      .into_iter()
      .map(std::path::PathBuf::from)
      .collect(),
  ))
}

/// `GET /default-answerer`: the platform's own BMO, the agent the receiver's configuration names.
pub async fn default_answerer(State(served): State<Served>) -> Answered {
  answered(json!({ "supervisor": served.receiver.default_answerer() }))
}

/// `PUT /rooms/{roomId}/supervisors`: a room's whole list of supervisors, each one the agency registers.
pub async fn name_room(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let room = writable.room;
  let asked = read::<Listed>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let agents = receiver.agents().await.map_err(unit)?;
  let mut names: Vec<String> = asked.supervisors.iter().map(|name| name.trim().to_owned()).collect();

  names.sort();
  names.dedup();

  if let Some(unknown) = names.iter().find(|name| !agents.agents.iter().any(|agent| &agent.name == *name)) {
    return Err(code(&SupervisorRefusal::UnknownSupervisor {
      supervisor: unknown.clone(),
    }));
  }

  let bound: Vec<&String> = names
    .iter()
    .filter(|name| agents.agents.iter().any(|agent| &agent.name == *name && is_bound(agent)))
    .collect();

  for agent in agents.agents.iter().filter(|agent| names.contains(&agent.name)) {
    seatable(&agent.name, bound_room(agent), room)?;
  }

  let before = figures::answerers(receiver.db(), room).await.map_err(store)?;

  name_alone(receiver.db(), room, &names).await.map_err(store)?;

  for name in bound {
    settle(&receiver, name).await?;
  }

  answered(supervisors_set(&receiver, room, &before).await?)
}

/// `POST /rooms/{roomId}/supervisors`: one more supervisor the room names, one the agency registers; the names it
/// names already stay as they are.
pub async fn name_one_in_room(State(served): State<Served>, writable: WritableRoom) -> Answered {
  let room = writable.room;
  let asked = read::<Named>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let name = asked.supervisor.trim().to_owned();
  // Asked fresh, since a supervisor made a moment ago is not in the kept list yet.
  let agent = registered(&receiver, &name).await?;

  seatable(&name, bound_room(&agent), room)?;

  let before = figures::answerers(receiver.db(), room).await.map_err(store)?;

  rows::add_supervisor(receiver.db(), room, &name).await.map_err(store)?;

  if is_bound(&agent) {
    settle(&receiver, &name).await?;
    receiver.forget_agents();
  }

  answered(supervisors_set(&receiver, room, &before).await?)
}

/// `DELETE /rooms/{roomId}/supervisors/{supervisorName}`: one supervisor the room names taken off it; the others
/// stay as they are, and a name the room does not name leaves the list as it stands.
pub async fn unname_one_in_room(
  State(served): State<Served>,
  Path((_, supervisor)): Path<(i64, String)>,
  writable: WritableRoom,
) -> Answered {
  let room = writable.room;
  let receiver: Receiver = (*served.receiver).clone();
  let before = figures::answerers(receiver.db(), room).await.map_err(store)?;

  run(
    receiver.db(),
    r#"DELETE FROM "room_supervisors" WHERE "chat_id" = $1 AND "supervisor" = $2"#,
    vec![room.into(), supervisor.trim().to_owned().into()],
  )
  .await
  .map_err(store)?;

  answered(supervisors_set(&receiver, room, &before).await?)
}

// A room's list of supervisors as a change leaves it, with `runningWork` `run-to-end` where a round of a supervisor
// it named before the change or names now is running in the room: the round finishes as it started, and the list
// holds from the room's next round (docs/api.md, the rooms' supervisors).
async fn supervisors_set(receiver: &Receiver, room: i64, before: &[String]) -> Result<Value, Refusal> {
  // The room's lead changed, so its owners are written as it now stands.
  crate::relations::room_changed(receiver, room).await;

  let supervisors = figures::answerers(receiver.db(), room).await.map_err(store)?;
  let running = before
    .iter()
    .chain(&supervisors)
    .any(|agent| receiver.runner().is_some_and(|runner| runner.in_round(agent, room)));
  let mut set = json!({ "supervisors": supervisors });

  if running {
    set["runningWork"] = json!("run-to-end");
  }

  Ok(set)
}

#[derive(serde::Deserialize)]
struct Answering {
  on: bool,
}

/// A supervisor standing in a room, named or by its account there, turned off so it answers nothing in the room,
/// or on again (docs/wake.md, 「Who reaches the session」).
pub async fn turn_in_room(
  State(served): State<Served>,
  Path((_, supervisor)): Path<(i64, String)>,
  writable: WritableRoom,
) -> Answered {
  let room = writable.room;
  let asked = read::<Answering>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();
  let agents = receiver.agents().await.map_err(unit)?;

  if !agents.agents.iter().any(|agent| agent.name == supervisor) {
    return Err(code(&SupervisorRefusal::UnknownSupervisor { supervisor }));
  }

  crate::receiver::wake::agents::turn(receiver.db(), room, &supervisor, asked.on)
    .await
    .map_err(store)?;

  answered(json!({ "agentName": supervisor, "on": asked.on }))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnProgramChoice {
  own_program: bool,
}

/// `PUT /rooms/{roomId}/supervisors/{supervisorName}/own-program`: whether one supervisor keeps a program of its
/// own in the room, over the room's choice, from its next round there; it need not stand in the room yet
/// (docs/unified-bmo.md, 「A room with a program of its own」).
pub async fn keep_own_program(
  State(served): State<Served>,
  Path((_, supervisor)): Path<(i64, String)>,
  writable: WritableRoom,
) -> Answered {
  let room = writable.room;
  let asked = read::<OwnProgramChoice>(writable.writer.body())?;
  let receiver: Receiver = (*served.receiver).clone();

  registered(&receiver, &supervisor).await?;
  own_program::set_supervisor(receiver.db(), room, &supervisor, asked.own_program, crate::now_ms())
    .await
    .map_err(store)?;

  answered(json!({ "agentName": supervisor, "ownProgram": asked.own_program }))
}

// The supervisors the room names: they stay with the removal, and no longer answer in a room that is gone.
async fn answering(receiver: &Receiver, room: i64) -> Vec<String> {
  figures::answerers(receiver.db(), room).await.unwrap_or_default()
}

fn answering_warning<'a>(facing: &'a Facing<'a>) -> Says<'a, RoomRemovalWarning> {
  Box::pin(async move {
    let names = answering(facing.receiver, facing.room).await;

    Ok(match names.is_empty() {
      true => None,
      false => Some(RoomRemovalWarning::Answerers { names }),
    })
  })
}

crate::room_holding!(RoomHolding::Warns {
  what: "the supervisors the room names",
  warns: answering_warning,
});
