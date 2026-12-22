//! A name tag is the chat service's mark, never the record's words (docs/messages.md, 「The archive」): a line
//! handed back under the room's own number is filed as the agent whose tag it begins with, the tag taken off, else
//! as the agent the room keeps under its number, else as the default answerer.

use bmo_receiver::receiver::wake::agents::{tag_beginning, untagged, words_untagged};
use bmo_receiver::receiver::{Context, Inbound};

use crate::integration::common::Scratch;
use crate::integration::common::helpers::agent_room as room;
use crate::integration::common::units::{AGENT, SENDER, StandInChat, registration, standing};

const AGENT_NUMBER: i64 = 7;
const ROOM: i64 = -140;
// Another supervisor's own name tag, an emoji in it, beside the default answerer's tag made of its label.
const OTHER: &str = "agent-b";
const OTHER_TAG: &str = "\u{1F338} Agent B";

fn line(message_id: i64, text: &str) -> Inbound {
  Inbound {
    chat_id: ROOM,
    message_id,
    sender_id: Some(AGENT_NUMBER),
    sender_name: "the owner's account".into(),
    sent_at: 1_760_000_000 + message_id,
    text: text.into(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via: "road-a".into(),
    mode: Some("human-avatar".into()),
    via_reader: None,
    agents_own: None,
    reader_account: None,
    album: None,
  }
}

#[test]
fn the_longest_tag_standing_alone_names_the_agent_and_comes_off_with_the_line_break_after_it() {
  let tags = vec![
    ("a".to_owned(), "\u{1F916} Agent".to_owned()),
    ("b".to_owned(), "\u{1F916} Agent B".to_owned()),
  ];

  // The line break a send puts after the tag names the agent the same a space does.
  assert_eq!(
    tag_beginning(&tags, "\u{1F916} Agent B\nhello").map(|(agent, _)| agent.as_str()),
    Some("b")
  );
  assert_eq!(
    tag_beginning(&tags, "\u{1F916} Agent\nhello").map(|(agent, _)| agent.as_str()),
    Some("a")
  );
  // A tag run on into a longer word is no tag, and neither is the emoji alone.
  assert_eq!(tag_beginning(&tags, "\u{1F916} Agents\nhello"), None);
  assert_eq!(tag_beginning(&tags, "\u{1F916} hello"), None);

  assert_eq!(untagged("\u{1F916} Agent B", "\u{1F916} Agent B\ntwo lines"), "two lines");
  // Lines from before the line break, tagged with a space, are read the same way.
  assert_eq!(
    tag_beginning(&tags, "\u{1F916} Agent B hello").map(|(agent, _)| agent.as_str()),
    Some("b")
  );
  assert_eq!(untagged("\u{1F916} Agent B", "\u{1F916} Agent B  two spaces"), " two spaces");
  // A placeholder the service writes before the typed words stays, and the tag after it comes off.
  assert_eq!(
    words_untagged("\u{1F916} Agent B", "\u{1F916} Agent B\nhi", "[Attachment 9] \u{1F916} Agent B\nhi"),
    "[Attachment 9] hi"
  );
}

#[tokio::test]
async fn a_line_read_back_is_filed_as_the_agent_its_tag_names_without_the_tag() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let chat = std::sync::Arc::new(StandInChat::new("road-a").holding(&[ROOM]));
  let standing = standing(scratch.db(), bmo_receiver::data_root::DataRoot::new(data.path()), vec![chat]);
  let mut other = registration(OTHER, "Agent B", vec![], None);

  other.row.insert("nameTag".to_owned(), serde_json::json!(OTHER_TAG));
  standing.agency.registering(vec![registration(AGENT, SENDER, vec![], None), other]);
  bmo_receiver::receiver::rows::allow_chat(scratch.db(), ROOM).await.unwrap();

  let receiver = &standing.receiver;
  let default_tag = bmo_receiver::receiver::wake::agents::default_name_tag(SENDER);
  let typed = Context {
    spoken_text: Some(format!("{OTHER_TAG}\nunder a file")),
    ..Context::default()
  };

  // Lines handed back with the line break after the tag, as the service puts it.
  for (inbound, context) in [
    (line(1, &format!("{OTHER_TAG}\non my way")), Context::default()),
    (line(2, &format!("{default_tag}\nhere")), Context::default()),
    (line(3, &format!("[Attachment 9] {OTHER_TAG}\nunder a file")), typed),
    (line(4, "no tag at all"), Context::default()),
    // A line from before the line break, tagged with a space, is read the same way.
    (line(5, &format!("{OTHER_TAG} with a space")), Context::default()),
  ] {
    receiver.message(&inbound, &context, room()).await.unwrap();
  }

  // The other agent's line kept with no tag, then handed back again with none, as from a service that took it off
  // itself: the kept agent stands.
  receiver.message(&line(1, "on my way"), &Context::default(), room()).await.unwrap();
  // An edit of the agent's line read back with its tag on is kept without it.
  receiver
    .edited(&line(2, &format!("{default_tag}\nhere, edited")), &Context::default(), room())
    .await
    .unwrap();

  let kept = scratch
    .texts(&format!(
      r#"SELECT concat_ws('|', "message_id", "agent_name", "sender_name", "text") FROM "messages"
         WHERE "chat_id" = {ROOM} ORDER BY "message_id""#
    ))
    .await;

  assert_eq!(
    kept,
    [
      "1|agent-b|Agent B|on my way",
      &format!("2|{AGENT}|{SENDER}|here, edited"),
      "3|agent-b|Agent B|[Attachment 9] under a file",
      &format!("4|{AGENT}|{SENDER}|no tag at all"),
      "5|agent-b|Agent B|with a space",
    ]
  );
}
