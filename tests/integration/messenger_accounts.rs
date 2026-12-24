//! A person's messenger account (`docs/receiver.md`, 「A person's messenger account」): a call that acts in a
//! person's own account carries the account they set on that chat service, every other call carries none, a
//! setting that cannot be read stops the call, and every account hands its own the same way; and
//! the sender that account attaches as on the service is linked to the person beside the call, once a span. A
//! person's own words and acts name that person, and an agent's in a person's voice its owner, whatever supervisors
//! the room names (`docs/receiver.md`, 「A room's chat providers」).

use std::sync::Arc;
use std::time::Duration;

use bmo_chat_client::{
  AttachedQuery, ChatCapability, ChatMessengerAccount, ChatModeStanding, ChatSend, ChatSendRequest,
  ChatSticker, ChatVerb, ChatVoice, FileBody, FileItem,
};
use bmo_receiver::chat::reply::voice_of;
use bmo_receiver::receiver::chain::Messengers;
use bmo_receiver::roads::providers::{self, Carried, Delivery, SaidBy};
use bmo_receiver::roads::{Road, Roads};
use receiver_ports::chat::{Chat, ChatServices};
use serde_json::json;

use crate::integration::common::Scratch;
use crate::integration::common::helpers::on_node;
use crate::integration::common::queue::{Front, TOKEN, get, keyed, post, stood_on};
use crate::integration::common::units::{OWNER, OWNERS_ACCOUNT, StandInChat, StandInWeb, registration};

const ROAD: &str = "chat-a";
const ROOM: i64 = -810;
const ANOTHER: i64 = 1;

// The roads to one chat service, reading people's messenger accounts from `web`.
fn roads(chat: &Arc<StandInChat>, web: &Arc<StandInWeb>) -> Roads {
  let roads = Roads::new(ChatServices::of([(ROAD.to_owned(), chat.clone() as Arc<dyn Chat>)]));

  roads.with_messengers(Arc::new(Messengers::new(web.clone())));
  roads
}

fn said(account: Option<i64>, mode: Option<ChatVoice>, speaker: Option<&str>) -> ChatSendRequest {
  let mut request = ChatSendRequest::new(
    ROOM,
    ChatSend::Text {
      text: "hello".into(),
      silent: false,
      fold: false,
      mentions: Vec::new(),
    },
  );

  request.account_id = account;
  request.mode = mode;
  request.speaker = speaker.map(str::to_owned);
  request
}

#[tokio::test]
async fn a_send_in_a_persons_own_voice_carries_their_messenger_account_and_no_other_send_does() {
  let chat = Arc::new(StandInChat::new(ROAD));
  let web = Arc::new(StandInWeb::new());

  web.setting_messenger(7, ROAD, Some(on_node("node-a")));
  web.setting_messenger(ANOTHER, ROAD, Some(on_node("node-b")));

  let roads = roads(&chat, &web);
  let sends = [
    said(Some(7), Some(ChatVoice::HumanAvatar), None),
    said(Some(7), Some(ChatVoice::HumanReader), None),
    said(Some(7), Some(ChatVoice::BotAccount), None),
    said(Some(7), Some(ChatVoice::HumanAvatar), Some("agent-a")),
    said(Some(8), Some(ChatVoice::HumanAvatar), None),
    said(Some(ANOTHER), Some(ChatVoice::HumanAvatar), None),
  ];

  for send in &sends {
    roads.send(ROAD, chat.as_ref(), send).await.unwrap();
  }

  let carried: Vec<Option<ChatMessengerAccount>> =
    chat.sent().into_iter().map(|sent| sent.messenger_account).collect();

  assert_eq!(
    carried,
    [
      Some(on_node("node-a")),
      Some(on_node("node-a")),
      None,
      None,
      None,
      Some(on_node("node-b"))
    ],
    "another account's voice goes through the account it set, as anyone's does"
  );
  // A send for a person who set nothing goes out exactly as it was handed.
  assert_eq!(chat.sent()[4], sends[4]);
}

