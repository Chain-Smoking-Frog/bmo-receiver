//! The console's accounts as the receiver keeps them (docs/receiver.md, 「Console rooms and accounts」): each
//! account's record identity, a room's members by account, and the private rooms one account alone speaks in. The
//! accounts themselves are the web unit's; the receiver keeps only what its rooms need of them.

use std::collections::BTreeMap;

use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};

use crate::receiver::wake::agents::Designated;
use crate::receiver::{NotReceived, Receiver};
use crate::roads::Road;
use crate::roads::record::{keep_sender_mark, next_sender};
use crate::store::Fault;
use crate::{all, chat_ids, now_ms, one, run};

/// How often an identity is tried for before the fault stands: two accounts made at once may reach for one number.
const TRIES: usize = 3;

/// The key an account's record identity stands under among the record's numbered people, apart from every agent's
/// name.
pub fn identity_key(account: i64) -> String {
  format!("account:{account}")
}

/// An account's record identity, where it stands.
pub async fn identity_of<C: ConnectionTrait>(db: &C, account: i64) -> Result<Option<i64>, Fault> {
  numbered_as(db, &identity_key(account)).await
}

async fn numbered_as<C: ConnectionTrait>(db: &C, key: &str) -> Result<Option<i64>, Fault> {
  one(
    db,
    r#"SELECT "sender_id" FROM "provider_users" WHERE "provider" = $1 AND "user_id" = $2"#,
    vec![Road::Record.key().into(), key.into()],
  )
  .await?
  .map(|row| row.try_get::<i64>("", "sender_id"))
  .transpose()
  .map_err(Fault::from)
}

/// An account's record identity, made where it does not stand, and the same number every time after.
pub async fn identity(db: &DatabaseConnection, account: i64) -> Result<i64, Fault> {
  numbered(db, &identity_key(account)).await
}

/// The record's sender number standing under `key` among its numbered people, made where none does.
pub async fn numbered(db: &DatabaseConnection, key: &str) -> Result<i64, Fault> {
  let road = Road::Record.key();
  let mut fault = None;

  for _ in 0..TRIES {
    if let Some(held) = numbered_as(db, key).await? {
      return Ok(held);
    }

    let sender = next_sender(db, road).await?;
    let made = run(
      db,
      r#"INSERT INTO "provider_users" ("provider", "user_id", "sender_id") VALUES ($1, $2, $3)
         ON CONFLICT ("provider", "user_id") DO NOTHING"#,
      vec![road.into(), key.into(), sender.into()],
    )
    .await;

    if let Err(why) = made {
      fault = Some(why);
    }
  }

  match numbered_as(db, key).await? {
    Some(held) => Ok(held),
    None => Err(fault.unwrap_or_else(|| Fault::new(format!("{key} was given no number")))),
  }
}

/// A record identity of its own for a person with no account, first heard by their voice, named `name`.
pub async fn guest(db: &DatabaseConnection, name: &str) -> Result<i64, Fault> {
  let road = Road::Record.key();
  let user = format!("voice:{:032x}", rand::random::<u128>());
  let mut fault = None;

  for _ in 0..TRIES {
    let sender = next_sender(db, road).await?;
    let made = run(
      db,
      r#"INSERT INTO "provider_users" ("provider", "user_id", "sender_id") VALUES ($1, $2, $3)"#,
      vec![road.into(), user.clone().into(), sender.into()],
    )
    .await;

    match made {
      Ok(_) => {
        name_identity(db, sender, name).await?;

        return Ok(sender);
      }
      Err(why) => fault = Some(why),
    }
  }

  Err(fault.unwrap_or_else(|| Fault::new("a person heard by voice was given no identity")))
}

/// The name a record identity goes by from now: given by `PUT /accounts/{account}/identity` and by every word, file
/// or forward of the account that carries one, so every reading of the person's name answers the latest of them.
pub async fn name_identity(db: &DatabaseConnection, sender: i64, name: &str) -> Result<(), Fault> {
  run(
    db,
    r#"INSERT INTO "people_names" ("sender_id", "name", "named_at") VALUES ($1, $2, $3)
       ON CONFLICT ("sender_id") DO UPDATE SET "name" = EXCLUDED."name", "named_at" = EXCLUDED."named_at""#,
    vec![sender.into(), name.into(), now_ms().into()],
  )
  .await?;

  Ok(())
}

/// A member of a room by account: who let it in and when, both none for a private room's own account, which
/// nobody let in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
  pub account: i64,
  pub added_by: Option<i64>,
  pub added_at: Option<i64>,
}

fn member_of(row: &sea_orm::QueryResult) -> Result<Member, Fault> {
  Ok(Member {
    account: row.try_get("", "account")?,
    added_by: Some(row.try_get("", "added_by")?),
    added_at: Some(row.try_get("", "added_at")?),
  })
}

