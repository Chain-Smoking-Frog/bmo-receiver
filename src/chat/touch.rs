//! The cache warmer's touch of a quiet room's session (docs/bmo-window.md, 「The touch」; docs/boundary-api.md,
//! 「The cache warmer」): the touch is a round of the room the default answerer's session last stood
//! in, handed the keepalive prompt; it goes in only where nothing else of the conversation stands, and the answer
//! to the warmer's ping names which of the four it was — warmed, busy, skipped with a code, or failed with a
//! reason.

use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};

use receiver_codes::SkipReason;
use receiver_policy::keepalive::KEEPALIVE;
use receiver_policy::providers::PROVIDERS;

use super::ask::Carry;
use super::cache::active_route;
use super::conversation::{Asking, BoxFuture, Carrying, Conversations, Follower, Held, unified_session};
use super::turnover::last_launch_key;
use crate::now_ms;
use crate::receiver::Receiver;
use crate::receiver::wake::rest;
use crate::store::{Fault, settings};

/// What the warmer's ping names the touch of: the consumer, the target, its subject and its kind, when it fell
/// due and the stretch it is bound to, in the camelCase the warmer's own document gives them (the cache warmer's
/// `docs/api.md`, 「The target-ping hook」).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ping {
  pub consumer_name: String,
  pub target_name: String,
  pub subject_name: String,
  #[serde(default)]
  pub kind: Option<String>,
  pub due_at: i64,
  pub bound_ms: i64,
}

impl Ping {
  /// Whether the ping is of the chat touch the receiver registered: its target, and its kind where the warmer
  /// hands the registered kind back.
  pub fn is_chat_touch(&self) -> bool {
    self.target_name == "chat-touch" && self.kind.as_deref().is_none_or(|kind| kind == "chat-touch")
  }
}

/// Which of the four a touch was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TouchOutcome {
  Warmed,
  Busy,
  Skipped,
  Failed,
}

/// The answer the warmer reads: the outcome, the code where a road was passed over, and an English reason where
/// one is worth saying.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchAnswer {
  pub outcome: TouchOutcome,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub code: Option<SkipReason>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reason: Option<String>,
}

/// The launch the agent's one session last stood on: the room it stood in, whether the room's tools were on, and
/// when it went out, in epoch milliseconds.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastLaunch {
  pub chat_id: i64,
  #[serde(default)]
  pub tools_allowed: bool,
  #[serde(default)]
  pub at: i64,
}

pub async fn last_launch(db: &DatabaseConnection, agent: &str) -> Option<LastLaunch> {
  settings::get(db, &last_launch_key(agent))
    .await
    .ok()
    .flatten()
    .and_then(|held| serde_json::from_str::<LastLaunch>(held.as_str()).ok())
}

/// Whether any room is in a conversation or a compaction: the touch goes in only with the agent's quiet.
pub fn busy(conversations: &Conversations) -> bool {
  !conversations.idle()
}

/// How long a session may go untouched before its cached prefix cools, as the provider of the road it stands on
/// declares it.
pub async fn keepalive_idle_ms(receiver: &Receiver, agent: &str) -> i64 {
  let provider = active_route(receiver.db(), agent)
    .await
    .ok()
    .flatten()
    .map(|route| route.provider)
    .unwrap_or_default();
  let minutes = PROVIDERS
    .provider(&provider)
    .and_then(|found| found.keepalive_idle_minutes)
    .unwrap_or(0);

  minutes as i64 * 60_000
}

/// Why the touch is passed over, with the code the warmer reads it under: the agent keeping a session in each room
/// has no one session to keep warm, and a rest means the road would not answer.
pub async fn skipped(receiver: &Receiver, agent: &str) -> Option<TouchAnswer> {
  if !unified_session(receiver, agent).await {
    return Some(TouchAnswer {
      outcome: TouchOutcome::Skipped,
      code: Some(SkipReason::PerRoom),
      reason: Some("the agent keeps a session in each room".to_owned()),
    });
  }

  let resting = rest::rest(receiver).await.ok().is_some_and(|resting| resting.resting);

  if resting {
    return Some(TouchAnswer {
      outcome: TouchOutcome::Skipped,
      code: Some(SkipReason::ProviderOff),
      reason: None,
    });
  }

  let provider = active_route(receiver.db(), agent)
    .await
    .ok()
    .flatten()
    .map(|route| route.provider)
    .unwrap_or_default();

  if PROVIDERS.provider(&provider).is_none() {
    return Some(TouchAnswer {
      outcome: TouchOutcome::Skipped,
      code: Some(SkipReason::ProviderOff),
      reason: None,
    });
  }

  None
}

