//! A feature the receiver names and any attached service may fill (the SDK's `docs/attach.md`, 「Slots」): who
//! fills it now, read off the list of attachments, and the port that service is called by.

use std::sync::Arc;
use std::time::Duration;

use bmo_app_attach::{Account, Slots};
use futures_util::future::BoxFuture;
use tokio::sync::Mutex;

use crate::http::{Caller, Patience, Peer, Wait};

/// The service filling a slot.
pub struct Filler<P: ?Sized> {
  /// Which service at which address: it changes where another one takes the slot.
  pub at: String,
  pub port: Arc<P>,
}

impl<P: ?Sized> Clone for Filler<P> {
  fn clone(&self) -> Self {
    Self {
      at: self.at.clone(),
      port: self.port.clone(),
    }
  }
}

pub trait Filled<P: ?Sized>: Send + Sync {
  /// Who fills the slot now; none where nothing does.
  fn filler(&self) -> BoxFuture<'_, Option<Filler<P>>>;
}

/// A slot read off the web unit, its filler called under the receiver's key alone.
pub struct AttachedSlot<P: ?Sized> {
  reading: Option<(Arc<Slots>, String)>,
  slot: &'static str,
  port: fn(Caller) -> Arc<P>,
  patience: Duration,
  kept: Mutex<Option<Filler<P>>>,
}

impl<P: ?Sized> AttachedSlot<P> {
  /// The slot as `reading` answers it under the key it calls with; with no reading, nothing fills it.
  pub fn new(
    reading: Option<(Arc<Slots>, String)>,
    slot: &'static str,
    port: fn(Caller) -> Arc<P>,
  ) -> Self {
    Self {
      reading,
      slot,
      port,
      patience: Patience::default().every,
      kept: Mutex::default(),
    }
  }

  /// The same slot, a call on a filler that does not listen offered again after `interval`.
  #[must_use]
  pub fn offering_every(mut self, interval: Duration) -> Self {
    self.patience = interval;
    self
  }
}

/// The list of attachments as the web unit at `address` answers the unit holding `key`.
pub fn slots(address: &str, token: &str, key: &str) -> Arc<Slots> {
  Arc::new(Slots::new(Account::new(address, token, key)))
}

// A call waiting on a filler that does not listen is offered again only while the slot still names its address.
struct WhileFilled {
  slots: Arc<Slots>,
  slot: &'static str,
  address: String,
}

impl Wait for WhileFilled {
  fn wait(&self, interval: Duration) -> BoxFuture<'_, ()> {
    Box::pin(tokio::time::sleep(interval))
  }

  fn again(&self) -> BoxFuture<'_, bool> {
    Box::pin(async {
      matches!(self.slots.first(self.slot).await, Ok(Some(filler)) if filler.address == self.address)
    })
  }
}

impl<P: ?Sized + Send + Sync> Filled<P> for AttachedSlot<P> {
  fn filler(&self) -> BoxFuture<'_, Option<Filler<P>>> {
    Box::pin(async {
      let (slots, key) = self.reading.as_ref()?;
      let attached = match slots.first(self.slot).await {
        Ok(attached) => attached?,
        Err(why) => {
          eprintln!("bmo-receiver: who fills {} was not read: {why}", self.slot);

          return None;
        }
      };
      let at = format!("{} {}", attached.service, attached.address);
      let mut kept = self.kept.lock().await;

      if let Some(filler) = kept.as_ref().filter(|filler| filler.at == at) {
        return Some(filler.clone());
      }

      let waiter = WhileFilled {
        slots: slots.clone(),
        slot: self.slot,
        address: attached.address.clone(),
      };
      let peer = Peer {
        base: attached.address,
        token: key.clone(),
        old_token: None,
      };
      let caller = Caller::new(&peer).with_patience(Patience {
        every: self.patience,
        waiter: Arc::new(waiter),
      });
      let filler = Filler {
        at,
        port: (self.port)(caller),
      };
      *kept = Some(filler.clone());

      Some(filler)
    })
  }
}