/// The room's members by account now, in the order they were let in.
pub async fn members(db: &DatabaseConnection, chat_id: i64) -> Result<Vec<Member>, Fault> {
  all(
    db,
    r#"SELECT "account", "added_by", "added_at" FROM "room_accounts"
       WHERE "chat_id" = $1 AND "left_at" IS NULL ORDER BY "added_at", "account""#,
    vec![chat_id.into()],
  )
  .await?
  .iter()
  .map(member_of)
  .collect()
}

/// The account as a member of the room now, where it is one.
pub async fn member(db: &DatabaseConnection, chat_id: i64, account: i64) -> Result<Option<Member>, Fault> {
  one(
    db,
    r#"SELECT "account", "added_by", "added_at" FROM "room_accounts"
       WHERE "chat_id" = $1 AND "account" = $2 AND "left_at" IS NULL"#,
    vec![chat_id.into(), account.into()],
  )
  .await?
  .as_ref()
  .map(member_of)
  .transpose()
}

/// An account let into a room by `by`: the member as it stands, and whether it was let in now rather than being
/// one already.
pub async fn let_in(
  db: &DatabaseConnection,
  chat_id: i64,
  account: i64,
  by: i64,
) -> Result<(Member, bool), Fault> {
  let made = run(
    db,
    r#"INSERT INTO "room_accounts" ("chat_id", "account", "added_by", "added_at") VALUES ($1, $2, $3, $4)
       ON CONFLICT ("chat_id", "account") DO UPDATE
         SET "added_by" = excluded."added_by", "added_at" = excluded."added_at", "left_by" = NULL, "left_at" = NULL
         WHERE "room_accounts"."left_at" IS NOT NULL"#,
    vec![chat_id.into(), account.into(), by.into(), now_ms().into()],
  )
  .await?;
  let standing = member(db, chat_id, account)
    .await?
    .ok_or_else(|| Fault::new(format!("account {account} stands in no room {chat_id} once let in")))?;

  Ok((standing, made > 0))
}

/// An account taken out of a room by `by`, itself where it leaves: whether it was a member until now.
pub async fn take_out(db: &DatabaseConnection, chat_id: i64, account: i64, by: i64) -> Result<bool, Fault> {
  let taken = run(
    db,
    r#"UPDATE "room_accounts" SET "left_by" = $3, "left_at" = $4
       WHERE "chat_id" = $1 AND "account" = $2 AND "left_at" IS NULL"#,
    vec![chat_id.into(), account.into(), by.into(), now_ms().into()],
  )
  .await?;

  Ok(taken > 0)
}

/// A room member's rights over its people, beside its membership: whether it may let a person in and take a member
/// out. None of them is granted by being a member; a manager grants them (docs/receiver.md, 「Console rooms and
/// accounts」).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grants {
  pub let_in: bool,
  pub take_out: bool,
}

/// One of a member's rights a manager grants or takes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Right {
  LetIn,
  TakeOut,
}

impl Right {
  /// The column the right stands in.
  fn column(self) -> &'static str {
    match self {
      Self::LetIn => "let_in",
      Self::TakeOut => "take_out",
    }
  }

  /// The row a grant of this right alone, as it first stands.
  fn first(self) -> (bool, bool) {
    match self {
      Self::LetIn => (true, false),
      Self::TakeOut => (false, true),
    }
  }
}

/// A member's rights now, none where the room holds no row for it.
pub async fn grants(db: &DatabaseConnection, chat_id: i64, account: i64) -> Result<Grants, Fault> {
  let held = one(
    db,
    r#"SELECT "let_in", "take_out" FROM "room_grants" WHERE "chat_id" = $1 AND "account" = $2"#,
    vec![chat_id.into(), account.into()],
  )
  .await?;

  match held {
    Some(row) => Ok(Grants {
      let_in: row.try_get("", "let_in")?,
      take_out: row.try_get("", "take_out")?,
    }),
    None => Ok(Grants::default()),
  }
}

/// One of a member's rights granted, the row stood where it does not stand: the rights as they now stand. Granting a
/// right the member holds already changes nothing.
pub async fn grant(
  db: &DatabaseConnection,
  chat_id: i64,
  account: i64,
  right: Right,
) -> Result<Grants, Fault> {
  let (let_in, take_out) = right.first();
  run(
    db,
    &format!(
      r#"INSERT INTO "room_grants" ("chat_id", "account", "let_in", "take_out") VALUES ($1, $2, $3, $4)
         ON CONFLICT ("chat_id", "account") DO UPDATE SET "{}" = TRUE"#,
      right.column()
    ),
    vec![chat_id.into(), account.into(), let_in.into(), take_out.into()],
  )
  .await?;

  grants(db, chat_id, account).await
}