#[tokio::test]
async fn a_messenger_account_that_cannot_be_read_stops_the_call() {
  let chat = Arc::new(StandInChat::new(ROAD));
  let web = Arc::new(StandInWeb::new());

  web.setting_messenger(9, ROAD, None);

  let refused = roads(&chat, &web)
    .send(ROAD, chat.as_ref(), &said(Some(9), Some(ChatVoice::HumanAvatar), None))
    .await;

  assert!(refused.is_err(), "{refused:?}");
  assert!(chat.sent().is_empty());
}

#[tokio::test]
async fn a_listing_and_a_start_carry_the_persons_own_setting_never_the_one_the_caller_names() {
  let scratch = Scratch::new().await;
  let listing =
    Arc::new(StandInChat::new("road-a").contacting(52, "Contact Two", None).canning(&[
      bmo_chat_client::ChatCapability::ContactList,
      bmo_chat_client::ChatCapability::StartChat,
    ]));
  let front = stood_on(&scratch, 0, vec![listing.clone()]).await;

  front.standing.web.setting_messenger(77, "road-a", Some(on_node("node-a")));

  let (status, page) = get(
    &front,
    "/providers/road-a/contacts?accountId=77&messengerMode=own&messengerHandle=someone-else",
  )
  .await;

  assert_eq!(status.as_u16(), 200, "{page}");
  get(&front, "/providers/road-a/contacts?messengerMode=node&messengerNode=node-z").await;

  let asked: Vec<Option<ChatMessengerAccount>> = listing
    .contacts_asked
    .lock()
    .unwrap()
    .iter()
    .map(|query| query.messenger_account().unwrap())
    .collect();

  assert_eq!(asked, [Some(on_node("node-a")), None]);

  let (status, room) = keyed(
    &front,
    77,
    "POST",
    "/rooms",
    Some(json!({ "provider": "road-a", "contactId": 52, "accountId": 77 })),
  )
  .await;

  assert_eq!(status.as_u16(), 201, "{room}");
  assert_eq!(listing.starts.lock().unwrap()[0].messenger_account, Some(on_node("node-a")));
}

#[tokio::test]
async fn the_sender_a_persons_messenger_account_attaches_as_is_linked_to_them_once_a_span() {
  let chat = Arc::new(StandInChat::new(ROAD).attaching_as(8_000_000_000_042));
  let web = Arc::new(StandInWeb::new());

  web.setting_messenger(7, ROAD, Some(on_node("node-a")));
  web.setting_messenger(ANOTHER, ROAD, Some(on_node("node-b")));

  let roads = roads(&chat, &web);

  roads
    .send(ROAD, chat.as_ref(), &said(Some(7), Some(ChatVoice::HumanAvatar), None))
    .await
    .unwrap();
  tokio::time::timeout(Duration::from_secs(10), web.link_heard.notified())
    .await
    .expect("the link is made");
  // Within the span neither the same person's next call nor one for a person who set none asks again; the
  // second person's account is linked as anyone's is.
  roads
    .send(ROAD, chat.as_ref(), &said(Some(7), Some(ChatVoice::HumanAvatar), None))
    .await
    .unwrap();
  roads
    .send(ROAD, chat.as_ref(), &said(Some(ANOTHER), Some(ChatVoice::HumanAvatar), None))
    .await
    .unwrap();
  roads
    .send(ROAD, chat.as_ref(), &said(Some(8), Some(ChatVoice::HumanAvatar), None))
    .await
    .unwrap();

  while web.linked.lock().unwrap().len() < 2 {
    tokio::time::timeout(Duration::from_secs(10), web.link_heard.notified())
      .await
      .expect("the second link is made");
  }

  assert_eq!(
    *chat.attached_asked.lock().unwrap(),
    [
      AttachedQuery::of(Some(7), &on_node("node-a")),
      AttachedQuery::of(Some(ANOTHER), &on_node("node-b"))
    ]
  );
  assert_eq!(
    *web.linked.lock().unwrap(),
    [("7".to_owned(), 8_000_000_000_042), (ANOTHER.to_string(), 8_000_000_000_042)]
  );
}

// Rooms naming no supervisor, one of account 77's, and one each of accounts 77 and 88.
const NAMING_NONE: i64 = -901;
const NAMING_ONE: i64 = -902;
const NAMING_TWO: i64 = -903;
const ROOMS: [i64; 3] = [NAMING_NONE, NAMING_ONE, NAMING_TWO];
const MEMBER: i64 = 6;
const MEMBERS_SENDER: i64 = 606;

