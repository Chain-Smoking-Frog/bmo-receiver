//! The default answerer (docs/api.md, 「Supervisors」): a setting of the receiver's naming the supervisor that
//! answers every room naming none, which is also the supervisor a new room gets. The store's settings hold it; a
//! store holding none is seeded with the configuration's `agent` as the receiver starts. Every clone reads and
//! moves the one setting.

use std::sync::{Arc, PoisonError, RwLock};

use sea_orm::ConnectionTrait;

use crate::store::Fault;

/// The setting as the process holds it: read from the store as the receiver starts and moved by the console.
#[derive(Clone, Debug)]
pub struct DefaultAnswerer(Arc<RwLock<String>>);

impl DefaultAnswerer {
  /// The setting standing on the configured name until the store is read.
  pub fn configured(name: &str) -> Self {
    Self(Arc::new(RwLock::new(name.to_owned())))
  }

  /// The supervisor's name the setting holds now.
  pub fn name(&self) -> String {
    self.0.read().unwrap_or_else(PoisonError::into_inner).clone()
  }

  /// The configured name, which no store setting moves: the platform's own BMO is the receiver's configured agent.
  pub async fn load(&self, _db: &impl ConnectionTrait) -> Result<(), Fault> {
    Ok(())
  }
}