/// One of a member's rights taken back; the row goes where neither right stands any more. Whether the right was
/// held until now.
pub async fn revoke(
  db: &DatabaseConnection,
  chat_id: i64,
  account: i64,
  right: Right,
) -> Result<bool, Fault> {
  let taken = run(
    db,
    &format!(
      r#"UPDATE "room_grants" SET "{}" = FALSE
         WHERE "chat_id" = $1 AND "account" = $2 AND "{}""#,
      right.column(),
      right.column()
    ),
    vec![chat_id.into(), account.into()],
  )
  .await?;
  run(
    db,
    r#"DELETE FROM "room_grants" WHERE "chat_id" = $1 AND "account" = $2 AND NOT "let_in" AND NOT "take_out""#,
    vec![chat_id.into(), account.into()],
  )
  .await?;

  Ok(taken > 0)
}

/// The rooms an account is a member of now, by account, in room order.
pub async fn rooms_of(db: &DatabaseConnection, account: i64) -> Result<Vec<i64>, Fault> {
  chat_ids(
    db,
    r#"SELECT "chat_id" FROM "room_accounts" WHERE "account" = $1 AND "left_at" IS NULL ORDER BY "chat_id""#,
    vec![account.into()],
  )
  .await
}

/// The supervisor's own room on the record, where it was given one.
pub async fn room_of_supervisor(db: &DatabaseConnection, name: &str) -> Result<Option<i64>, Fault> {
  one(
    db,
    r#"SELECT "chat_id" FROM "provider_rooms" WHERE "provider" = $1 AND "room_id" = $2"#,
    vec![Road::Record.key().into(), name.into()],
  )
  .await?
  .map(|row| row.try_get::<i64>("", "chat_id"))
  .transpose()
  .map_err(Fault::from)
}

/// The account the web unit links to the owner's sender, where it links one.
pub async fn owner_account(receiver: &Receiver) -> Result<Option<i64>, NotReceived> {
  account_of_sender(receiver, receiver.owner_id()).await
}

/// Every sender of the owner's: his number first, then the others the web unit links to his account; his number
/// alone where the web unit cannot say.
pub async fn owner_senders(receiver: &Receiver) -> Vec<i64> {
  let owner = receiver.owner_id();
  let linked = match owner_account(receiver).await {
    Ok(Some(account)) => receiver.units().web.senders_of_user(&account.to_string()).await,
    Ok(None) => Ok(Vec::new()),
    Err(why) => {
      eprintln!("bmo-receiver: the owner's account was not read, so his own number stands alone: {why}");
      Ok(Vec::new())
    }
  };
  let linked = linked.unwrap_or_else(|why| {
    eprintln!("bmo-receiver: the owner's senders were not read, so his own number stands alone: {why}");
    Vec::new()
  });

  std::iter::once(owner)
    .chain(linked.into_iter().filter(|sender| *sender != owner))
    .collect()
}

/// The account the web unit links to a sender, where it links one: the owner's sender as anyone's.
pub async fn account_of_sender(receiver: &Receiver, sender: i64) -> Result<Option<i64>, NotReceived> {
  let user = receiver.units().web.user_of_sender(sender).await?;

  Ok(user.and_then(|user| user.trim().parse::<i64>().ok()))
}

/// The rooms the record keeps private to an account, in the order its one private room is chosen from
/// (docs/receiver.md, 「Console rooms and accounts」): a room of the person's own before the own room of a BMO the
/// account owns, and the lowest number within each.
pub async fn private_room_candidates(db: &DatabaseConnection, account: i64) -> Result<Vec<i64>, Fault> {
  all(
    db,
    r#"SELECT k."chat_id" FROM "private_rooms" k WHERE k."account" = $1
       ORDER BY EXISTS (SELECT 1 FROM "provider_rooms" p
                         WHERE p."provider" = $2 AND p."chat_id" = k."chat_id"
                           AND p."room_id" <> k."chat_id"::text AND p."room_id" NOT LIKE 'owner-room:%'),
                k."chat_id""#,
    vec![account.into(), Road::Record.key().into()],
  )
  .await?
  .iter()
  .map(|row| row.try_get::<i64>("", "chat_id").map_err(Fault::from))
  .collect()
}

/// The one private room of an account, found the same way for everyone (docs/receiver.md, 「Console rooms and
/// accounts」): among the rooms the record keeps private to it ([`private_room_candidates`]), those the relation
/// store says the account owns; the first of them that is not speechless, one where no chat service holding it
/// speaks with an account of its own ([`crate::roads::added::speechless`]), else the first of them all; none where
/// none stands. A store that does not answer finds none, as a room whose account is not known reads sealed. One
/// room alone stands whether or not its voices can be read, since no other could be chosen.
pub async fn private_room_of(receiver: &Receiver, account: i64) -> Result<Option<i64>, Fault> {
  let mut candidates = Vec::new();

  for room in private_room_candidates(receiver.db(), account).await? {
    if owned_by(receiver, account, room).await {
      candidates.push(room);
    }
  }

  for room in &candidates {
    match crate::roads::added::speechless(receiver.roads(), *room).await {
      Ok(true) => {}
      Ok(false) => return Ok(Some(*room)),
      Err(_) if candidates.len() == 1 => return Ok(Some(*room)),
      Err(why) => return Err(why.into()),
    }
  }

  if let Some(room) = candidates.first() {
    println!(
      "bmo-receiver: every private room of account {account} is one no chat service speaks in with its own voice, \
       so the first, {room}, stands"
    );
  }

  Ok(candidates.first().copied())
}

