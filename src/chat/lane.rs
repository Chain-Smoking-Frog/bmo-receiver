//! A supervisor's lanes (docs/unified-bmo.md, 「A room with a program of its own」): its rounds in every room go on
//! its main lane, but for each room that keeps a program of its own, whose rounds go on a lane and a session of the
//! room's own. A lane is named by its key, the id the agency gives its session: the supervisor's name for the main
//! lane, and `<supervisor>@own-<room>` for a room's own. What the receiver keeps of a session is kept under the
//! key, so the main lane's keys are the supervisor's name as they always were.

use sea_orm::ConnectionTrait;

use crate::Fault;
use receiver_ports::agency::Scope;

// What stands between the supervisor's name and the room's number in an own room's key.
const OWN: &str = "own-";

/// One lane of a supervisor's rounds: its main lane, or the lane of one room that keeps a program of its own.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Lane {
  agent: String,
  own_room: Option<i64>,
}

impl Lane {
  /// The supervisor's main lane.
  pub fn main(agent: &str) -> Self {
    Lane {
      agent: agent.to_owned(),
      own_room: None,
    }
  }

  /// The lane of a room that keeps a program of its own.
  pub fn own(agent: &str, room: i64) -> Self {
    Lane {
      agent: agent.to_owned(),
      own_room: Some(room),
    }
  }

  /// The lane a key names, read at its last `@` as the agency reads a session's id: an own room's where what follows
  /// is `own-` and a room's number, a negative one among them, and the main lane of the whole key otherwise.
  pub fn of_key(key: &str) -> Self {
    let own = key
      .rsplit_once('@')
      .and_then(|(agent, scope)| Some((agent, scope.strip_prefix(OWN)?.parse::<i64>().ok()?)));

    match own {
      Some((agent, room)) => Lane::own(agent, room),
      None => Lane::main(key),
    }
  }

  /// The lane a supervisor's rounds in a room go on, as the room stands: its own where it keeps a program of its
  /// own, the main lane otherwise.
  pub async fn of_room<C: ConnectionTrait>(db: &C, agent: &str, chat_id: i64) -> Result<Self, Fault> {
    Ok(match crate::roads::own_program::own_program(db, chat_id).await? {
      true => Lane::own(agent, chat_id),
      false => Lane::main(agent),
    })
  }

  /// The lane's key, the id of its session at the agency.
  pub fn key(&self) -> String {
    match self.own_room {
      Some(room) => format!("{}@{OWN}{room}", self.agent),
      None => self.agent.clone(),
    }
  }

  /// The supervisor whose lane this is.
  pub fn agent(&self) -> &str {
    &self.agent
  }

  /// The room whose own lane this is, none for the main lane.
  pub fn own_room(&self) -> Option<i64> {
    self.own_room
  }

  /// The room a round of the lane answers where nothing names one: the own room for an own lane, `otherwise` for the
  /// main lane.
  pub fn home(&self, otherwise: Option<i64>) -> Option<i64> {
    self.own_room.or(otherwise)
  }

  /// The scope the lane's session is started at: an own room's for an own lane, whatever the supervisor's own scope,
  /// and for the main lane the one session across rooms where the supervisor keeps one, the room's otherwise.
  pub fn scope(&self, unified: bool, chat_id: i64) -> Scope {
    match self.own_room {
      Some(room) => Scope::OwnRoom { room },
      None if unified => Scope::Agent,
      None => Scope::Room { room: chat_id },
    }
  }
}

/// The supervisor a key names: the name itself for a main lane's key, the part before `@own-` for an own room's.
pub fn agent_of(key: &str) -> String {
  Lane::of_key(key).agent
}
