//! The talks' composition (docs/api.md, 「Talks」, `POST /talks`): a message is one tagged line of the system's own, the
//! last few messages restated as notes under it, each clipped, and a subject's head names what it is about.

use bmo_receiver::chat::talk::{
  DocumentTopic, ItemTopic, TalkMessage, clip, document_request, item_request, prompt,
};
use receiver_policy::talk::TALK;

#[test]
fn a_message_restates_only_the_last_few_messages_each_clipped() {
  let messages: Vec<TalkMessage> = (0..TALK.messages_given + 2)
    .map(|at| TalkMessage {
      owner: at % 2 == 0,
      text: format!("message {at}"),
    })
    .collect();
  let written = prompt(&["[talk][about:thing]".to_owned()], &messages, "now", "Owner", "Agent A", 0);
  let lines: Vec<&str> = written.lines().collect();

  assert_eq!(lines[0], "[talk][about:thing][time:01-01 09:00]: now");
  assert_eq!(lines.len(), 1 + TALK.messages_given);
  assert_eq!(lines[1], "before: Owner: message 2");
  assert_eq!(lines[TALK.messages_given], "before: Agent A: message 7");
  assert_eq!(clip("abcdef", 3), "abc…");
}

#[test]
fn an_item_message_opens_on_the_item_by_its_number_title_and_state() {
  let request = item_request(
    &ItemTopic {
      id: 900,
      title: "Talk about items".into(),
      done: false,
      merged_into: None,
      held: true,
      hold: Some("pause".into()),
      stopping: true,
      approved: true,
      status: "waiting".into(),
    },
    vec![],
    "Where is it?".into(),
  );

  assert_eq!(request.head, ["[talk][item:900]", "item: Talk about items (winding down)"]);
  assert_eq!(
    prompt(&request.head, &request.messages, &request.said, "Owner", "Agent A", 0),
    "[talk][item:900][time:01-01 09:00]: Where is it?\nitem: Talk about items (winding down)"
  );
}

#[test]
fn a_document_message_carries_the_passage_selected_under_its_heading() {
  let request = document_request(
    &DocumentTopic {
      document: "docs/wake.md".into(),
      label: "docs".into(),
      writer: "the jobs".into(),
      file: "/repo/docs/wake.md".into(),
      version: "a".repeat(64),
      heading: Some("The window".into()),
      passage: Some("A room that woke the agent\nkeeps a window.".into()),
      translated: true,
    },
    vec![],
    "Why three minutes?".into(),
  );

  assert_eq!(
    request.head,
    [
      "[talk][document:/repo/docs/wake.md]",
      "document: docs/wake.md (docs, written by the jobs), version sha256:aaaaaaaaaaaa",
      "passage under the heading \"The window\", selected in the viewer's translation, not in the original: A room \
       that woke the agent\n  keeps a window.",
    ]
  );
}