/// An account's one private room found the same way for everyone: the room the record keeps (`private_room_of`),
/// else a one-to-one a chat service holds with one of the senders the web unit links to the account, kept as the
/// account's once [`privacy`] reads it so; none where neither stands. Where the receiver reads strictly, a sender
/// whose one-to-one could not be read is an error where no other sender's is found.
pub async fn private_room_found(receiver: &Receiver, account: i64) -> Result<Option<i64>, String> {
  if let Some(room) = private_room_of(receiver, account).await.map_err(|why| why.detail)? {
    return Ok(Some(room));
  }

  let senders = receiver
    .units()
    .web
    .senders_of_user(&account.to_string())
    .await
    .map_err(|why| why.to_string())?;

  let removed = removed_rooms(receiver.db()).await.map_err(|why| why.detail)?;

  let mut unread = None;

  for sender in senders {
    let named = receiver.roads().one_to_one_with(sender).await;
    let Some(Some(room)) = receiver.roads().or_unread(named, &mut unread)? else {
      continue;
    };

    if removed.contains(&room) {
      println!(
        "bmo-receiver: account {account}'s one-to-one {room} was removed from the console, so it is not taken up"
      );
      continue;
    }

    let private = privacy(receiver, room).await.map_err(|why| why.to_string());

    if receiver.roads().or_unread(private, &mut unread)? == Some(Privacy::Of(account)) {
      return Ok(Some(room));
    }
  }

  unread.map_or(Ok(None), Err)
}

/// The setting that lists the rooms whose registration was removed, so a chat service's one-to-one is never taken
/// up again on its say alone; a room that speaks again is registered anew by its own words.
pub const REMOVED: &str = "removed_rooms";

/// The rooms whose registration was removed (docs/receiver.md, 「Removing a room's registration」).
pub async fn removed_rooms(db: &DatabaseConnection) -> Result<std::collections::BTreeSet<i64>, Fault> {
  let held = crate::store::settings::get(db, REMOVED).await?;

  Ok(held.and_then(|held| serde_json::from_str(&held).ok()).unwrap_or_default())
}

/// A removed room kept again, by its own words or an addition, is no longer marked removed.
pub async fn unmark_removed(db: &DatabaseConnection, room: i64) -> Result<(), Fault> {
  let mut removed = removed_rooms(db).await?;

  if removed.remove(&room) {
    let listed = serde_json::to_string(&removed).unwrap_or_default();

    crate::store::settings::set(db, REMOVED, &listed).await?;
  }

  Ok(())
}

/// A room marked removed, so no notice takes it up again as anyone's private room.
pub async fn mark_removed(db: &DatabaseConnection, room: i64) -> Result<(), Fault> {
  let mut removed = removed_rooms(db).await?;

  if removed.insert(room) {
    let listed = serde_json::to_string(&removed).unwrap_or_default();

    crate::store::settings::set(db, REMOVED, &listed).await?;
  }

  Ok(())
}

/// The person a notice concerns, by whom their private room is found (docs/voiced-notices.md, 「The rule」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Concerned {
  /// An account, by its number.
  Account(i64),
  /// Every platform administrator, by the accounts the relation store names so: what concerns the deployment as
  /// a whole.
  Administrator,
}

impl std::fmt::Display for Concerned {
  fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Self::Account(account) => write!(out, "account {account}"),
      Self::Administrator => out.write_str("the administrators"),
    }
  }
}

/// The private room of the person a notice concerns, found the same way for everyone; none where it is not found,
/// which the journal says with what the notice was, and never another person's room in its place. What stands in
/// one room (an order, a session's room) belongs to one account: where it concerns the administrators as a whole,
/// no one room stands for them and it goes nowhere.
pub async fn concerned_room(receiver: &Receiver, who: Concerned, what: &str) -> Option<i64> {
  if who == Concerned::Administrator {
    println!("bmo-receiver: {what} concerns no one account, so no one room is told");
    return None;
  }

  concerned_rooms(receiver, who, what).await.into_iter().next()
}

