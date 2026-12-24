//! A send of a working round into a room (docs/messages.md, 「Words handed to the room's supervisor」): held while
//! words a person said there are unread by the round's program, and let go otherwise.

use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bmo_chat_client::{AlbumItem, ChatCapability, ChatSend, FileBody};
use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::conversation::Timings;
use bmo_receiver::chat::live::{Label, Noise, Talk, keep_sound};
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::chat::talk_floor::Floor;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::{Context, Inbound, Runner as _, rows};
use bmo_receiver::roads::providers::SaidBy;
use image::{ImageFormat, Rgb, RgbImage};
use receiver_ports::agency::Said;
use room_calls::sends::{
  Act, Asked, Asker, FileInput, FileToSend, PhotoInput, Picture, SayInput, SpeakInput, VoiceInput,
};
use serde_json::{Value, json};

use crate::integration::common::Scratch;
use crate::integration::common::helpers::{owner_said, owners_room, said_in, timings, until};
use crate::integration::common::queue::{Front, front_of, post};
use crate::integration::common::session::StandInSession;
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, StandInChat, deployment, registration, unrun, woken,
};

const SESSION: &str = "agent-a@room";
const WORK: i64 = -500;
const ACCOUNT: i64 = 1;
const ANSWER: &str = "an answer to the first words";
const SECOND: &str = "the second words";

// The owner's chat and another room of the same agent's, its round working on the first words.
struct Working {
  scratch: Scratch,
  data: std::path::PathBuf,
  front: Front,
  chat: Arc<StandInChat>,
  session: Arc<StandInSession>,
  runner: Runner,
}

impl Working {
  async fn new() -> Self {
    Self::timed(timings()).await
  }

  async fn timed(clocks: Timings) -> Self {
    let scratch = Scratch::new().await;

    crate::integration::common::session::no_stages(scratch.db()).await;

    let data = tempfile::tempdir().unwrap();
    let chat = Arc::new(
      StandInChat::new("road-a")
        .owners(OWNER)
        .holding(&[WORK])
        .voicing()
        .canning(&[ChatCapability::Album, ChatCapability::Document]),
    );
    let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
    let session = Arc::new(StandInSession::new(SESSION, "").holding_the_first());
    let receiver = standing.receiver.clone();
    let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), clocks, AGENT);
    let mut agent = registration(AGENT, "Agent A", vec![ADDRESS], None);

    agent.row.insert("voice".to_owned(), json!("voice-a"));
    agent.row.insert("ownerAccount".to_owned(), json!(ACCOUNT));
    standing.agency.registering(vec![agent]);
    standing.agency.grounding(ACCOUNT, &[data.path()]);
    standing.web.admin(ACCOUNT.to_string());
    standing.agency.carrying_on(session.clone());
    *standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
    receiver.hold_runner(Arc::new(runner.clone()));
    rows::allow_chat(scratch.db(), WORK).await.unwrap();

    let path = data.path().to_path_buf();
    let room = Working {
      scratch,
      data: path,
      front: front_of(data, standing),
      chat,
      session,
      runner,
    };

    room.hear(1, "the first words").await;
    until("the round working", || room.session.prompts().len() == 1 && room.session.working()).await;
    room
  }

  async fn hear(&self, message_id: i64, text: &str) {
    self
      .front
      .receiver()
      .message(&owner_said(message_id, text), &Context::default(), owners_room())
      .await
      .unwrap();
  }

  // A line handed to the agent as the wake hands one on.
  async fn handed_on(&self, message: Inbound) {
    self.runner.hand(AGENT, &[], &message, owners_room(), false, false).await;
  }

  // Waits until a push has carried these words towards the working send.
  async fn pushed(&self, words: &str) {
    until(words, || {
      self
        .front
        .standing
        .agency
        .pushes
        .lock()
        .unwrap()
        .iter()
        .any(|(_, sent)| sent.contains(words))
    })
    .await;
  }

  // Waits until the round's picture moved on to this message, which it does once the message has gone in.
  async fn went_in(&self, message_id: i64) {
    until("the words in the round", || {
      self
        .front
        .standing
        .heard
        .events("round-moved")
        .iter()
        .any(|event| event["messageIds"].as_array().is_some_and(|ids| ids.contains(&json!(message_id))))
    })
    .await;
  }

  // A live talk opened in the owner's chat with words still being heard, which a send waits for.
  fn still_hearing(&self) -> Arc<Talk> {
    let receiver = self.front.receiver();
    let talks = receiver.live_talks();

    talks.open(
      1,
      Talk {
        room: OWNER,
        account: ACCOUNT,
        supervisor: AGENT.to_owned(),
        sender_id: OWNER,
        name: "tester".to_owned(),
        said_by: SaidBy::Room,
        called: vec![],
        order: Default::default(),
        floor: Floor::new(false),
      },
    );

    let talk = talks.talk_in(OWNER, AGENT).expect("the talk just opened");

    talk.floor.hearing(0);
    talk
  }

  // Every push from now on waits to be let go.
  fn holding_pushes(&self) -> Arc<tokio::sync::Notify> {
    let release = Arc::new(tokio::sync::Notify::new());

    *self.front.standing.agency.held_pushes.lock().unwrap() = Some(release.clone());
    release
  }

  // The numbers the agency names unread from now on; none, and it fails the read.
  fn queued(&self, unread: Option<&[i64]>) {
    *self.front.standing.agency.unread_words.lock().unwrap() = unread.map(<[i64]>::to_vec);
  }

  fn asked_of_the_agency(&self) -> usize {
    self.front.standing.agency.unread_asks.lock().unwrap().len()
  }

  // One send of the working round's into the owner's chat, and what the receiver answered.
  async fn sends(&self, act: Act) -> Value {
    let asker = Asker {
      room: Some(OWNER),
      via: Some("road-a".to_owned()),
      agent_name: Some(AGENT.to_owned()),
      by: Some(format!("chat:{OWNER}")),
      ..Asker::default()
    };
    let (status, answer) = post(&self.front, "/sends", json!(Asked { asker, act })).await;

    assert!(status.is_success(), "{status} {answer}");
    answer
  }

  async fn over(&self) {
    self.session.let_go();
    until("the round's end", || !self.session.working()).await;
  }
}

