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

pub const ALL: [Permission; 8] = [
  Permission::Read,
  Permission::Write,
  Permission::Invite,
  Permission::Kick,
  Permission::Redact,
  Permission::Settings,
  Permission::BringSupervisor,
  Permission::SupervisorTools,
];

/// What a supervisor may hold, each only while its person holds it too.
pub const SUPERVISOR: [Permission; 3] = [Permission::Read, Permission::Write, Permission::SupervisorTools];
