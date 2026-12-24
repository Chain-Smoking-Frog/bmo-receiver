//! The settings rows: one row a key, its value text (`docs/store.md`, 「The settings」). Each key is named by
//! the code that writes it; this module supplies only the reading and writing.

use sea_orm::ConnectionTrait;

use super::pool::{Fault, all, one, run};

/// The value a key holds, or none where no row holds it.
pub async fn get(db: &impl ConnectionTrait, key: &str) -> Result<Option<String>, Fault> {
  let row = one(db, r#"SELECT "value" FROM "settings" WHERE "key" = $1"#, vec![key.into()]).await?;

  Ok(row.map(|row| row.try_get::<String>("", "value")).transpose()?)
}

/// The key set to the value, whatever it held before.
pub async fn set(db: &impl ConnectionTrait, key: &str, value: &str) -> Result<(), Fault> {
  run(
    db,
    r#"INSERT INTO "settings" ("key", "value") VALUES ($1, $2)
       ON CONFLICT ("key") DO UPDATE SET "value" = excluded."value""#,
    vec![key.into(), value.into()],
  )
  .await?;

  Ok(())
}

/// The value the key holds, the given one written first where no row holds it, in one statement.
pub async fn held_or_set(db: &impl ConnectionTrait, key: &str, value: &str) -> Result<String, Fault> {
  let row = one(
    db,
    r#"INSERT INTO "settings" ("key", "value") VALUES ($1, $2)
       ON CONFLICT ("key") DO UPDATE SET "value" = "settings"."value" RETURNING "value""#,
    vec![key.into(), value.into()],
  )
  .await?;
  let row = row.ok_or_else(|| Fault::new("the setting was not read"))?;

  Ok(row.try_get("", "value")?)
}

/// The key set to the value where it still holds the one given, so one written since it was read stays; whether it
/// was set.
pub async fn set_as(db: &impl ConnectionTrait, key: &str, held: &str, value: &str) -> Result<bool, Fault> {
  let set = run(
    db,
    r#"UPDATE "settings" SET "value" = $3 WHERE "key" = $1 AND "value" = $2"#,
    vec![key.into(), held.into(), value.into()],
  )
  .await?;

  Ok(set > 0)
}

/// The key's row gone, where there was one.
pub async fn forget(db: &impl ConnectionTrait, key: &str) -> Result<(), Fault> {
  run(db, r#"DELETE FROM "settings" WHERE "key" = $1"#, vec![key.into()]).await?;

  Ok(())
}

/// The key's row gone where it still holds the value given, so one written since it was read stays.
pub async fn forget_as(db: &impl ConnectionTrait, key: &str, value: &str) -> Result<(), Fault> {
  run(
    db,
    r#"DELETE FROM "settings" WHERE "key" = $1 AND "value" = $2"#,
    vec![key.into(), value.into()],
  )
  .await?;

  Ok(())
}

/// The value a key held, taken so nothing reads it twice; none where no row held it.
pub async fn take(db: &impl ConnectionTrait, key: &str) -> Result<Option<String>, Fault> {
  let row =
    one(db, r#"DELETE FROM "settings" WHERE "key" = $1 RETURNING "value""#, vec![key.into()]).await?;

  Ok(row.map(|row| row.try_get::<String>("", "value")).transpose()?)
}

/// Every key carrying a prefix, each with its value and with what follows the prefix: the members a family of
/// keys is kept for, named by what they carry beside the prefix.
pub async fn named(db: &impl ConnectionTrait, prefix: &str) -> Result<Vec<(String, String)>, Fault> {
  let rows = all(
    db,
    r#"SELECT "key", "value" FROM "settings" WHERE "key" LIKE $1 ESCAPE '\'"#,
    vec![format!("{}%", prefix.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")).into()],
  )
  .await?;
  let mut held: Vec<(String, String)> = vec![];

  for row in rows {
    let key: String = row.try_get("", "key")?;
    let value: String = row.try_get("", "value")?;
    let named = key.strip_prefix(prefix).unwrap_or_default().to_owned();

    held.push((named, value));
  }

  held.sort_unstable();

  Ok(held)
}
