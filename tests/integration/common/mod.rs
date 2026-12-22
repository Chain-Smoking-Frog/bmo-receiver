//! What the receiver's integration tests stand on: a test run alone in a process of its own, a receiver database
//! of the test's own, a copy of the one this test binary migrated with the store's own migrator, and stand-ins for the units a receiver reaches.

pub mod alone;
pub mod federation;
pub mod helpers;
pub mod queue;
pub mod scratch;
pub mod served_agency;
pub mod session;
pub mod units;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, Value};

/// A room kept private to an account as a registration keeps it: the record's row, and the owner tuples the receiver
/// writes for the room into the relation store.
pub async fn kept_private_to(receiver: &bmo_receiver::receiver::Receiver, room: i64, account: i64) {
  bmo_receiver::accounts::keep_private(receiver.db(), room, Some(account)).await.unwrap();
  bmo_receiver::relations::room_synced(receiver, room).await.unwrap();
}

/// A receiver database, dropped when the guard goes.
pub struct Scratch {
  db: DatabaseConnection,
  // The database it stands in.
  copy: String,
}

impl Scratch {
  /// A migrated receiver database of the test's own, a copy of the one this binary migrated, holding what a
  /// deployment holds of its administrator: his account's private room, the owner's one-to-one, kept as that
  /// account's and on the listen list, as the start's carry-over leaves it, so what concerns the administrator
  /// reaches a room as it does in a deployment, where nothing marks that room his.
  pub async fn new() -> Scratch {
    let scratch = Self::unseeded().await;

    bmo_receiver::accounts::keep_private(scratch.db(), units::OWNER, Some(units::OWNERS_ACCOUNT))
      .await
      .unwrap();
    bmo_receiver::receiver::rows::allow_chat(scratch.db(), units::OWNER).await.unwrap();
    scratch
  }

  /// A migrated, empty receiver database of the test's own, holding no private room and no listened room.
  pub async fn unseeded() -> Scratch {
    Self::copied(scratch::copy().await).await
  }

  /// A database of the test's own with nothing in it, not even the migrator's record, for a test that runs the
  /// migrations itself.
  pub async fn blank() -> Scratch {
    Self::copied(scratch::blank().await).await
  }

  async fn copied(copy: String) -> Scratch {
    Scratch {
      db: scratch::connect(&copy).await,
      copy,
    }
  }

  /// The database's address, as a reader handed one opens it.
  pub fn address(&self) -> String {
    scratch::address_of(&self.copy)
  }

  /// A name no other database of the run carries.
  pub fn name(&self) -> &str {
    &self.copy
  }

  pub fn db(&self) -> &DatabaseConnection {
    &self.db
  }

  /// A statement run as written.
  pub async fn run(&self, sql: &str, values: Vec<Value>) {
    self
      .db()
      .execute(Statement::from_sql_and_values(DbBackend::Postgres, sql, values))
      .await
      .unwrap();
  }

  /// A message standing in a room, sent by a sender.
  pub async fn message(&self, room: i64, message: i64, sender: i64) {
    self
      .run(
        r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text")
           VALUES ($1, $2, $3, 'someone', 1000, 'words')"#,
        vec![room.into(), message.into(), sender.into()],
      )
      .await;
  }

  /// A count a statement answers.
  pub async fn count(&self, sql: &str, values: Vec<Value>) -> i64 {
    let row = self
      .db()
      .query_one(Statement::from_sql_and_values(DbBackend::Postgres, sql, values))
      .await
      .unwrap()
      .unwrap();

    row.try_get_by_index::<i64>(0).unwrap()
  }

  /// The texts a statement answers in its first column, in its order.
  pub async fn texts(&self, sql: &str) -> Vec<String> {
    self
      .db()
      .query_all(Statement::from_string(DbBackend::Postgres, sql))
      .await
      .unwrap()
      .iter()
      .map(|row| row.try_get_by_index::<String>(0).unwrap())
      .collect()
  }
}

impl Drop for Scratch {
  fn drop(&mut self) {
    if let Err(error) = scratch::drop_copy(self.copy.clone())
      && !std::thread::panicking()
    {
      panic!("the test's database is dropped: {error}");
    }
  }
}