/// Every private room a notice that is only told goes to: the one of the person it concerns, or each
/// administrator's where it concerns the deployment as a whole; none where none is found.
pub async fn concerned_rooms(receiver: &Receiver, who: Concerned, what: &str) -> Vec<i64> {
  let account = match who {
    Concerned::Administrator => {
      let rooms = receiver.administrators_private_rooms().await;

      if rooms.is_empty() {
        println!("bmo-receiver: {what} concerns {who}, who have no private room, so it goes nowhere");
      }

      return rooms;
    }
    Concerned::Account(account) => account,
  };

  match private_room_found(receiver, account).await {
    Ok(room) => found(room, who, what).into_iter().collect(),
    Err(why) => {
      println!(
        "bmo-receiver: {what} concerns {who}, whose private room was not read, so it goes nowhere: {why}"
      );

      Vec::new()
    }
  }
}

/// The private room of the account an agent belongs to, the account the agency registers as its owner: none where it
/// names no account or the account has none (docs/receiver.md, 「Who may do what」). A supervisor of one room has
/// none, so nothing of its own is ever told outside that room.
pub async fn agents_private_room(receiver: &Receiver, agent: &str) -> Option<i64> {
  match crate::receiver::wake::agents::bound_room(receiver, agent).await {
    Ok(None) => {}
    Ok(Some(_)) => return None,
    Err(why) => {
      println!("bmo-receiver: whether {agent} is a supervisor of one room was not read: {why}");
      return None;
    }
  }

  match concerned_with(receiver, agent).await {
    Concerned::Account(account) => private_room_found(receiver, account).await.unwrap_or_else(|why| {
      println!("bmo-receiver: the private room of {agent}'s owner was not read: {why}");
      None
    }),
    Concerned::Administrator => None,
  }
}

/// The private room an agent's work is told in: its owner account's, where the agency names one, else the
/// default answerer's owner account's, the account a supervisor no one owns acts as.
pub async fn agents_or_deployments_private_room(receiver: &Receiver, agent: &str) -> Option<i64> {
  match concerned_with(receiver, agent).await {
    Concerned::Account(_) => agents_private_room(receiver, agent).await,
    Concerned::Administrator => agents_private_room(receiver, &receiver.default_answerer()).await,
  }
}

/// The person what befalls a supervisor concerns: the account that owns it, where the agency names one, and
/// `Administrator` otherwise, no account's, whose matters go to no single private room.
pub async fn concerned_with(receiver: &Receiver, agent: &str) -> Concerned {
  let owning = match receiver.agents().await {
    Ok(listed) => listed
      .agents
      .iter()
      .map(|named| Designated::of(named, ""))
      .find(|named| named.name == agent),
    Err(why) => {
      println!("bmo-receiver: whose supervisor {agent} is was not read: {why}");
      None
    }
  };

  owning
    .and_then(|named| named.owner_account)
    .map_or(Concerned::Administrator, Concerned::Account)
}

// A private room found, or the journal's line that none was.
fn found(room: Option<i64>, who: Concerned, what: &str) -> Option<i64> {
  if room.is_none() {
    println!("bmo-receiver: {what} concerns {who}, who has no private room, so it goes nowhere");
  }

  room
}

/// Whose private room a room is (docs/receiver.md, 「Console rooms and accounts」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Privacy {
  /// No one's: a group room, whoever is left in it.
  Shared,
  /// One account's: the owner's private room to the owner's account, a BMO's own room to its supervisor's owner
  /// account.
  Of(i64),
  /// A private room whose account is not known yet, so no account writes in it: the owner's private room while the
  /// web unit links no account to the owner's sender.
  Sealed,
}

impl Privacy {
  /// The account it is private to, where one is known.
  pub fn account(self) -> Option<i64> {
    match self {
      Self::Of(account) => Some(account),
      Self::Shared | Self::Sealed => None,
    }
  }

  /// Whether it is a private room whose account is not known yet.
  pub fn sealed(self) -> bool {
    self == Self::Sealed
  }

  /// The privacy a kept row states: its account, or sealed where it names none.
  pub fn kept(account: Option<i64>) -> Self {
    account.map_or(Self::Sealed, Self::Of)
  }
}

/// What the record keeps of whose private room a room is: none for a room it keeps no row of.
pub async fn kept_privacy(db: &DatabaseConnection, chat_id: i64) -> Result<Option<Privacy>, Fault> {
  one(
    db,
    r#"SELECT "account" FROM "private_rooms" WHERE "chat_id" = $1"#,
    vec![chat_id.into()],
  )
  .await?
  .map(|row| row.try_get::<Option<i64>>("", "account").map(Privacy::kept))
  .transpose()
  .map_err(Fault::from)
}

