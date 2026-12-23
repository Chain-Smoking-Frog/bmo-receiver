//! The rooms' situation notes written by the agent's session (docs/instruction.md, 「The situation note」): the ones it
//! owes, ahead of a handoff and on a keepalive touch, and the ones a live talk is told, renewed behind a working
//! round that changed something.

use std::collections::BTreeSet;
use std::sync::{MutexGuard, PoisonError};

use super::*;
use crate::chat::{situation, talk_handdown, talk_lane};

impl Conversations {
  /// The situation notes the agent owes written, each by one round of its one session in the room the note
  /// is of: every room it answered in since that room's note was last updated. A round whose run failed leaves its
  /// room owed and the rest go on; a stop ends them. How many rounds went in.
  pub async fn owed_notes(&self, session: Option<&str>) -> Result<usize, Failure> {
    let receiver = self.receiver();
    let agent = self.lane();
    let left: Vec<i64> = situation::owed(receiver.db(), agent).await;

    if left.is_empty() || !receiver.situation_updates() || !unified_session(&receiver, agent).await {
      return Ok(0);
    }

    let mut written = 0;

    for room in left {
      let held = Held {
        lane: agent.to_owned(),
        chat_id: room,
        session: session.map(str::to_owned),
        account: None,
        context_tokens: None,
        replaced: vec![],
        last_consumed_id: None,
      };

      // A session is named for the notes written ahead of its handover alone.
      match self.update_note(held, session.is_some(), false).await {
        Err(Failure::Stopped) => return Err(Failure::Stopped),
        Err(why) => eprintln!("chat {room}: the situation note was not updated: {why:?}"),
        Ok(went) => written += usize::from(went),
      }
    }

    Ok(written)
  }

  /// A working round of the room ended: where it said a line or took rows, or a talk of the agent's stands, the
  /// room's note is renewed after the receiver's wait, off the round's own path.
  pub(super) fn renew_notes(&self, chat_id: i64, took_rows: bool) {
    let receiver = self.receiver();
    let said = self.state().active.get(&chat_id).is_some_and(|conv| conv.said);
    let talked = !receiver.talk_lanes().rooms_of(self.agent()).is_empty();

    if !receiver.situation_updates() || !(said || took_rows || talked) {
      return;
    }

    let idle = {
      let mut due = self.renewals();
      let idle = due.is_empty();

      due.insert(chat_id);
      idle
    };

    // A renewal already due takes this room with it.
    if idle {
      let this = self.clone();

      tokio::spawn(async move { this.write_renewals().await });
    }
  }

  fn renewals(&self) -> MutexGuard<'_, BTreeSet<i64>> {
    self.0.renewals.lock().unwrap_or_else(PoisonError::into_inner)
  }

  async fn write_renewals(&self) {
    let receiver = self.receiver();

    tokio::time::sleep(receiver.note_wait()).await;

    let told = talk_lane::told_of_work(&receiver, self.agent()).await;
    let _lock = self.0.round.take("a talk's situation note").await;
    let mut rooms = std::mem::take(&mut *self.renewals());

    if !told {
      return;
    }

    // The one session knows of a talk's room whichever room it worked in.
    if self.0.lane.own_room().is_none() && unified_session(&receiver, self.agent()).await {
      rooms.extend(receiver.talk_lanes().rooms_of(self.agent()));
    }

    for room in rooms {
      let held = self.held_session(room).await;

      match self.update_note(held, false, true).await {
        Err(Failure::Stopped) => return,
        Err(why) => eprintln!("chat {room}: the situation note was not renewed: {why:?}"),
        Ok(_) => {}
      }
    }
  }

  // One room's note updated by one round of the session `held` names, in that room: the note as it stands and what
  // the room's record holds past it go in, the answer is the note, and the room is owed none from then on. A room
  // whose record holds nothing the note has not read is settled with no round, unless it is asked `anyway` as the
  // work may have moved. A round whose run failed leaves the room owed. The round goes on the session as it stands:
  // the session that answered in the room writes its note, whatever is about to become of it. A talk standing in the
  // room is told a note that changed. Whether a round went in.
  async fn update_note(&self, held: Held, handoff: bool, anyway: bool) -> Result<bool, Failure> {
    let receiver = self.receiver();
    let db = receiver.db();
    let chat_id = held.chat_id;
    let update = match anyway {
      true => situation::renewal_of(&receiver, chat_id).await.map(Some),
      false => situation::update_of(&receiver, chat_id).await,
    }
    .map_err(|why| Failure::Failed(why.detail))?;
    let Some(update) = update else {
      situation::settle(db, self.lane(), chat_id).await;

      return Ok(false);
    };

    let asking = Asking {
      chat_id,
      session: held.session.clone().unwrap_or_default(),
      prompt: update.prompt.clone(),
      via: None,
      answers: vec![],
      began: now_ms(),
      context: vec![],
      standing: true,
      once: false,
      handoff,
    };
    let reply = self.carry_quietly(&asking, &held).await?;

    match situation::written(db, &update, &reply.text).await {
      Ok(Some(note)) => {
        let beside = receiver.talk_lanes().beside(chat_id, self.agent());

        if beside.is_some_and(|setup| setup.exchange)
          && let Err(why) = talk_handdown::renewed(&receiver, chat_id, self.agent(), &note).await
        {
          eprintln!("chat {chat_id}: the talk was not told the renewed note: {}", why.detail);
        }
      }
      Ok(None) => {}
      Err(why) => eprintln!("chat {chat_id}: the situation note was not kept: {}", why.detail),
    }

    situation::settle(db, self.lane(), chat_id).await;

    Ok(true)
  }
}
