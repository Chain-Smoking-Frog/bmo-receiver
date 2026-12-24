//! What happened told to the brain (docs/receiver.md, 「What the brain is told happened」): a signal is written with
//! the message, the instruction or the deployment record it comes from, waits in `brain_signals`, and is let go once
//! the brain has taken it. A message's own is written by `rows::save_message`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use receiver_policy::brain_signals::BRAIN_SIGNALS;
use receiver_ports::brain::{BrainUnit, Signal, SignalSubject};
use sea_orm::{ConnectionTrait, QueryResult, TransactionTrait};

use crate::chat::relaunch;
use crate::receiver::Receiver;
use crate::store::settings;
use crate::{Fault, all, now_ms, run};

/// The event of a job's end, on the instruction that tells it and as the brain hears it.
const JOB_ENDED: &str = "job-ended";

/// The sort of the instruction a finished background call queues, and the event the brain hears it as.
const USE_ENDED: &str = "use-ended";

const DEPLOYED: &str = "deployed";

/// The setting keeping the moment of the latest deployment told.
const DEPLOYED_THROUGH: &str = "brain_signals_deployed_at";

/// The signals an instruction written for `agent` under `row` tells, written beside it: the end of each job it
/// names, once for each run, and the end of a background call.
pub async fn of_instruction<C: ConnectionTrait>(
  db: &C,
  row: i64,
  agent: &str,
  sort: Option<&str>,
  ended_items: &[i64],
  run_id: Option<i64>,
) -> Result<(), Fault> {
  for item in ended_items {
    let id = match run_id {
      Some(job) => format!("{JOB_ENDED}:{item}:{job}"),
      None => format!("{JOB_ENDED}:{item}:row:{row}"),
    };

    run(
      db,
      r#"INSERT INTO "brain_signals" ("id", "event", "item", "at") VALUES ($1, $2, $3, $4)
         ON CONFLICT ("id") DO NOTHING"#,
      vec![id.into(), JOB_ENDED.into(), (*item).into(), now_ms().into()],
    )
    .await?;
  }

  if sort == Some(USE_ENDED) {
    run(
      db,
      r#"INSERT INTO "brain_signals" ("id", "event", "agent", "at") VALUES ($1, $2, $3, $4)
         ON CONFLICT ("id") DO NOTHING"#,
      vec![format!("{USE_ENDED}:{row}").into(), USE_ENDED.into(), agent.into(), now_ms().into()],
    )
    .await?;
  }

  Ok(())
}

/// The item whose job's end an instruction's event names, as the column keeps one (`job-ended:#12`).
pub fn ended_item(kind: &str, item: Option<i64>) -> Option<i64> {
  item.filter(|_| kind == JOB_ENDED)
}

// Every deployment that went live since the last one told, the first pass telling none from before it.
async fn deployments(receiver: &Receiver, roots: &Path) -> Result<(), Fault> {
  let db = receiver.db();
  let now = now_ms();
  let held = settings::held_or_set(db, DEPLOYED_THROUGH, &now.to_string()).await?;
  let since: i64 = held.parse().unwrap_or(now);
  let new: Vec<_> = relaunch::deployments(roots, None).into_iter().filter(|one| one.at > since).collect();
  let Some(latest) = new.last().map(|one| one.at) else {
    return Ok(());
  };
  let transaction = db.begin().await.map_err(Fault::from)?;

  for one in new {
    let repository = relaunch::repository_of(&one.unit);

    run(
      &transaction,
      r#"INSERT INTO "brain_signals" ("id", "event", "repository", "at") VALUES ($1, $2, $3, $4)
         ON CONFLICT ("id") DO NOTHING"#,
      vec![
        format!("{DEPLOYED}:{repository}:{}", one.at).into(),
        DEPLOYED.into(),
        repository.into(),
        one.at.into(),
      ],
    )
    .await?;
  }

  settings::set(&transaction, DEPLOYED_THROUGH, &latest.to_string()).await?;
  transaction.commit().await.map_err(Fault::from)
}

fn signal_of(row: &QueryResult) -> Result<(i64, Signal), Fault> {
  let subject = |kind, key: String| SignalSubject { kind, key };
  let subjects = [
    row.try_get::<Option<i64>>("", "chat_id")?.map(|room| subject("room", room.to_string())),
    row
      .try_get::<Option<i64>>("", "sender_id")?
      .map(|sender| subject(receiver_ports::brain::PERSON, sender.to_string())),
    row.try_get::<Option<i64>>("", "item")?.map(|item| subject("item", item.to_string())),
    row.try_get::<Option<String>>("", "repository")?.map(|name| subject("repository", name)),
  ];
  let signal = Signal {
    id: row.try_get("", "id")?,
    event: row.try_get("", "event")?,
    subjects: subjects.into_iter().flatten().collect(),
    at: row.try_get("", "at")?,
    agent: row.try_get("", "agent")?,
  };

  Ok((row.try_get("", "rowid")?, signal))
}

// The queue told oldest first until it is empty; the first one the brain does not take ends the pass, it and every
// later one kept.
async fn tell(receiver: &Receiver, brain: &dyn BrainUnit) -> Result<(), String> {
  let said = |fault: Fault| fault.detail;

  loop {
    let rows = all(
      receiver.db(),
      r#"SELECT * FROM "brain_signals" ORDER BY "rowid" LIMIT $1"#,
      vec![BRAIN_SIGNALS.batch.into()],
    )
    .await
    .map_err(said)?;

    if rows.is_empty() {
      return Ok(());
    }

    for row in &rows {
      let (kept, signal) = signal_of(row).map_err(said)?;

      brain.signal(&signal).await.map_err(|why| why.to_string())?;
      run(receiver.db(), r#"DELETE FROM "brain_signals" WHERE "rowid" = $1"#, vec![kept.into()])
        .await
        .map_err(said)?;
    }
  }
}

/// One pass: the deployments since the last written, then the queue told. A receiver with no brain keeps nothing,
/// there being nobody to tell.
pub async fn pass(receiver: &Receiver, deploy_roots: Option<&Path>) -> Result<(), String> {
  let Some(brain) = receiver.units().brain.clone() else {
    return run(receiver.db(), r#"DELETE FROM "brain_signals""#, vec![])
      .await
      .map(drop)
      .map_err(|fault| fault.detail);
  };

  if let Some(roots) = deploy_roots {
    deployments(receiver, roots).await.map_err(|fault| fault.detail)?;
  }

  tell(receiver, brain.as_ref()).await
}

/// The clock the queue is told by. A failure that goes on is said once, not at every pass.
pub fn keep(receiver: Receiver, deploy_roots: Option<PathBuf>) {
  tokio::spawn(async move {
    let mut failing = false;

    loop {
      let told = pass(&receiver, deploy_roots.as_deref()).await;

      if let Err(why) = &told
        && !failing
      {
        eprintln!("bmo-receiver: the brain was not told what happened, which waits for it: {why}");
      }

      failing = told.is_err();
      tokio::time::sleep(Duration::from_secs(BRAIN_SIGNALS.every_seconds.max(1))).await;
    }
  });
}