fn say(text: &str) -> Act {
  Act::Say(SayInput {
    chat: None,
    via: None,
    text: text.to_owned(),
    reply: false,
    reply_to: None,
    as_is: vec![],
  })
}

fn assert_held(answer: &Value, words: &str) {
  let refusal = answer["refusal"].as_str().unwrap_or_default();

  assert!(refusal.starts_with("nothing was sent into the room"), "{answer}");
  assert!(refusal.contains(words), "the new line stands in the refusal: {answer}");
}

fn assert_went(answer: &Value) {
  assert_eq!((&answer["refusal"], &answer["handed"]), (&Value::Null, &Value::Null), "{answer}");
}

#[tokio::test]
async fn a_send_past_unread_words_leaves_nothing_behind_and_goes_once_they_are_read() {
  let room = Working::new().await;
  let kept = r#"SELECT COUNT(*)::text FROM "messages""#;

  room
    .scratch
    .run(
      r#"INSERT INTO "say_relays" ("chat_id", "reply_to", "opening", "created_at", "expires_at")
         VALUES ($1, $2, 'asked', 0, 4102444800000)"#,
      vec![OWNER.into(), WORK.into()],
    )
    .await;
  room.hear(2, SECOND).await;
  room.queued(Some(&[2]));

  let before = room.scratch.texts(kept).await;
  let first = room.sends(say(ANSWER)).await;

  assert_held(&first, SECOND);
  assert!(first["refusal"].as_str().unwrap().contains("[message:2]"), "{first}");
  assert!(room.chat.sent().is_empty());
  assert_eq!(room.scratch.texts(kept).await, before);
  assert!(room.front.standing.heard.events("sent").is_empty());
  assert_eq!(
    room
      .scratch
      .texts(r#"SELECT COUNT(*)::text FROM "say_relays" WHERE "delivered_at" IS NULL"#)
      .await,
    ["1"]
  );

  // Another call of the same response, written before the words were read.
  assert_held(&room.sends(say("a second line")).await, SECOND);

  room.queued(Some(&[]));
  assert_went(&room.sends(say(ANSWER)).await);
  assert_eq!(room.chat.sent().len(), 1);
  room.over().await;
}

#[tokio::test]
async fn words_that_keep_coming_hold_a_room_twice_and_the_third_send_goes() {
  let room = Working::new().await;

  room.hear(2, SECOND).await;
  room.queued(Some(&[2]));
  assert_held(&room.sends(say(ANSWER)).await, SECOND);

  room.hear(3, "the third words").await;
  room.queued(Some(&[2, 3]));
  assert_held(&room.sends(say(ANSWER)).await, "the third words");

  room.hear(4, "the fourth words").await;
  room.queued(Some(&[2, 3, 4]));
  assert_went(&room.sends(say(ANSWER)).await);
  room.over().await;
}

#[tokio::test]
async fn words_of_another_room_an_agents_line_and_a_talks_sound_hold_nothing() {
  let room = Working::new().await;
  let agents = Inbound {
    agents_own: Some(true),
    ..owner_said(5, "an agent's line")
  };
  let sound = owner_said(6, "a door closing");

  room
    .scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES ($1, 6, $1, 'tester', $2, $3, 'road-a')"#,
      vec![OWNER.into(), sound.sent_at.into(), sound.text.clone().into()],
    )
    .await;

  let noise = Noise {
    talk: "talk-1".to_owned(),
    sounds: vec![Label {
      name: "door".to_owned(),
      code: "door".to_owned(),
      score: 0.9,
    }],
    woke: true,
  };

  keep_sound(room.scratch.db(), OWNER, 6, &noise).await.unwrap();
  room.handed_on(agents).await;
  room.handed_on(sound).await;
  room.handed_on(said_in(WORK, 7, "words in the other room")).await;
  room.queued(Some(&[5, 6, 7]));
  for words in ["an agent's line", "door", "words in the other room"] {
    room.pushed(words).await;
  }

  assert_went(&room.sends(say(ANSWER)).await);
  assert_eq!(room.asked_of_the_agency(), 0, "none of them is asked about");
  let other = room.runner.of(AGENT).unread_words(OWNER, WORK).await;

  assert_eq!(
    other.iter().map(|word| word.message_id).collect::<Vec<_>>(),
    [7],
    "it holds its own room"
  );
  room.over().await;
}