// The service with the rooms above, the owner linked to one account and a member to theirs, both
// having set a messenger account on it.
async fn stood_in_rooms(scratch: &Scratch, chat: StandInChat) -> (Front, Arc<StandInChat>) {
  let chat = ROOMS.iter().fold(chat.holding(&ROOMS), |chat, room| chat.agent_in(*room, 900));

  for voice in [ChatVoice::BotAccount, ChatVoice::HumanReader, ChatVoice::HumanAvatar] {
    chat.moding(voice, ChatModeStanding::Active);
  }

  let chat = Arc::new(chat);
  let front = stood_on(scratch, OWNER, vec![chat.clone()]).await;
  let owned = |name: &str, account: i64| {
    let mut agent = registration(name, name, vec![name], None);

    agent.row.insert("ownerAccount".to_owned(), json!(account));
    agent
  };

  front.standing.agency.registering(vec![owned("agent-b", 77), owned("agent-c", 88)]);

  for (room, agent) in [(NAMING_ONE, "agent-b"), (NAMING_TWO, "agent-b"), (NAMING_TWO, "agent-c")] {
    scratch
      .run(
        r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
        vec![room.into(), agent.into()],
      )
      .await;
  }

  for room in ROOMS {
    scratch
      .run(
        r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
           VALUES ($1, 5, $2, 'someone', 5, 'words', $3)"#,
        vec![room.into(), OWNER.into(), ROAD.into()],
      )
      .await;
  }

  for (sender, account, node) in [(OWNER, ANOTHER, "node-owner"), (MEMBERS_SENDER, MEMBER, "node-member")] {
    front.standing.web.linking(sender, account.to_string());
    front.standing.web.setting_messenger(account, ROAD, Some(on_node(node)));
  }

  (front, chat)
}

// An act of the signed-in person `user` on message 5 of a room, or a sticker of theirs.
async fn acts(front: &Front, user: i64, method: &str, path: &str, body: serde_json::Value) {
  use tower::ServiceExt;

  let request = axum::extract::Request::builder()
    .method(method)
    .uri(path)
    .header("authorization", format!("Bearer {TOKEN}"))
    .header("content-type", "application/json")
    .header("owner-key", user.to_string())
    .header("owner-role", "member")
    .body(axum::body::Body::from(body.to_string()))
    .unwrap();
  let answer = front.routes.clone().oneshot(request).await.unwrap();

  assert!(answer.status().is_success(), "{method} {path}: {}", answer.status());
}

