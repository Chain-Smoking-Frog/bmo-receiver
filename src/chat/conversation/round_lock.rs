//! The lane's round lock: one round of a lane at a time, and renewable, so a holder that no longer moves keeps
//! nobody waiting.

use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::now_ms;

/// What holds the lock and since when, in epoch milliseconds.
#[derive(Clone, Copy, Debug)]
pub(super) struct Holder {
  pub what: &'static str,
  pub since: i64,
}

// One lock as it stands until it is renewed, with its own holder, so a late release of an old one clears nothing
// of the new one's.
struct Standing {
  permit: Arc<Semaphore>,
  holder: Mutex<Option<Holder>>,
}

impl Standing {
  fn new() -> Arc<Self> {
    Arc::new(Self {
      permit: Arc::new(Semaphore::new(1)),
      holder: Mutex::new(None),
    })
  }

  fn holder(&self) -> std::sync::MutexGuard<'_, Option<Holder>> {
    self.holder.lock().unwrap_or_else(PoisonError::into_inner)
  }

  fn held(self: Arc<Self>, permit: OwnedSemaphorePermit, what: &'static str) -> RoundGuard {
    *self.holder() = Some(Holder {
      what,
      since: now_ms(),
    });

    RoundGuard {
      standing: self,
      _permit: permit,
    }
  }
}

/// The lock held, until dropped.
pub(super) struct RoundGuard {
  standing: Arc<Standing>,
  _permit: OwnedSemaphorePermit,
}

impl Drop for RoundGuard {
  fn drop(&mut self) {
    *self.standing.holder() = None;
  }
}

pub(super) struct RoundLock(Mutex<Arc<Standing>>);

impl Default for RoundLock {
  fn default() -> Self {
    Self(Mutex::new(Standing::new()))
  }
}

impl RoundLock {
  fn standing(&self) -> Arc<Standing> {
    self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
  }

  /// Waits for the lock, in the order asked; one renewed meanwhile is waited for afresh.
  pub async fn take(&self, what: &'static str) -> RoundGuard {
    loop {
      let standing = self.standing();

      // Only a renewal closes a lock.
      if let Ok(permit) = standing.permit.clone().acquire_owned().await {
        return standing.held(permit, what);
      }
    }
  }

  /// The lock where nobody holds it.
  pub fn try_take(&self, what: &'static str) -> Option<RoundGuard> {
    let standing = self.standing();
    let permit = standing.permit.clone().try_acquire_owned().ok()?;

    Some(standing.held(permit, what))
  }

  pub fn holder(&self) -> Option<Holder> {
    *self.standing().holder()
  }

  /// A new lock in the old one's place: whoever waited on the old one waits on this.
  pub fn renew(&self) {
    let mut current = self.0.lock().unwrap_or_else(PoisonError::into_inner);

    std::mem::replace(&mut *current, Standing::new()).permit.close();
  }
}