/// Every room the record keeps as private, each with its privacy.
pub async fn kept_private_rooms(db: &DatabaseConnection) -> Result<BTreeMap<i64, Privacy>, Fault> {
  all(db, r#"SELECT "chat_id", "account" FROM "private_rooms" ORDER BY "chat_id""#, vec![])
    .await?
    .iter()
    .map(|row| {
      Ok((
        row.try_get::<i64>("", "chat_id")?,
        Privacy::kept(row.try_get::<Option<i64>>("", "account")?),
      ))
    })
    .collect::<Result<BTreeMap<i64, Privacy>, sea_orm::DbErr>>()
    .map_err(Fault::from)
}

/// A room kept as a private room: to `account`, or sealed where none is known. A sealed row is filled in once its
/// account is known, and an account once kept never changes or clears; whether the record changed.
pub async fn keep_private(
  db: &DatabaseConnection,
  chat_id: i64,
  account: Option<i64>,
) -> Result<bool, Fault> {
  let written = run(
    db,
    r#"INSERT INTO "private_rooms" ("chat_id", "account", "written_at") VALUES ($1, $2, $3)
       ON CONFLICT ("chat_id") DO UPDATE SET "account" = excluded."account", "written_at" = excluded."written_at"
         WHERE "private_rooms"."account" IS NULL AND excluded."account" IS NOT NULL"#,
    vec![chat_id.into(), account.into(), now_ms().into()],
  )
  .await?;

  if written > 0 {
    unmark_removed(db, chat_id).await?;
  }

  Ok(written > 0)
}

/// Whose private room a room is: the record's own row (docs/receiver.md, 「Console rooms and accounts」). No read
/// assigns a room to an account on what the agency lists: a BMO's own room is assigned by the addition that makes it
/// and by the one pass after the record began keeping rooms. A room a chat service says is one person's one-to-one
/// with the account is that person's private room once the web unit links the person's sender to an account, the
/// owner's sender as anyone's, and is kept from then on; while it links none, or does not answer, the room is
/// sealed: private, and nobody's to write in.
pub async fn privacy(receiver: &Receiver, chat_id: i64) -> Result<Privacy, NotReceived> {
  let kept = kept_privacy(receiver.db(), chat_id).await?;

  if let Some(Privacy::Of(account)) = kept {
    return Ok(Privacy::Of(account));
  }

  let Some(person) = receiver.roads().said_private_to(chat_id).await? else {
    return Ok(kept.unwrap_or(Privacy::Shared));
  };

  match account_of_sender(receiver, person).await {
    Ok(Some(account)) => {
      if keep_private(receiver.db(), chat_id, Some(account)).await? {
        crate::relations::room_changed(receiver, chat_id).await;
      }

      Ok(Privacy::Of(account))
    }
    Ok(None) => {
      keep_private(receiver.db(), chat_id, None).await?;

      Ok(Privacy::Sealed)
    }
    Err(why) => {
      println!(
        "chat {chat_id}: the one-to-one reads sealed, since the web unit did not answer whose it is: {why}"
      );

      Ok(Privacy::Sealed)
    }
  }
}

/// Whether a room holds one person and one supervisor. A private room, of an account or sealed, does; any other room
/// does where the receiver holds it alone, one account is its member and it names at most one supervisor, the
/// default answerer standing where it names none. A chat service's member list is never read for it.
pub async fn person_and_supervisor(
  receiver: &Receiver,
  chat_id: i64,
  privacy: Privacy,
) -> Result<bool, Fault> {
  if privacy != Privacy::Shared {
    return Ok(true);
  }

  Ok(
    receiver.roads().record_alone(chat_id).await?
      && members(receiver.db(), chat_id).await?.len() == 1
      && crate::receiver::figures::answerers(receiver.db(), chat_id).await?.len() <= 1,
  )
}

/// Whether a room holds the person the agent serves and the agent alone, so that person may see work of any room
/// there (docs/receiver.md, 「The event stream」): anything that cannot be read says it does not.
pub async fn holds_the_served_alone(receiver: &Receiver, agent: &str, chat_id: i64) -> bool {
  served_alone(receiver, agent, chat_id).await.unwrap_or_else(|why| {
    println!("chat {chat_id}: whether only {agent} and its person are in it was not read, so not: {why}");
    false
  })
}

async fn served_alone(receiver: &Receiver, agent: &str, chat_id: i64) -> Result<bool, String> {
  let Concerned::Account(account) = concerned_with(receiver, agent).await else {
    return Ok(false);
  };

  if private_account(receiver, chat_id).await.map_err(|why| why.to_string())? == Some(account) {
    return Ok(true);
  }

  // A room shared with other servers holds people no account here names.
  if privacy(receiver, chat_id).await.map_err(|why| why.to_string())? != Privacy::Shared
    || receiver.roads().federated(chat_id).await?
  {
    return Ok(false);
  }

  let members = members(receiver.db(), chat_id).await.map_err(|why| why.detail)?;

  if !matches!(members.as_slice(), [only] if only.account == account)
    || !person_and_supervisor(receiver, chat_id, Privacy::Shared)
      .await
      .map_err(|why| why.detail)?
  {
    return Ok(false);
  }

  // The console shows a room to whoever has spoken in it, so another person's words put them in it.
  let mut numbers = receiver
    .units()
    .web
    .senders_of_user(&account.to_string())
    .await
    .map_err(|why| why.to_string())?;

  numbers.push(speaker(receiver, account).await.map_err(|why| why.to_string())?);

  let spoke = all(
    receiver.db(),
    r#"SELECT DISTINCT "sender_id" FROM "messages"
       WHERE "chat_id" = $1 AND "agent_name" IS NULL AND "sender_id" IS NOT NULL
         AND "sender_id" NOT IN (SELECT "sender_id" FROM "messages"
                                 WHERE "chat_id" = $1 AND "agent_name" IS NOT NULL AND "sender_id" IS NOT NULL)"#,
    vec![chat_id.into()],
  )
  .await
  .map_err(|why| why.detail)?;

  for row in &spoke {
    let sender: i64 = row.try_get("", "sender_id").map_err(|why| why.to_string())?;

    if !numbers.contains(&sender) {
      return Ok(false);
    }
  }

  Ok(true)
}

/// Whether a room is a private room of an account the relation store names a platform administrator: read off
/// the account the room is kept private to, never off a mark on the room.
pub async fn private_to_administrator(receiver: &Receiver, chat_id: i64) -> bool {
  let Ok(Some(account)) = private_account(receiver, chat_id).await else {
    return false;
  };

  crate::relations::platform_admin(receiver, &account.to_string())
    .await
    .unwrap_or_else(|why| {
      println!("bmo-receiver: whether account {account} is a platform administrator was not read: {why}");
      false
    })
}

/// The account a room is private to, where one is known: the account the record keeps it private to, where the
/// relation store says that account owns it (docs/receiver.md, 「Who may do what」).
pub async fn private_account(receiver: &Receiver, chat_id: i64) -> Result<Option<i64>, NotReceived> {
  let Some(account) = privacy(receiver, chat_id).await?.account() else {
    return Ok(None);
  };

  Ok(owned_by(receiver, account, chat_id).await.then_some(account))
}

// Whether the relation store says the account owns the room; a store that does not answer says no, logged.
async fn owned_by(receiver: &Receiver, account: i64, chat_id: i64) -> bool {
  crate::relations::owns_room(receiver, account, chat_id).await.unwrap_or_else(|why| {
    println!(
      "chat {chat_id}: whether account {account} owns the room was not read, so it reads as not its: {why}"
    );
    false
  })
}

/// The private rooms of an account the record keeps: the own rooms of the supervisors it owns, and the one-to-ones
/// its person's linked senders hold with the account, as [`privacy`] keeps them.
pub async fn private_rooms_of(receiver: &Receiver, account: i64) -> Result<Vec<i64>, NotReceived> {
  Ok(
    kept_private_rooms(receiver.db())
      .await?
      .into_iter()
      .filter_map(|(room, privacy)| (privacy == Privacy::Of(account)).then_some(room))
      .collect(),
  )
}

/// The sender an account's words in the console stand under: the owner's own sender for the account the web unit
/// links to it, so whatever the receiver reads as the owner's (his commands, the agents his words wake) holds for
/// them, and the account's record identity, made where it is missing, for every other.
pub async fn speaker(receiver: &Receiver, account: i64) -> Result<i64, NotReceived> {
  if owner_account(receiver).await? == Some(account) {
    return Ok(receiver.owner_id());
  }

  Ok(identity(receiver.db(), account).await?)
}

/// The rooms the record keeps as the account's private rooms, in room order: never a sealed one, which names none.
pub async fn kept_private_rooms_of(db: &DatabaseConnection, account: i64) -> Result<Vec<i64>, Fault> {
  chat_ids(
    db,
    r#"SELECT "chat_id" FROM "private_rooms" WHERE "account" = $1 ORDER BY "chat_id""#,
    vec![account.into()],
  )
  .await
}

/// What an account's removal takes beside its private rooms, each a number of rows (docs/receiver.md, 「An
/// account's removal」).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccountRows {
  /// Its rows as a member of a room that is not its private room.
  pub memberships: i64,
  /// Its rights over the people of a room that is not its private room.
  pub grants: i64,
  /// Its record identity.
  pub identities: i64,
  /// The name its record identity goes by.
  pub names: i64,
  /// Its record identity muted in a room that is not its private room.
  pub mutes: i64,
  /// The pictures set on its record identity.
  pub pictures: i64,
}

