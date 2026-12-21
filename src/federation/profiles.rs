//! The profiles of a federated room: each account of this server offers its name and picture to the rooms it is
//! in, and the other servers' offers are put on the numbers their people stand under here.

use std::collections::BTreeMap;

use ::federation::events::{Event, Kind, ProfileContent};
use ::federation::ids::{EventId, RoomId, UserId};
use ::federation::resolve::{Resolution, resolve};

use super::intake::{self, NotTaken};
use super::{Federation, incoming, outgoing, store};
use crate::accounts;
use crate::now_ms;
use crate::receiver::{Receiver, avatars};
use crate::store::{Fault, one, run};

// The name a person's number goes by, where one was given.
async fn given_name(receiver: &Receiver, sender: i64) -> Result<Option<String>, Fault> {
  let sql = r#"SELECT "name" FROM "people_names" WHERE "sender_id" = $1"#;
  let row = one(receiver.db(), sql, vec![sender.into()]).await?;

  Ok(row.map(|row| row.try_get::<String>("", "name")).transpose()?)
}

/// The name another server's person is shown by here: the one they offered, else their id.
pub async fn name_of(receiver: &Receiver, sender: i64, user: &UserId) -> Result<String, Fault> {
  Ok(given_name(receiver, sender).await?.unwrap_or_else(|| user.to_string()))
}

/// Offers the name and picture of an account of this server to a room it is in.
pub async fn offer(receiver: &Receiver, room: RoomId, account: i64) -> Result<(), NotTaken> {
  let Some(federation) = receiver.federation() else { return Ok(()) };
  let user = UserId::account(account, federation.name.clone())?;
  let sender = accounts::speaker(receiver, account)
    .await
    .map_err(|why| NotTaken::Store(Fault::new(format!("account {account} was not read: {why}"))))?;
  let name = given_name(receiver, sender).await?.unwrap_or_else(|| account.to_string());
  let sql = r#"SELECT "path" FROM "avatars" WHERE "kind" = 'person' AND "subject_id" = $1"#;
  let path = one(receiver.db(), sql, vec![sender.into()])
    .await?
    .map(|row| row.try_get::<Option<String>>("", "path"))
    .transpose()
    .map_err(Fault::from)?
    .flatten();
  let picture = match path {
    Some(path) => tokio::fs::read(path).await.ok(),
    None => None,
  };
  let avatar = match picture {
    Some(bytes) => {
      let (name, mime) = ("avatar.jpg".to_owned(), "image/jpeg".to_owned());

      Some(outgoing::attach(receiver.db(), federation, room, name, mime, &bytes).await?)
    }
    None => None,
  };
  let content = serde_json::to_value(ProfileContent { name, avatar })
    .map_err(|why| NotTaken::Store(Fault::new(why.to_string())))?;
  intake::emit(receiver.db(), federation, room, user, Kind::ProfileOffer, content).await?;

  Ok(())
}

/// An account's name changed: offered again to every federated room it is a member of.
pub async fn renamed(receiver: &Receiver, account: i64) -> Result<(), NotTaken> {
  let Some(federation) = receiver.federation() else { return Ok(()) };
  let user = UserId::account(account, federation.name.clone())?;
  for room in store::rooms(receiver.db()).await? {
    let known = resolve(room, &store::events(receiver.db(), room).await?)?;
    if known.state.members.contains_key(&user) {
      offer(receiver, room, account).await?;
    }
  }

  Ok(())
}

// The picture kept on another server's person, drawn afresh so that nothing but the picture comes with it.
async fn keep_picture(receiver: &Receiver, sender: i64, bytes: Vec<u8>) -> Result<(), Fault> {
  let Some(jpeg) = avatars::drawn(bytes).await else { return Ok(()) };
  let folder = receiver.data_root().avatars().join("person");
  let path = folder.join(format!("{sender}.jpg"));
  let failed = |why: std::io::Error| Fault::new(why.to_string());
  tokio::fs::create_dir_all(&folder).await.map_err(failed)?;
  tokio::fs::write(&path, jpeg).await.map_err(failed)?;
  run(
    receiver.db(),
    r#"INSERT INTO "avatars" ("kind", "subject_id", "photo_id", "path", "updated_at")
       VALUES ('person', $1, NULL, $2, $3)
       ON CONFLICT ("kind", "subject_id") DO UPDATE
         SET "path" = excluded."path", "updated_at" = excluded."updated_at""#,
    vec![sender.into(), path.to_string_lossy().into_owned().into(), now_ms().into()],
  )
  .await?;
  receiver.news().publish(&crate::events::avatars());

  Ok(())
}

/// Puts the latest offer of each other server's sender on its number.
pub async fn apply(
  receiver: &Receiver,
  federation: &Federation,
  room: RoomId,
  events: &BTreeMap<EventId, &Event>,
  known: &Resolution,
) -> Result<(), NotTaken> {
  let mut latest: BTreeMap<&UserId, ProfileContent> = BTreeMap::new();
  for id in &known.order {
    let offered = events.get(id).filter(|event| {
      event.body.kind == Kind::ProfileOffer && event.body.origin != federation.name && known.is_valid(id)
    });
    if let Some(event) = offered
      && let Ok(content) = serde_json::from_value(event.body.content.clone())
    {
      latest.insert(&event.body.sender, content);
    }
  }
  for (user, profile) in latest {
    let sender = incoming::number_of(receiver, user).await?;
    if given_name(receiver, sender).await?.as_deref() != Some(profile.name.as_str()) {
      accounts::name_identity(receiver.db(), sender, &profile.name).await?;
    }
    let Some(avatar) = profile.avatar else { continue };
    // A picture already had was already put on.
    if federation.folder.join("media").join(avatar.hash.to_string()).exists() {
      continue;
    }
    match incoming::blob(receiver, federation, room, &avatar, &incoming::holders(known, user.server()))
      .await
    {
      Ok(bytes) => keep_picture(receiver, sender, bytes).await?,
      Err(why) => eprintln!("bmo-receiver: federated room {room}: the picture of {user}: {why}"),
    }
  }

  Ok(())
}