#[tokio::test]
async fn a_send_with_no_new_words_asks_the_agency_nothing() {
  let room = Working::new().await;

  assert_went(&room.sends(say(ANSWER)).await);
  assert_eq!(room.asked_of_the_agency(), 0);
  room.over().await;
}

#[tokio::test]
async fn an_agency_that_fails_the_read_holds_no_word_already_in_the_round() {
  let room = Working::new().await;

  room.hear(2, SECOND).await;
  room.went_in(2).await;
  room.queued(None);

  assert_went(&room.sends(say(ANSWER)).await);
  assert_eq!(room.asked_of_the_agency(), 1);
  room.over().await;
}

#[tokio::test]
async fn words_still_gathering_are_waited_for_and_held_on_without_asking_the_agency() {
  let room = Working::new().await;
  let lane = room.runner.of(AGENT);
  let gathering = lane.hold_queues().await;

  room.hear(2, SECOND).await;

  let mut judged = pin!(lane.unread_words(OWNER, OWNER));

  // Polled once, the judgement has taken its look and waits for the push to bring the words.
  assert!(pending(judged.as_mut()).await, "the send is not judged before the words are in");
  drop(gathering);

  let unread: Vec<i64> = judged.await.iter().map(|word| word.message_id).collect();

  assert_eq!(unread, [2]);
  assert_eq!(room.asked_of_the_agency(), 0);
  room.over().await;
}

fn numbers(words: &[Inbound]) -> Vec<i64> {
  words.iter().map(|word| word.message_id).collect()
}