// How many rows one count reads.
async fn counted(db: &DatabaseConnection, sql: &str, values: Vec<sea_orm::Value>) -> Result<i64, Fault> {
  Ok(
    one(db, sql, values)
      .await?
      .map(|row| row.try_get::<i64>("", "n"))
      .transpose()?
      .unwrap_or(0),
  )
}

/// What the account's removal would take beside its private rooms now, nothing written: a row in one of its private
/// rooms is that room's, and goes with it.
pub async fn account_rows(db: &DatabaseConnection, account: i64) -> Result<AccountRows, Fault> {
  let memberships = counted(
    db,
    r#"SELECT count(*) AS "n" FROM "room_accounts" WHERE "account" = $1
       AND "chat_id" NOT IN (SELECT "chat_id" FROM "private_rooms" WHERE "account" = $1)"#,
    vec![account.into()],
  )
  .await?;
  let grants = counted(
    db,
    r#"SELECT count(*) AS "n" FROM "room_grants" WHERE "account" = $1
       AND "chat_id" NOT IN (SELECT "chat_id" FROM "private_rooms" WHERE "account" = $1)"#,
    vec![account.into()],
  )
  .await?;
  let Some(sender) = identity_of(db, account).await? else {
    return Ok(AccountRows {
      memberships,
      grants,
      ..AccountRows::default()
    });
  };
  let names = counted(
    db,
    r#"SELECT count(*) AS "n" FROM "people_names" WHERE "sender_id" = $1"#,
    vec![sender.into()],
  )
  .await?;
  let mutes = counted(
    db,
    r#"SELECT count(*) AS "n" FROM "muted_members" WHERE "user_id" = $2
       AND "chat_id" NOT IN (SELECT "chat_id" FROM "private_rooms" WHERE "account" = $1)"#,
    vec![account.into(), sender.into()],
  )
  .await?;
  let pictures = counted(
    db,
    r#"SELECT (SELECT count(*) FROM "avatar_sets" WHERE "kind" = 'person' AND "subject_id" = $1)
            + (SELECT count(*) FROM "avatars" WHERE "kind" = 'person' AND "subject_id" = $1) AS "n""#,
    vec![sender.into()],
  )
  .await?;

  Ok(AccountRows {
    memberships,
    grants,
    identities: 1,
    names,
    mutes,
    pictures,
  })
}

