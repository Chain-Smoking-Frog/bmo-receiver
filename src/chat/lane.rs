//! A supervisor's lanes (docs/unified-bmo.md, 「A room with a program of its own」, 「The live talk's lane」): its
//! rounds in every room go on its main lane, but for each room where it keeps a program of its own, whose rounds go
//! on a lane and a session of the room's own, and for the words of a live talk answered apart, which go on the talk's
//! own lane. A lane is named by its key, the id the agency gives its session: the supervisor's name for the main
//! lane, `<supervisor>@own-<room>` for a room's own and `<supervisor>@live-<room>` for a live talk's. What the
//! receiver keeps of a session is kept under the key, so the main lane's keys are the supervisor's name as they
//! always were.

use sea_orm::ConnectionTrait;

use crate::Fault;
use receiver_ports::agency::Scope;

// What stands between the supervisor's name and the room's number in an own room's key and in a live talk's.
const OWN: &str = "own-";
const LIVE: &str = "live-";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Held {
  Main,
  Own(i64),
  Live(i64),
}

/// One lane of a supervisor's rounds: its main lane, the lane of one room where it keeps a program of its own, or
/// the lane of one room's live talk answered apart.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Lane {
  agent: String,
  held: Held,
}

impl Lane {
  /// The supervisor's main lane.
  pub fn main(agent: &str) -> Self {
    Lane {
      agent: agent.to_owned(),
      held: Held::Main,
    }
  }

  /// The lane of a room where the supervisor keeps a program of its own.
  pub fn own(agent: &str, room: i64) -> Self {
    Lane {
      agent: agent.to_owned(),
      held: Held::Own(room),
    }
  }

  /// The lane of a room's live talk answered apart.
  pub fn live(agent: &str, room: i64) -> Self {
    Lane {
      agent: agent.to_owned(),
      held: Held::Live(room),
    }
  }

  /// The lane a key names, read at its last `@` as the agency reads a session's id: an own room's or a live talk's
  /// where what follows is `own-` or `live-` and a room's number, a negative one among them, and the main lane of
  /// the whole key otherwise.
  pub fn of_key(key: &str) -> Self {
    let marked = key.rsplit_once('@').and_then(|(agent, scope)| {
      [(OWN, Held::Own as fn(i64) -> Held), (LIVE, Held::Live)]
        .into_iter()
        .find_map(|(mark, held)| Some((agent, held(scope.strip_prefix(mark)?.parse().ok()?))))
    });

    match marked {
      Some((agent, held)) => Lane {
        agent: agent.to_owned(),
        held,
      },
      None => Lane::main(key),
    }
  }

  /// The lane whose session a call names (`BMO_RUN_SESSION`): an own room's or a live talk's by its key, and the
  /// main lane of `agent` for its session across rooms or for one of its rooms' (`<agent>@<room>`). None for a
  /// session that is no lane of the agent's.
  pub fn of_session(agent: &str, session: &str) -> Option<Self> {
    let lane = Lane::of_key(session);

    if lane.held != Held::Main {
      return (lane.agent == agent).then_some(lane);
    }

    let room_of = session.strip_prefix(agent).is_some_and(|rest| {
      rest.is_empty() || rest.strip_prefix('@').is_some_and(|room| room.parse::<i64>().is_ok())
    });

    room_of.then(|| Lane::main(agent))
  }

  /// The lane a supervisor's rounds in a room go on, as it stands: the room's own where the supervisor keeps a
  /// program of its own there, the main lane otherwise. A room with a link in effect has its home's lane, and no
  /// link of the home's is followed.
  pub async fn of_room<C: ConnectionTrait>(db: &C, agent: &str, chat_id: i64) -> Result<Self, Fault> {
    let link = crate::roads::program_room::in_effect(db, agent, chat_id).await?;
    let room = link.map_or(chat_id, |link| link.home);

    Ok(match crate::roads::own_program::supervisor_own_program(db, agent, room).await? {
      true => Lane::own(agent, room),
      false => Lane::main(agent),
    })
  }

  /// The lane's key, the id of its session at the agency.
  pub fn key(&self) -> String {
    match self.held {
      Held::Main => self.agent.clone(),
      Held::Own(room) => format!("{}@{OWN}{room}", self.agent),
      Held::Live(room) => format!("{}@{LIVE}{room}", self.agent),
    }
  }

  /// The supervisor whose lane this is.
  pub fn agent(&self) -> &str {
    &self.agent
  }

  /// The room whose own lane this is, none for any other lane.
  pub fn own_room(&self) -> Option<i64> {
    match self.held {
      Held::Own(room) => Some(room),
      _ => None,
    }
  }

  /// The room whose live talk this lane answers, none for any other lane.
  pub fn live_room(&self) -> Option<i64> {
    match self.held {
      Held::Live(room) => Some(room),
      _ => None,
    }
  }

  /// The one room the lane's rounds answer, none for the main lane.
  pub fn room(&self) -> Option<i64> {
    self.own_room().or(self.live_room())
  }

  /// The room a mark of the lane's session is kept under where the supervisor keeps a session by room: the lane's
  /// one room, whichever room the round is in, else that room.
  pub fn kept_room(&self, chat_id: i64) -> i64 {
    self.room().unwrap_or(chat_id)
  }

  /// The scope the lane's session is started at: an own room's or a live talk's for their lanes, whatever the
  /// supervisor's own scope, and for the main lane the one session across rooms where the supervisor keeps one, the
  /// room's otherwise.
  pub fn scope(&self, unified: bool, chat_id: i64) -> Scope {
    match self.held {
      Held::Own(room) => Scope::OwnRoom { room },
      Held::Live(room) => Scope::LiveTalk { room },
      Held::Main if unified => Scope::Agent,
      Held::Main => Scope::Room { room: chat_id },
    }
  }
}

/// The supervisor a key names: the name itself for a main lane's key, the part before the mark for any other.
pub fn agent_of(key: &str) -> String {
  Lane::of_key(key).agent
}
