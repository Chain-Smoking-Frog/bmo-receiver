//! A room's registration removed from the console (docs/receiver.md, 「Removing a room's registration」): what
//! the removal would take, answered with nothing written, and the removal itself, run to its end whatever
//! becomes of the request. Every caller meets the private-room guard first, and past it both are the administrator's
//! alone, in a room he governs (docs/receiver.md, 「Who governs a room」). What a room holds, what stays, what
//! refuses and what warns is read off the room record's declarations, so nothing here names a table, a folder or
//! a holder of live state; every other unit's part goes through that unit.

use std::path::Path;

use axum::extract::{Path as RoomPath, RawQuery, State};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};

use receiver_codes::{RemovalLeft, RoomRemovalRefusal};
use receiver_ports::http::PortFailure;

use sqlx::{AnyConnection, Connection};

use crate::receiver::Receiver;
use crate::roads::{held, program_room};
use crate::room_record::forget::forget;
use crate::room_record::{
  Act, Counted, Facing, Held, count, files, folders, record, refusals, take, warnings,
};
use crate::routes::instructions::HOLDER_KEY;
use crate::routes::writable::Writer;
use crate::routes::{Answered, Refusal, Served, answered, code, ready, refused, store};
use crate::store::{Fault, settings};

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RemovalQuery {
  #[serde(default)]
  by: String,

  /// What the removal would do, nothing written.
  #[serde(default)]
  dry_run: bool,

  /// The unit that holds the room, removing it as itself.
  #[serde(default)]
  holder: Option<String>,
}

// A declared holder, as its declaration is kept: the base its unit is reached at.
#[derive(Deserialize)]
pub struct Declared {
  address: String,
}

// The database opened by place, as the configuration gives it: a room's record is read off the schema the
// database has now, the same way a copy of it is.
async fn open(receiver: &Receiver) -> Result<AnyConnection, Refusal> {
  let Some(place) = receiver.place() else { return Err(ready("the database")) };

  sqlx::any::install_default_drivers();

  AnyConnection::connect(&place).await.map_err(failed)
}

fn counted_view(counted: &Counted) -> Value {
  let mut view = json!({ "table": counted.table, "rows": counted.rows, "why": counted.why });

  if let Act::Clear(columns) = counted.act {
    view["cleared"] = json!(columns);
  }

  view
}

// What goes, and what stays with the columns naming the room cleared or kept as they are.
fn split(counted: &[Counted]) -> (Vec<Value>, Vec<Value>) {
  let goes = counted
    .iter()
    .filter(|counted| counted.act == Act::Take && counted.rows > 0)
    .map(counted_view);
  let stays = counted
    .iter()
    .filter(|counted| counted.act != Act::Take && counted.rows > 0)
    .map(counted_view);

  (goes.collect(), stays.collect())
}

fn folder_view(receiver: &Receiver, held: &Held) -> Value {
  let files = files_under(&held.path);
  let mut view = json!({ "what": held.what, "path": shown(receiver, &held.path), "files": files.len() });

  if held.named {
    view["documents"] = json!(files);
  }

  view
}

// Every file under a folder, never through a link, by its path relative to the folder.
pub(super) fn files_under(root: &Path) -> Vec<String> {
  fn walk(root: &Path, at: &Path, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(at) else {
      return;
    };

    for entry in entries.flatten() {
      let Ok(kind) = entry.file_type() else {
        continue;
      };
      let path = entry.path();

      if kind.is_dir() {
        walk(root, &path, found);
      } else {
        found.push(path.strip_prefix(root).unwrap_or(&path).to_string_lossy().into_owned());
      }
    }
  }

  let mut found = vec![];

  walk(root, root, &mut found);
  found.sort();
  found
}

// A path as the answer names it: under the data root where it stands there.
fn shown(receiver: &Receiver, path: &Path) -> String {
  path
    .strip_prefix(receiver.data_root().path())
    .unwrap_or(path)
    .to_string_lossy()
    .into_owned()
}

// Every unit declared a holder of rows naming the room, asked what it holds of it behind the token of the
// configured unit at its address (docs/boundary-api.md, 「A declared holder」).
async fn holders(receiver: &Receiver, room: i64) -> Vec<Value> {
  let named = settings::named(receiver.db(), HOLDER_KEY).await.unwrap_or_default();
  let mut answers: Vec<Value> = vec![];

  for (unit, written) in named {
    let asked = match serde_json::from_str::<Declared>(&written) {
      Err(why) => Err(PortFailure::Undecodable {
        url: unit.clone(),
        why: why.to_string(),
      }),
      Ok(holder) => receiver.units().holders.holdings(&holder.address, room).await,
    };
    let (held, failure) = match asked {
      Ok(held) => (json!(held), Value::Null),
      Err(why) => (json!([]), json!(format!("{why}"))),
    };

    answers.push(json!({ "unit": unit, "holdings": held, "failure": failure }));
  }

  answers
}