/// The touch of the agent's one session, in the room it last stood in, on the idle stretch the warmer names where
/// it shortens it; what the touch was.
pub async fn touch(
  receiver: &Receiver,
  conversations: &Conversations,
  agent: &str,
  idle_override_ms: Option<i64>,
) -> TouchAnswer {
  let db = receiver.db();

  if busy(conversations) {
    return TouchAnswer {
      outcome: TouchOutcome::Busy,
      code: None,
      reason: None,
    };
  }

  if let Some(skipped) = skipped(receiver, agent).await {
    return skipped;
  }

  // A session past its cache lifetime stays as it stands: waking it pays its whole prefix again for nothing.
  match super::cache::expired(db, agent).await {
    Ok(false) => {}
    Ok(true) => {
      return TouchAnswer {
        outcome: TouchOutcome::Skipped,
        code: Some(SkipReason::Expired),
        reason: Some("the session's cache lifetime passed".to_owned()),
      };
    }
    Err(why) => {
      return TouchAnswer {
        outcome: TouchOutcome::Failed,
        code: None,
        reason: Some(format!("the session's cache lifetime could not be read: {}", why.detail)),
      };
    }
  }

  let Some(last) = last_launch(db, agent).await else {
    return TouchAnswer {
      outcome: TouchOutcome::Skipped,
      code: Some(SkipReason::NoSession),
      reason: Some("the session never stood in a room".to_owned()),
    };
  };

  let chat_id = last.chat_id;
  let now = now_ms();
  let idle_ms = match idle_override_ms {
    Some(over) => over,
    None => keepalive_idle_ms(receiver, agent).await,
  };

  if now - last.at < idle_ms {
    return TouchAnswer {
      outcome: TouchOutcome::Skipped,
      code: Some(SkipReason::UsedRecently),
      reason: Some("the session answered not long enough ago".to_owned()),
    };
  }

  // A touch writes the situation notes the session owes, and those rounds are what keeps the prefix warm
  // (docs/instruction.md, 「The situation note」): the keepalive prompt goes in only where no note's round did.
  match conversations.owed_notes(None).await {
    Ok(0) => {}
    Ok(_) => {
      return TouchAnswer {
        outcome: TouchOutcome::Warmed,
        code: None,
        reason: None,
      };
    }
    Err(why) => {
      return TouchAnswer {
        outcome: TouchOutcome::Failed,
        code: None,
        reason: Some(format!("{why:?}")),
      };
    }
  }

  let line = super::instructions::plain(&KEEPALIVE.tag, true, &KEEPALIVE.prompt, now);
  let asking = Asking {
    chat_id,
    session: String::new(),
    prompt: line,
    via: None,
    answers: vec![],
    began: now,
    context: vec![],
    standing: false,
  };
  let held = Held {
    lane: agent.to_owned(),
    chat_id,
    session: None,
    account: None,
    context_tokens: None,
    replaced: vec![],
    last_consumed_id: None,
  };
  let follower = Follower::new(conversations, chat_id);
  let carrying = Carry::new(receiver.clone());

  match carrying.carry(&asking, &held, &follower).await {
    Ok(_) => TouchAnswer {
      outcome: TouchOutcome::Warmed,
      code: None,
      reason: None,
    },
    Err(why) => TouchAnswer {
      outcome: TouchOutcome::Failed,
      code: None,
      reason: Some(format!("{why:?}")),
    },
  }
}

/// The warmer's ping answered: the touch of the default answerer's one session, where the ping is of that target.
pub async fn ping(conversations: &Conversations, ping: &Ping) -> TouchAnswer {
  if !ping.is_chat_touch() {
    return TouchAnswer {
      outcome: TouchOutcome::Skipped,
      code: Some(SkipReason::NotChatTouch),
      reason: Some("the ping is not of the chat touch".to_owned()),
    };
  }

  conversations.touch(Some(ping.bound_ms)).await
}

// The default answerer's conversations take the warmer's touch, behind whatever round is running.
impl crate::chat::conversation::Touching for Conversations {
  fn touch<'a>(
    &'a self,
    _receiver: &'a Receiver,
    _agent: &'a str,
    idle_override_ms: Option<i64>,
  ) -> BoxFuture<'a, Result<TouchAnswer, Fault>> {
    Box::pin(async move { Ok(Conversations::touch(self, idle_override_ms).await) })
  }

  fn settle_owed<'a>(&'a self, _receiver: &'a Receiver, _agent: &'a str) -> BoxFuture<'a, bool> {
    Box::pin(async move { Conversations::settle_owed(self).await })
  }

  fn hand_off<'a>(
    &'a self,
    _receiver: &'a Receiver,
    _agent: &'a str,
    asked: super::handoff::Request,
  ) -> BoxFuture<'a, Result<Option<super::handoff::Handoff>, super::conversation::Failure>> {
    Box::pin(async move { Conversations::hand_off(self, asked).await })
  }
}
