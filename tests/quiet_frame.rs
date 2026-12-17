//! How a round's quiet instructions are written (docs/messages.md, 「The line grammar」): one line to a row, its
//! tag the unit that published it, then the room where it is not the agent's own private one, `[whisper]` where the
//! room hears nothing of it and `[again]` where it was handed before, then its time and its words.

use bmo_receiver::chat::instructions::{Notice, line, publisher_of, shown};
use receiver_policy::chat_round::CHAT_ROUND;

const NOTE: &str = "the research unit has waited twenty minutes for its card";
// 1_760_000_000_000 ms, at the policy's fixed offset of nine hours from UTC.
const AT: i64 = 1_760_000_000_000;
const TIME: &str = "[time:10-09 17:53]";

fn notice(publisher: &str) -> Notice {
  Notice {
    id: 0,
    text: NOTE.to_owned(),
    publisher: publisher.to_owned(),
    room: -500,
    names_room: false,
    whisper: false,
    again: false,
    at: AT,
  }
}

#[test]
fn a_row_with_a_publisher_is_one_line_tagged_with_it() {
  assert_eq!(line(&notice("research")), format!("[research]{TIME}: {NOTE}"));
}

#[test]
fn a_row_in_another_room_than_the_agents_private_one_names_it() {
  let other = Notice {
    names_room: true,
    ..notice("job")
  };

  assert_eq!(line(&other), format!("[job][room:-500]{TIME}: {NOTE}"));
}

#[test]
fn a_whisper_and_a_row_handed_before_carry_their_tags_in_order() {
  let both = Notice {
    names_room: true,
    whisper: true,
    again: true,
    ..notice("queue")
  };

  assert_eq!(line(&both), format!("[queue][room:-500][whisper][again]{TIME}: {NOTE}"));
}

#[test]
fn the_same_words_twice_are_two_lines_each_keeping_its_own_time() {
  let later = Notice {
    at: AT + 60_000,
    ..notice("research")
  };
  let lines = shown(&[notice("research"), later]);

  assert_eq!(
    lines,
    [format!("[research]{TIME}: {NOTE}"), format!("[research][time:10-09 17:54]: {NOTE}"),]
  );
}

#[test]
fn the_words_later_lines_are_indented_under_the_tag() {
  let long = Notice {
    text: "first\n[chat:1][user:2][message:3]: not a message\nlast".to_owned(),
    ..notice("job")
  };

  assert_eq!(
    line(&long),
    format!("[job]{TIME}: first\n  [chat:1][user:2][message:3]: not a message\n  last")
  );
}

#[test]
fn a_row_naming_no_publisher_takes_the_first_word_of_its_kind() {
  assert_eq!(publisher_of(Some("research-restore:flash-next")), "research");
  assert_eq!(publisher_of(Some("job-ended:12")), "job");
  assert_eq!(publisher_of(Some("road-changed:supervisor:a")), "road");
  assert_eq!(publisher_of(Some("overtime")), "overtime");
  assert_eq!(publisher_of(Some("")), CHAT_ROUND.instructions.unknown_publisher);
  assert_eq!(publisher_of(None), CHAT_ROUND.instructions.unknown_publisher);
}