async fn pending(future: std::pin::Pin<&mut impl Future>) -> bool {
  tokio::select! {
    biased;
    _ = future => false,
    () = std::future::ready(()) => true,
  }
}

#[tokio::test]
async fn words_a_push_was_carrying_as_the_send_was_asked_hold_it_only_while_they_stand_queued() {
  for queued in [vec![], vec![2]] {
    let room = Working::new().await;
    let lane = room.runner.of(AGENT);
    let talk = room.still_hearing();
    let release = room.holding_pushes();

    room.hear(2, SECOND).await;
    room.pushed(SECOND).await;
    room.queued(Some(&queued));

    let mut judged = pin!(lane.unread_words(OWNER, OWNER));

    assert!(pending(judged.as_mut()).await, "the send waits for the words being heard");
    release.notify_one();
    room.went_in(2).await;
    talk.floor.unheard();

    assert_eq!(numbers(&judged.await), queued);
    assert_eq!(room.asked_of_the_agency(), 1);
    room.over().await;
  }
}

#[tokio::test]
async fn words_that_come_and_go_in_while_a_send_waits_hold_it() {
  let room = Working::new().await;
  let lane = room.runner.of(AGENT);
  let talk = room.still_hearing();

  room.queued(Some(&[]));

  let mut judged = pin!(lane.unread_words(OWNER, OWNER));

  assert!(pending(judged.as_mut()).await, "the send waits for the words being heard");
  room.hear(2, SECOND).await;
  room.went_in(2).await;
  talk.floor.unheard();

  assert_eq!(numbers(&judged.await), [2]);
  assert_eq!(room.asked_of_the_agency(), 0);
  room.over().await;
}

#[tokio::test]
async fn words_of_a_push_given_up_on_are_still_known_as_carried_when_a_later_send_is_asked() {
  let room = Working::timed(hurried()).await;
  let lane = room.runner.of(AGENT);
  let release = room.holding_pushes();

  room.hear(2, SECOND).await;
  room.pushed(SECOND).await;
  assert_went(&room.sends(say(ANSWER)).await);

  let talk = room.still_hearing();

  room.queued(Some(&[]));

  let mut judged = pin!(lane.unread_words(OWNER, OWNER));

  assert!(pending(judged.as_mut()).await, "the send waits for the words being heard");
  release.notify_one();
  room.went_in(2).await;
  talk.floor.unheard();

  assert_eq!(numbers(&judged.await), [] as [i64; 0]);
  assert_eq!(room.asked_of_the_agency(), 1);
  room.over().await;
}

// The one file a send carries, with its name and caption.
fn file_of(send: &ChatSend) -> (FileBody, &str, Option<&str>) {
  match send {
    ChatSend::Document { bytes, file_name } => (bytes.clone(), file_name, None),
    ChatSend::Album { items, caption } => match items.as_slice() {
      [AlbumItem::File(file)] => (file.bytes.clone(), &file.name, caption.as_deref()),
      _ => panic!("one file, not {items:?}"),
    },
    _ => panic!("a picture or a file, not {send:?}"),
  }
}

// The clocks a test waits out in place of the policy's, and a bound under the policy's wait for a push.
const SHORT: Duration = Duration::from_millis(200);
const BOUND: Duration = Duration::from_secs(4);

fn hurried() -> Timings {
  Timings {
    settle: SHORT,
    ask: SHORT,
    ..timings()
  }
}

#[tokio::test]
async fn a_send_goes_once_a_push_that_never_settles_has_had_its_time() {
  let room = Working::timed(hurried()).await;
  let release = room.holding_pushes();

  room.hear(2, SECOND).await;
  room.pushed(SECOND).await;

  let answer = tokio::time::timeout(BOUND, room.sends(say(ANSWER))).await.expect("the send goes");

  assert_went(&answer);
  assert_eq!(room.chat.sent().len(), 1);
  assert_eq!(room.asked_of_the_agency(), 0);
  release.notify_one();
  room.over().await;
}