#[tokio::test]
async fn a_persons_words_and_acts_go_out_in_their_own_account_whatever_supervisors_the_room_names() {
  let scratch = Scratch::new().await;
  let (front, chat) =
    stood_in_rooms(&scratch, StandInChat::new(ROAD).canning(&[ChatCapability::Typing])).await;

  for room in ROOMS {
    for (account, node) in [(ANOTHER, "node-owner"), (MEMBER, "node-member")] {
      let before = chat.sent().len();
      let message = format!("/rooms/{room}/messages/5");

      post(
        &front,
        &format!("/rooms/{room}/words"),
        json!({ "account": account, "name": "P", "text": "hi" }),
      )
      .await;
      acts(&front, account, "PUT", &format!("{message}/reactions/mine"), json!({ "emoji": "👍" })).await;
      acts(&front, account, "DELETE", &format!("{message}/reactions/mine"), json!({})).await;
      acts(&front, account, "PUT", &format!("{message}/pin"), json!({ "on": true })).await;
      acts(&front, account, "POST", &format!("/rooms/{room}/stickers"), json!({ "emoji": "👍" })).await;

      if account == ANOTHER {
        // The owner says words as anyone does, and only he said the message, so only he edits it.
        post(
          &front,
          &format!("/rooms/{room}/words"),
          json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": "hi" }),
        )
        .await;
        acts(&front, account, "PATCH", &message, json!({ "text": "new words" })).await;
      }

      let said_by = SaidBy::Account {
        account,
        name: "P".to_owned(),
      };
      let receiver = front.receiver();

      providers::typing(receiver.db(), receiver.roads(), room, &said_by, true).await;

      for carried in [
        Carried::Files {
          files: vec![FileItem {
            name: "notes.txt".to_owned(),
            mime: "text/plain".to_owned(),
            bytes: FileBody::Inline(b"notes".to_vec()),
          }],
          caption: String::new(),
        },
        Carried::Voice {
          audio: FileBody::Inline(b"sound".to_vec()),
          caption: String::new(),
        },
      ] {
        let delivery = Delivery {
          quoted_passage: None,
          chat_id: room,
          message_id: 5,
          reply_to: None,
          said_by: said_by.clone(),
          prefix: None,
          standing: vec![],
          barred: vec![],
          carried,
        };

        providers::deliver(receiver.db(), receiver.roads(), &delivery).await;
      }

      let sent = chat.sent().split_off(before);
      let stickers = sent
        .iter()
        .filter(|held| matches!(held.send, ChatSend::Sticker(ChatSticker::Emoji { .. })))
        .count();

      assert_eq!((sent.len(), stickers), (if account == ANOTHER { 10 } else { 8 }, 1), "{sent:?}");

      for held in sent {
        assert_eq!(
          (held.mode, held.account_id, held.messenger_account.clone()),
          (Some(ChatVoice::HumanReader), Some(account), Some(on_node(node))),
          "room {room}: {held:?}"
        );
      }
    }

    acts(&front, ANOTHER, "DELETE", &format!("/rooms/{room}/messages/5"), json!({})).await;

    let deletion = chat.sent().pop().unwrap();

    assert!(matches!(deletion.send, ChatSend::Delete { .. }), "{deletion:?}");
    assert_eq!(deletion.account_id, Some(ANOTHER));
  }
}

#[tokio::test]
async fn a_members_words_refused_in_their_own_account_stay_refused_and_unread_ones_carry_nowhere() {
  let scratch = Scratch::new().await;
  let (front, chat) = stood_in_rooms(
    &scratch,
    StandInChat::new(ROAD).refusing_in(ChatVoice::HumanReader, &[ChatVerb::Text, ChatVerb::Sticker]),
  )
  .await;
  let words = format!("/rooms/{NAMING_NONE}/words");

  post(&front, &words, json!({ "account": MEMBER, "name": "Mem", "text": "hi" })).await;
  // A sticker is carried in no voice of the service's own either.
  acts(
    &front,
    MEMBER,
    "POST",
    &format!("/rooms/{NAMING_NONE}/stickers"),
    json!({ "emoji": "👍" }),
  )
  .await;
  // The owner's words refused in his own account stay refused, as anyone's do.
  post(
    &front,
    &format!("/rooms/{NAMING_NONE}/words"),
    json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": "his" }),
  )
  .await;
  front.standing.web.setting_messenger(MEMBER, ROAD, None);
  post(&front, &words, json!({ "account": MEMBER, "name": "Mem", "text": "unread" })).await;

  let sent = chat.sent();

  assert!(
    sent.is_empty(),
    "a refusal in the person's own account stays a refusal and the unread ones go nowhere, carried in the service's own voice to nobody: {sent:?}"
  );
}

#[tokio::test]
async fn an_agents_send_in_a_persons_voice_names_its_owner_whatever_supervisors_the_room_names() {
  let scratch = Scratch::new().await;
  let (front, _) = stood_in_rooms(&scratch, StandInChat::new(ROAD)).await;
  let receiver = front.receiver();

  // The agent's words go out in its owner's own account in every room, which takes their avatar switch on.
  for room in ROOMS {
    bmo_receiver::roads::avatar::set(receiver.db(), room, true, 0).await.unwrap();
  }

  for room in ROOMS {
    let mut request = ChatSendRequest::new(room, ChatSend::Typing { on: true });

    voice_of(
      &receiver,
      &Road::Service(ROAD.to_owned()),
      "agent-c",
      room,
      &mut request,
      bmo_receiver::listings::Asked::Send,
    )
    .await
    .unwrap();

    assert_eq!((request.mode, request.account_id), (Some(ChatVoice::HumanAvatar), Some(88)));
  }
}