/// What the removal would take and leave, every count read the way the removal takes it.
async fn shown_removal(
  receiver: &Receiver,
  room: i64,
  refused: Option<RoomRemovalRefusal>,
) -> Result<Value, Refusal> {
  let facing = Facing { receiver, room };
  let warnings = warnings(&facing).await.unwrap_or_default();
  let folders = folders(&facing).await.unwrap_or_default();
  let mut archive = open(receiver).await?;
  let read = async {
    let record = record(&mut archive, room).await?;
    let counted = count(&mut archive, &record, room).await?;
    let pictures = files(&mut archive, &record, room).await?;

    Ok::<_, sqlx::Error>((record, counted, pictures))
  }
  .await;
  let _ = archive.close().await;
  let (record, counted, pictures) = read.map_err(failed)?;
  let (goes, stays) = split(&counted);
  let units = holders(receiver, room).await;
  let agency = receiver.units().agency.forget_room(room, true).await;

  Ok(json!({
    "room": room,
    "refused": refused.map(|why| code(&why).code),
    "warned": warnings,
    "warns": units,
    "goes": goes,
    "stays": stays,
    "pictures": pictures,
    "settings": {
      "taken": record.settings.taken,
      "undeclared": record.settings.undeclared,
      "trimmed": record.settings.trimmed,
    },
    "folders": folders.iter().map(|held| folder_view(receiver, held)).collect::<Vec<_>>(),
    "units": json!({ "agency": unit_answer(agency) }),
  }))
}

// What a unit's part came to: what it answered, or why it did not.
fn unit_answer<T: serde::Serialize>(asked: Result<T, PortFailure>) -> Value {
  match asked {
    Ok(one) => json!(one),
    Err(why) => json!({ "failure": format!("{why}") }),
  }
}

/// A removal carried out: the answer naming what it took, and what kept it from ending whole, where something did.
pub(super) struct Carried {
  pub answer: Value,
  pub unfinished: Option<Unfinished>,
}

/// What kept a removal from ending whole once its rows were taken.
pub(super) enum Unfinished {
  /// The agency did not forget the room, with its failure.
  Agency(String),
  /// Files or folders of the room stand still.
  Left(Vec<RemovalLeft>),
}

/// The first refusal the declarations say of the room, where one does.
pub(super) async fn refusal(receiver: &Receiver, room: i64) -> Result<Option<RoomRemovalRefusal>, Refusal> {
  Ok(refusals(&Facing { receiver, room }).await.map_err(store)?.into_iter().next())
}

/// The removal carried out: what it took, and anything it could not remove.
pub(super) async fn carry(receiver: &Receiver, room: i64, by: &str) -> Result<Carried, Refusal> {
  let facing = Facing { receiver, room };
  let folders = folders(&facing).await.unwrap_or_default();
  let mut archive = open(receiver).await?;
  let written = async {
    // Read before anything moves, so what is written is what the confirmation showed.
    let record = record(&mut archive, room).await?;
    let pictures = files(&mut archive, &record, room).await?;

    Ok::<_, sqlx::Error>((record, pictures))
  }
  .await;
  let _ = archive.close().await;
  let (record, pictures) = written.map_err(failed)?;

  // The other units' parts go through them, and every holder of live per-room state forgets the room.
  let agency = receiver.units().agency.forget_room(room, false).await;
  forget(receiver, room).await;

  // Read while the links stand: the removal takes them, and their rooms' talks start again without them.
  let linked = program_room::linked_to(receiver.db(), room).await.map_err(store)?;

  let mut archive = open(receiver).await?;
  let taken = async { take(&mut archive, &record, room).await }.await;
  let _ = archive.close().await;
  let counted = taken.map_err(failed)?;
  super::program_room::talks_start_again(receiver, &linked);

  let mut left: Vec<RemovalLeft> = vec![];
  let mut removed_pictures: Vec<String> = vec![];

  for path in pictures {
    let at = Path::new(&path);

    if !under(receiver, at) {
      left.push(RemovalLeft::OutsideDataRoot { path });
      continue;
    }

    match std::fs::remove_file(at) {
      Err(why) if why.kind() != std::io::ErrorKind::NotFound => left.push(RemovalLeft::NotRemoved {
        path,
        reason: why.to_string(),
      }),
      _ => removed_pictures.push(shown(receiver, at)),
    }
  }

  let mut removed_folders: Vec<Value> = vec![];

  for held in &folders {
    let path = shown(receiver, &held.path);

    if !under(receiver, &held.path) {
      left.push(RemovalLeft::OutsideDataRoot { path });
      continue;
    }

    match held.remove(receiver).await {
      Ok(()) => removed_folders.push(json!({ "what": held.what, "path": path })),
      Err(reason) => left.push(RemovalLeft::NotRemoved { path, reason }),
    }
  }

  let units = holders(receiver, room).await;

  if let Err(why) = crate::accounts::mark_removed(receiver.db(), room).await {
    println!("bmo-receiver: the room {room} was not marked removed: {}", why.detail);
  }

  if let Err(why) = crate::relations::room_let_go(receiver, room).await {
    println!("bmo-receiver: the room {room}'s owners were not let go in the relation store: {why}");
  }

  receiver.news().room_removed(room);
  eprintln!("bmo-receiver: the room {room}'s registration was removed, as {by} asked");

  let (goes, stays) = split(&counted);
  let unfinished = match &agency {
    Err(why) => Some(Unfinished::Agency(why.to_string())),
    Ok(_) if !left.is_empty() => Some(Unfinished::Left(left.clone())),
    Ok(_) => None,
  };
  let answer = json!({
    "room": room,
    "taken": goes,
    "cleared": stays,
    "pictures": removed_pictures,
    "settings": record.settings.taken,
    "folders": removed_folders,
    "holders": units,
    "units": json!({ "agency": unit_answer(agency) }),
    "couldNot": left,
  });

  Ok(Carried { answer, unfinished })
}