#[tokio::test]
async fn a_send_goes_once_an_agency_that_never_answers_has_had_its_time() {
  let room = Working::timed(hurried()).await;

  room.front.standing.agency.unread_hangs.store(true, Ordering::SeqCst);
  room.hear(2, SECOND).await;
  room.went_in(2).await;

  let answer = tokio::time::timeout(BOUND, room.sends(say(ANSWER))).await.expect("the send goes");

  assert_went(&answer);
  assert_eq!(room.chat.sent().len(), 1);
  assert_eq!(room.asked_of_the_agency(), 1);
  room.over().await;
}

#[tokio::test]
async fn every_direct_send_is_held_and_each_goes_once_the_words_are_read() {
  let room = Working::new().await;
  let picture = room.data.join("drawing.png");
  let note = room.data.join("note.ogg");
  let notes = room.data.join("notes.txt");
  let mut png = Vec::new();

  RgbImage::from_pixel(4, 4, Rgb([1, 2, 3]))
    .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
    .unwrap();
  std::fs::write(&picture, png).unwrap();
  std::fs::write(&note, b"OggS-sound").unwrap();
  std::fs::write(&notes, b"notes").unwrap();

  let named = |path: &std::path::Path| path.to_string_lossy().into_owned();
  let photo = |caption: Option<&str>| {
    Act::Photo(PhotoInput {
      chat: None,
      via: None,
      pictures: vec![Picture {
        url: named(&picture),
        label: None,
      }],
      caption: caption.map(str::to_owned),
      reply_to: None,
      owner_message: None,
      as_is: vec![],
    })
  };
  let file = |caption: Option<&str>| {
    Act::File(FileInput {
      chat: None,
      via: None,
      files: vec![FileToSend {
        path: named(&notes),
        name: None,
      }],
      caption: caption.map(str::to_owned),
      reply_to: None,
      owner_message: None,
      as_is: vec![],
    })
  };
  let sends = || {
    [
      say(ANSWER),
      Act::Speak(SpeakInput {
        chat: None,
        via: None,
        text: ANSWER.to_owned(),
        spoken: None,
        emotion: None,
        reply_to: None,
        as_is: vec![],
        alerts: vec![],
      }),
      Act::Voice(VoiceInput {
        chat: None,
        via: None,
        path: named(&note),
        caption: None,
        said: Some("a note".to_owned()),
        transcript: None,
        reply_to: None,
        as_is: vec![],
      }),
      photo(Some("a drawing")),
      photo(None),
      file(Some("the notes")),
      file(None),
    ]
  };

  // A speech the engine has made, so an answer said aloud goes out at once.
  *room.front.standing.voice.state.lock().unwrap() = "done".to_owned();
  room.hear(2, SECOND).await;
  room.queued(Some(&[2]));
  for act in sends() {
    assert_held(&room.sends(act).await, SECOND);
  }
  assert!(room.chat.sent().is_empty());

  room.queued(Some(&[]));
  for act in sends() {
    assert_went(&room.sends(act).await);
  }
  let sent = room.chat.sent();

  assert_eq!(sent.len(), 7);

  let worded: Vec<&str> = sent[..3]
    .iter()
    .map(|request| match &request.send {
      ChatSend::Text { text, .. } => text.as_str(),
      ChatSend::Voice { said, .. } => said.as_str(),
      other => panic!("words, not {other:?}"),
    })
    .collect();

  assert_eq!(worded, [ANSWER, ANSWER, "a note"]);

  // The pictures and files of the held calls arrive whole, with their captions.
  let drawing = (std::fs::read(&picture).unwrap(), "drawing.png");
  let written = (b"notes".to_vec(), "notes.txt");

  assert_eq!(
    sent[3..].iter().map(|request| file_of(&request.send)).collect::<Vec<_>>(),
    [
      (drawing.clone(), Some("a drawing")),
      (drawing, None),
      (written.clone(), Some("the notes")),
      (written, None),
    ]
    .map(|((bytes, name), caption)| (FileBody::Inline(bytes), name, caption))
  );
  room.over().await;
}
