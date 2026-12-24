//! Where the working session stands, told to the talk session beside it from what the receiver already holds, so
//! the working session is asked nothing (docs/messages.md, 「The live talk」).

use std::time::Duration;

use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;

use super::lane::Lane;
use super::loops::Seen;
use crate::receiver::Receiver;
use crate::{Fault, all};

/// The `[work]` lines of `agent`'s working session as they stand, for the talk in `room`.
pub async fn lines(receiver: &Receiver, room: i64, agent: &str) -> Result<String, Fault> {
  let said = &CHAT_ROUND.live_lane;
  let working = Lane::of_room(receiver.db(), agent, room).await?;
  // What a lane does is told a room by the loop's own rule, so a room it may not see is told only that it is busy.
  let now = match receiver.loops().doing_of(&working.key(), room) {
    Some(Seen::Open(chat, doing)) => {
      let tools: Vec<&str> = doing.tools.iter().map(|tool| tool.text.as_str()).collect();
      let marks = [("state", doing.state), ("room", &chat.to_string()), ("tools", &tools.join("; "))];

      fill_marks(&said.work_now, &marks)
    }
    Some(Seen::Elsewhere) => said.work_elsewhere.clone(),
    None => said.work_idle.clone(),
  };
  let mut lines = vec![now];

  // Only a talk's first send waits on the list, bounded; a later one tells what was last read and reads behind it.
  match receiver.talk_lanes().jobs(room) {
    Some(kept) => {
      lines.extend(kept);

      let receiver = receiver.clone();
      let agent = agent.to_owned();

      tokio::spawn(async move { read_jobs(&receiver, room, &agent, receiver.answer_within()).await });
    }
    None => {
      let bound = Duration::from_millis(said.work_jobs_wait_ms);

      match read_jobs(receiver, room, agent, bound).await {
        Some(jobs) => lines.extend(jobs),
        None => lines.push(said.work_jobs_unread.clone()),
      }
    }
  }

  let rows = all(
    receiver.db(),
    r#"SELECT "summary" FROM "instructions"
       WHERE "agent" = $1 AND "chat_id" = $2 AND "publisher" = $3 AND "lane" IS NULL AND "summary" IS NOT NULL
         AND "delivered_at" IS NULL ORDER BY "id""#,
    vec![agent.into(), room.into(), said.tag.as_str().into()],
  )
  .await?;
  let asked = rows
    .iter()
    .map(|row| row.try_get::<String>("", "summary"))
    .collect::<Result<Vec<_>, _>>()?;

  if !asked.is_empty() {
    lines.push(fill_marks(&said.work_handed, &[("asked", &asked.join("; "))]));
  }

  Ok(lines.join("\n"))
}

// The line of `agent`'s running jobs, kept for the room's talk; none where the list did not answer within `bound`.
async fn read_jobs(receiver: &Receiver, room: i64, agent: &str, bound: Duration) -> Option<Option<String>> {
  let said = &CHAT_ROUND.live_lane;
  let jobs = match tokio::time::timeout(bound, receiver.units().agency.running_jobs()).await {
    Ok(Ok(jobs)) => jobs,
    Ok(Err(why)) => {
      eprintln!("chat {room}: the running jobs were not read: {why}");
      return None;
    }
    Err(_) => {
      eprintln!("chat {room}: the running jobs were not answered in {bound:?}");
      return None;
    }
  };
  // The list is the deployment's: a job another agent holds, or none can be read for, is not this talk's to hear.
  let named: Vec<String> = jobs
    .iter()
    .filter(|job| job.holder_name.as_deref() == Some(agent))
    .map(|job| {
      let role = job.role_name.as_deref().unwrap_or("a role");
      let item = job.item_id.map_or_else(|| "none".to_owned(), |item| item.to_string());

      format!("job {} as {role} on item {item}", job.id)
    })
    .collect();
  let line = (!named.is_empty()).then(|| fill_marks(&said.work_jobs, &[("jobs", &named.join("; "))]));

  receiver.talk_lanes().keep_jobs(room, &line);

  Some(line)
}
