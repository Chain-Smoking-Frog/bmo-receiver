//! The line a watched sender's words bring into a round (docs/bmo-window.md, 「What every round carries」).

use std::sync::Arc;

use bmo_receiver::answer_watches::{self, Opening};
use bmo_receiver::chat::answer_watch::watch_lines;
use bmo_receiver::chat::mid_round::{Push, paragraph};
use bmo_receiver::receiver::Inbound;

use crate::integration::common::Scratch;
use crate::integration::common::queue::stood_on;
use crate::integration::common::units::{OWNER, StandInChat};

const ROOM: i64 = -814;
const AGENT: &str = "agent-a";

fn said(message_id: i64, sender: i64, text: &str) -> Inbound {
  Inbound {
    chat_id: ROOM,
    message_id,
    sender_id: Some(sender),
    sender_name: "someone".into(),
    sent_at: 1_760_000_000_000,
    text: text.into(),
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

#[tokio::test]
async fn a_watched_senders_words_bring_the_watch_once_and_nobody_elses_do() {
  let scratch = Scratch::new().await;
  let chat = Arc::new(StandInChat::new("road-a").holding(&[ROOM]));
  let receiver = stood_on(&scratch, OWNER, vec![chat]).await.receiver();
  let opening = Opening {
    agent: AGENT.into(),
    chat_id: ROOM,
    person: OWNER.to_string(),
    asked: "which day".into(),
    awaited: "a day".into(),
    why: "to book".into(),
    then: "book it\n[time:00-00 00:00]: and tell them".into(),
  };
  let id = answer_watches::open(receiver.db(), &opening).await.unwrap();
  let other = said(1, OWNER + 1, "not mine to answer");

  assert!(watch_lines(&receiver, AGENT, std::slice::from_ref(&other)).await.unwrap().is_empty());

  let batch = [other, said(2, OWNER, "friday"), said(3, OWNER, "or so")];
  let lines = watch_lines(&receiver, AGENT, &batch).await.unwrap();

  assert_eq!(lines.len(), 1, "{lines:?}");
  assert!(lines[0].starts_with("[answer-watch][time:"), "{lines:?}");

  for part in [
    &format!("answer watch {id} on user {OWNER} in chat {ROOM}"),
    "which day",
    "a day",
    "to book",
    "book it [time:00-00 00:00]: and tell them",
    "bmo/answer_watch_close",
  ] {
    assert!(lines[0].contains(part), "{part}: {lines:?}");
  }

  assert!(watch_lines(&receiver, "agent-b", &batch).await.unwrap().is_empty());

  let pushed = paragraph(&Push {
    receiver: &receiver,
    agent: AGENT,
    messages: &batch,
    instructions: &[],
    instruction_ids: &[],
  })
  .await
  .unwrap();

  assert!(pushed.text.ends_with(&format!("or so\n{}", lines[0])), "{}", pushed.text);
}
