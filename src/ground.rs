//! The folders that are an account's own ground on this machine, which the acting-account route answers
//! and a unit opening a path a caller names judges that path against (docs/api.md, 「Supervisors」; the
//! agency's `docs/account-isolation.md`, 「A hosted entry's path」).
//!
//! Two units keep the ground: the agency keeps the account's isolation home and the work folder of every
//! agent it owns, and this unit keeps the folders of the rooms the account stands in. The route hands the
//! whole to whoever asks, so a unit never gathers folders of its own.

use receiver_ports::agency::RunGround;

use crate::accounts::{private_rooms_of, rooms_of};
use crate::chat_ids;
use crate::receiver::{NotReceived, Receiver};

/// The folders an account may open on this machine: what the agency answers of it, its isolation home and
/// the work folder of each of its agents, then every room it stands in, in room order, each with the three
/// folders of its kept files, its pictures and its outbox in store order.
///
/// A folder is answered whether or not it stands yet. The ground says where an account's work may stand,
/// not that a folder already does, and the opening of a path decides by walking beneath the folder.
pub async fn folders(receiver: &Receiver, account: i64) -> Result<Vec<String>, NotReceived> {
  let mut folders = receiver.units().agency.person_ground(account).await?.folders;

  let mut rooms: Vec<i64> = rooms_of(receiver.db(), account).await?;

  rooms.extend(private_rooms_of(receiver, account).await?);
  rooms.sort_unstable();
  rooms.dedup();

  folders.extend(room_folders(receiver, &rooms));

  Ok(folders)
}

/// The folders an organisation unit's agent may open on this machine: what the agency answers of the unit, the
/// work folder of every agent it owns, then the three folders of every room that names the agent, in room order.
pub async fn unit_folders(receiver: &Receiver, unit: i64, agent: &str) -> Result<Vec<String>, NotReceived> {
  let mut folders = receiver.units().agency.unit_ground(unit).await?.folders;
  let rooms: Vec<i64> = chat_ids(
    receiver.db(),
    r#"SELECT "chat_id" FROM "room_supervisors" WHERE "supervisor" = $1 ORDER BY "chat_id""#,
    vec![agent.into()],
  )
  .await?;

  folders.extend(room_folders(receiver, &rooms));

  Ok(folders)
}

/// The folders a job's run may open on this machine: those the agency answers for the run, its account's ground
/// with the worker's own work and workbench folders, then every room that account stands in, each once.
pub async fn run_folders(receiver: &Receiver, run: RunGround) -> Result<Vec<String>, NotReceived> {
  let mut folders = run.folders;

  for folder in self::folders(receiver, run.account).await? {
    if !folders.contains(&folder) {
      folders.push(folder);
    }
  }

  Ok(folders)
}

/// The three folders of each room's kept files, its pictures and its outbox, in the rooms' order.
pub fn room_folders(receiver: &Receiver, rooms: &[i64]) -> Vec<String> {
  let root = receiver.data_root();

  rooms
    .iter()
    .flat_map(|room| {
      root
        .room_store_folders(*room)
        .into_iter()
        .map(|folder| folder.to_string_lossy().into_owned())
    })
    .collect()
}