/// The account's rows beside its private rooms taken in one write: its memberships, and its record identity with
/// its name, its mutes and the pictures set on it, its number kept so it is never handed out again. Answers what was
/// taken and the paths of the pictures' files, which the caller takes down once the write stands.
pub async fn take_account_rows(
  db: &DatabaseConnection,
  account: i64,
) -> Result<(AccountRows, Vec<String>), Fault> {
  let written = db.begin().await.map_err(Fault::from)?;
  let mut taken = AccountRows {
    memberships: wrote(
      run(&written, r#"DELETE FROM "room_accounts" WHERE "account" = $1"#, vec![account.into()]).await?,
    ),
    grants: wrote(
      run(&written, r#"DELETE FROM "room_grants" WHERE "account" = $1"#, vec![account.into()]).await?,
    ),
    ..AccountRows::default()
  };
  let mut files = vec![];

  if let Some(sender) = identity_of(&written, account).await? {
    taken.names = wrote(
      run(&written, r#"DELETE FROM "people_names" WHERE "sender_id" = $1"#, vec![sender.into()]).await?,
    );
    taken.mutes = wrote(
      run(&written, r#"DELETE FROM "muted_members" WHERE "user_id" = $1"#, vec![sender.into()]).await?,
    );

    for sql in [
      r#"DELETE FROM "avatar_sets" WHERE "kind" = 'person' AND "subject_id" = $1 RETURNING "path""#,
      r#"DELETE FROM "avatars" WHERE "kind" = 'person' AND "subject_id" = $1 RETURNING "path""#,
    ] {
      let gone = one(&written, sql, vec![sender.into()]).await?;

      if let Some(row) = gone {
        taken.pictures += 1;
        files.extend(row.try_get::<Option<String>>("", "path")?);
      }
    }

    keep_sender_mark(&written, sender).await?;
    taken.identities = wrote(
      run(
        &written,
        r#"DELETE FROM "provider_users" WHERE "provider" = $1 AND "user_id" = $2"#,
        vec![Road::Record.key().into(), identity_key(account).into()],
      )
      .await?,
    );
  }

  written.commit().await.map_err(Fault::from)?;

  Ok((taken, files))
}

// A count of rows written, as the answer numbers it.
fn wrote(rows: u64) -> i64 {
  i64::try_from(rows).unwrap_or(i64::MAX)
}

/// The room a lane's round answers where nothing names one: the lane's one room, else the private room of the person its
/// agent concerns, none where that person has none.
pub async fn home_of(receiver: &Receiver, lane: &crate::chat::lane::Lane) -> Option<i64> {
  if let Some(room) = lane.room() {
    return Some(room);
  }

  let concerned = concerned_with(receiver, lane.agent()).await;

  concerned_room(receiver, concerned, "a session's room").await
}
