//! The catch-up cap (docs/bmo-window.md, 「What every round carries」): a round carries the newest unread messages in
//! their order, as many as the policy sets; the older ones stay in the archive, where the agent's tools read them.

use bmo_receiver::chat::prompt::carried_unread;
use bmo_receiver::receiver::Inbound;
use receiver_policy::chat_round::CHAT_ROUND;

fn unread(message_id: i64) -> Inbound {
  Inbound {
    chat_id: 1,
    message_id,
    sender_id: Some(2),
    sender_name: "tester".into(),
    sent_at: 1_760_000_000 + message_id,
    text: format!("words {message_id}"),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via: "road-a".into(),
    mode: None,
    via_reader: None,
    agents_own: None,
    reader_account: None,
    album: None,
  }
}

fn ids(messages: &[Inbound]) -> Vec<i64> {
  messages.iter().map(|message| message.message_id).collect()
}

#[test]
fn the_catch_up_carries_a_hundred_unread_messages_by_default() {
  assert_eq!(CHAT_ROUND.archived_messages, 100);
}

#[test]
fn more_unread_than_the_cap_carries_the_newest_in_order_and_leaves_the_older_in_the_archive() {
  let (carried, left_out) = carried_unread((1..=7).map(unread).collect(), 4);

  assert_eq!(ids(&carried), vec![4, 5, 6, 7]);
  assert_eq!(left_out, 3);
}

#[test]
fn unread_within_the_cap_are_carried_whole() {
  let (carried, left_out) = carried_unread((1..=4).map(unread).collect(), 4);

  assert_eq!(ids(&carried), vec![1, 2, 3, 4]);
  assert_eq!(left_out, 0);

  let (none, left_out) = carried_unread(vec![], 4);

  assert!(none.is_empty());
  assert_eq!(left_out, 0);
}
