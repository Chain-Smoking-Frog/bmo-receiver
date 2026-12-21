//! What a member of a federated room may be allowed.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
  Read,
  Write,
  Invite,
  Kick,
  Redact,
  Settings,
  BringSupervisor,
  SupervisorTools,
}

/// What an invite code grants where its issuer names nothing.
pub const INVITED: [Permission; 3] = [Permission::Read, Permission::Write, Permission::BringSupervisor];