// Whether a path may be taken down: only under this data root.
fn under(receiver: &Receiver, path: &Path) -> bool {
  path.is_absolute() && path.starts_with(receiver.data_root().path())
}

// A database that did not answer the removal.
fn failed(why: sqlx::Error) -> Refusal {
  store(Fault::new(why.to_string()))
}

// The first refusal that stands against the holder's own removal: every one but the hold itself.
async fn refusal_to_holder(receiver: &Receiver, room: i64) -> Result<Option<RoomRemovalRefusal>, Refusal> {
  let said = refusals(&Facing { receiver, room }).await.map_err(store)?;

  Ok(said.into_iter().find(|why| *why != RoomRemovalRefusal::HeldRoom))
}

// The holder's own removal: no account's, so neither the administrator nor the room's leaders are asked for.
async fn remove_held(receiver: &Receiver, room: i64, holder: &str, dry_run: bool) -> Answered {
  if held::holder(receiver.db(), room).await.map_err(store)?.as_deref() != Some(holder) {
    return Err(refused(
      StatusCode::NOT_FOUND,
      "not-found",
      "no room of that number is held by that unit",
    ));
  }

  let refusal = refusal_to_holder(receiver, room).await?;

  if dry_run {
    return answered(shown_removal(receiver, room, refusal).await?);
  }

  if let Some(refusal) = refusal {
    return Err(code(&refusal));
  }

  answered(carry(receiver, room, holder).await?.answer)
}

/// A room's registration removed, its whole record with it; with `dryRun`, what the removal would do and nothing
/// written. Every caller meets first the guard every write in a private room meets; past it, the removal is the
/// administrator's in a room he governs, or, with `holder`, the holding unit's own, which names no account
/// (docs/receiver.md, 「Removing a room's registration」).
pub async fn remove(
  State(served): State<Served>,
  RoomPath(room): RoomPath<String>,
  raw: RawQuery,
  writer: Writer,
) -> Answered {
  let room = room
    .trim()
    .parse::<i64>()
    .map_err(|_| refused(StatusCode::BAD_REQUEST, "bad-request", "a room is named by its number"))?;
  let asked = super::query::<RemovalQuery>(raw)?;
  let receiver: Receiver = (*served.receiver).clone();
  let by = asked.by.trim();

  writer.room(&receiver, room).await?;

  if let Some(holder) = asked.holder.as_deref() {
    if writer.account().is_some() {
      return Err(refused(
        StatusCode::BAD_REQUEST,
        "bad-request",
        "a holder removes its room for no account",
      ));
    }

    return remove_held(&receiver, room, holder.trim(), asked.dry_run).await;
  }

  if !super::is_administrator(&receiver, by).await? {
    return Err(code(&RoomRemovalRefusal::NotAdministrator));
  }

  if !super::governs_room(&receiver, by, room).await? {
    return Err(super::not_room_leader("a room is removed"));
  }

  if asked.dry_run {
    return answered(shown_removal(&receiver, room, refusal(&receiver, room).await?).await?);
  }

  if let Some(refusal) = refusal(&receiver, room).await? {
    return Err(code(&refusal));
  }

  answered(carry(&receiver, room, by).await?.answer)
}
