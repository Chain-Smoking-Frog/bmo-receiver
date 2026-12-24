//! The delegation chain's word on the chat services a supervisor's account may use (docs/wake.md, 「Who reaches the
//! session」): one judgement, asked afresh each time, for every way a supervisor reaches a chat service through the
//! receiver: the words that would wake it, the answer its round writes and the sends its tools make. And the
//! messenger account a person set on a chat service (docs/receiver.md, 「A person's messenger account」), read
//! afresh for each call that acts in their own account.

use std::sync::Arc;

use bmo_chat_client::ChatMessengerAccount;
use futures_util::future::BoxFuture;
use receiver_ports::web::Web;

use super::Receiver;
use super::wake::agents::registered;
use crate::roads::{MessengerAccounts, Road};

/// A person's messenger accounts as the web unit's chain keeps them, everyone's alike, and the people who could set
/// one, read under the receiver's own service credential.
pub struct Messengers {
  web: Arc<dyn Web>,
}

impl Messengers {
  pub fn new(web: Arc<dyn Web>) -> Self {
    Self { web }
  }
}

impl MessengerAccounts for Messengers {
  fn of<'a>(
    &'a self,
    account: i64,
    road: &'a str,
  ) -> BoxFuture<'a, Result<Option<ChatMessengerAccount>, String>> {
    Box::pin(async move {
      let failed = |why: String| {
        format!("the messenger account of account {account} on {road} could not be read: {why}")
      };

      self
        .web
        .messenger_account_of(account, road)
        .await
        .map_err(|why| failed(why.to_string()))
    })
  }

  // The machine the web unit holds the account bound to, its own PC's node.
  fn own_machine(&self, account: i64) -> BoxFuture<'_, Result<Option<String>, String>> {
    Box::pin(async move {
      let node = self
        .web
        .node_of(&account.to_string())
        .await
        .map_err(|why| format!("the machine of account {account} could not be read: {why}"))?;

      Ok(node.agent.filter(|agent| !agent.is_empty() && !node.left))
    })
  }

  // A user the web unit keys by no number is no account.
  fn people(&self) -> BoxFuture<'_, Result<Vec<i64>, String>> {
    Box::pin(async move {
      let users = self.web.users().await.map_err(|why| format!("the people could not be read: {why}"))?;
      let mut people: Vec<i64> = users.iter().filter_map(|user| user.parse().ok()).collect();

      people.sort_unstable();
      people.dedup();
      Ok(people)
    })
  }

  // Linked as the person whose own sender it is, never as anyone else.
  fn link(&self, account: i64, sender: i64) -> BoxFuture<'_, Result<(), String>> {
    Box::pin(async move {
      self.web.link_sender(&account.to_string(), sender).await.map_err(|why| why.to_string())
    })
  }
}

/// Why the chain keeps an agent from a chat service, in a sentence.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Barred {
  /// Its account may not use the service.
  #[error("{0}")]
  Narrowed(String),
  /// Whether it may could not be read, which a later asking may.
  #[error("{0}")]
  Unread(String),
}

/// Why the chain keeps the account a supervisor's registration names from the chat service a road carries. None for no account, for the record's own road, and
/// where the chain lets the account use the service.
pub async fn bars(receiver: &Receiver, account: Option<i64>, road: &Road) -> Option<Barred> {
  let account = account?;
  let Road::Service(service) = road else {
    return None;
  };

  match receiver.units().web.chat_services_of(account).await {
    Ok(offered) if offered.holds(service) => None,
    Ok(_) => Some(Barred::Narrowed(format!(
      "the delegation chain does not let account {account} use {service}"
    ))),
    Err(why) => Some(Barred::Unread(format!(
      "the delegation chain could not be read for account {account}: {why}"
    ))),
  }
}

/// Why the chain keeps an agent, by its name, from the chat service a road carries, as `bars` judges the account
/// its registration names; a registration that cannot be read keeps it out as the chain would.
pub async fn bars_agent(receiver: &Receiver, agent: &str, road: &Road) -> Option<Barred> {
  if !matches!(road, Road::Service(_)) {
    return None;
  }

  match registered(receiver, agent).await {
    Ok(found) => bars(receiver, found.and_then(|designated| designated.owner_account), road).await,
    Err(why) => Some(Barred::Unread(format!("the registration of {agent} could not be read: {why}"))),
  }
}
