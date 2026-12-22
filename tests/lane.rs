//! A supervisor's lanes as their keys name them (docs/unified-bmo.md, 「A room with a program of its own」): the main
//! lane under the supervisor's name, a room's own under `<supervisor>@own-<room>`, the same string as its session's
//! id at the agency, read back at its last `@` whatever the room's sign.

use bmo_receiver::chat::lane::{Lane, agent_of};
use receiver_ports::agency::Scope;

#[test]
fn a_lane_s_key_is_its_session_s_id_and_reads_back_as_the_same_lane() {
  assert_eq!(
    Lane::main("agent-a").key(),
    "agent-a",
    "the main lane's keys stay the supervisor's name"
  );
  assert_eq!(Lane::own("agent-a", 42).key(), "agent-a@own-42");
  assert_eq!(Lane::own("agent-a", -5).key(), "agent-a@own--5", "a negative room keeps its sign");

  for lane in [Lane::main("agent-a"), Lane::own("agent-a", 42), Lane::own("agent-a", -5)] {
    assert_eq!(Lane::of_key(&lane.key()), lane);
  }

  assert_eq!(Lane::of_key("agent-a@own--5").own_room(), Some(-5));
  assert_eq!(agent_of("agent-a@own--5"), "agent-a");
  assert_eq!(agent_of("agent-a"), "agent-a");
  // A room's session of the room scope, or anything after `@` that names no own room, is no own room's lane.
  assert_eq!(Lane::of_key("agent-a@-7").own_room(), None);
  assert_eq!(Lane::of_key("agent-a@own-x").own_room(), None);
}

#[test]
fn an_own_room_s_lane_starts_its_session_at_the_own_room_scope_whatever_the_supervisor_s() {
  assert_eq!(Lane::own("agent-a", 42).scope(true, 42), Scope::OwnRoom { room: 42 });
  assert_eq!(Lane::own("agent-a", 42).scope(false, 42), Scope::OwnRoom { room: 42 });
  assert_eq!(Lane::main("agent-a").scope(true, 42), Scope::Agent);
  assert_eq!(Lane::main("agent-a").scope(false, 42), Scope::Room { room: 42 });
}
