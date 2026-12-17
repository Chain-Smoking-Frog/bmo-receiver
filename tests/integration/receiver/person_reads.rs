//! A room read through a person's own messenger account (docs/receiver.md, 「A room read through a person's
//! account」): a line handed over naming the account is kept as that person's in any room of theirs where they set
//! an account on the service, every account alike, and is taken nowhere for one who set none, and
//! what of it is kept is that person's keeping choice; a service is told every account it is to read, and asking of
//! one is answered with the rooms of it it asks read, or refused where it is asked for nothing; and a call read
//! through it reaches the agent of a room added through it.

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use bmo_chat_client::{ChatAccountWay, ChatMessengerAccount};
use bmo_receiver::receiver::handover::routes;
use bmo_receiver::roads::added;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::queue::{Front, get, put, stood_on, stood_waking};
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, OWNERS_ACCOUNT, SENDER, StandInChat, registration,
};
use bmo_chat_client::{ChatModeStanding, ChatVoice};
use receiver_ports::web::UserNode;

/// The chat service these tests stand on.
const ROAD: &str = "road-a";
/// The bearer the protocol's receiving-side routes take here.
const CHAT_TOKEN: &str = "the-chat-token";
/// Another account, read as anyone's is.
const ANOTHER: i64 = 1;
/// A person who set their account on the service, and one who set none.
const PERSON: i64 = 7;
const BLANK: i64 = 8;
/// A one-to-one of the person's own account, with their friend on the other side.
const DIRECT: i64 = -700;
/// A group room the receiver holds nothing of.
const GROUP: i64 = -701;
/// The friend's number in the service's people space.
const FRIEND: i64 = 88;

fn on_node(node: &str) -> ChatMessengerAccount {
  ChatMessengerAccount {
    mode: ChatAccountWay::Node,
    handle: None,
    node: Some(node.to_owned()),
  }
}

// A service that hands rooms over, a person who set their account on it, and another account that set one too.
async fn front(scratch: &Scratch) -> Front {
  let road = Arc::new(StandInChat::new(ROAD));
  let front = stood_on(scratch, OWNER, vec![road]).await;

  front.standing.web.setting_messenger(PERSON, ROAD, Some(on_node("node-a")));
  front.standing.web.setting_messenger(ANOTHER, ROAD, Some(on_node("node-b")));
  front
}

// A line handed over, optionally naming the person's account it was read through: the route's status.
async fn handed(front: &Front, room: i64, message: i64, account: Option<i64>, body: Value) -> u16 {
  let chat = routes(front.standing.receiver.clone(), CHAT_TOKEN);
  let query = account.map_or(String::new(), |account| format!("?accountId={account}"));
  let put = Request::put(format!("/chat/rooms/{room}/messages/{message}{query}"))
    .header("authorization", format!("Bearer {CHAT_TOKEN}"))
    .header("content-type", "application/json")
    .body(Body::from(body.to_string()))
    .unwrap();
  let answer = chat.oneshot(put).await.unwrap();
  let status = answer.status().as_u16();
  let body: Value =
    serde_json::from_slice(&to_bytes(answer.into_body(), usize::MAX).await.unwrap()).unwrap_or(Value::Null);

  assert!(status == 200 || status == 201, "the hand-over was refused: {status} {body}");

  status
}

// What a person's service hands over for a room: its words, and what it knows of the room.
fn line(text: &str, private_to: Option<i64>) -> Value {
  json!({
    "origin": "live",
    "senderId": FRIEND,
    "senderName": "A friend",
    "sentAt": 1_760_000_000_000_i64,
    "text": text,
    "replyToMessageId": null,
    "via": ROAD,
    "album": null,
    "mode": "human-reader",
    "context": {},
    "room": { "identity": PERSON, "privateTo": private_to },
  })
}

// How many messages of a room the receiver keeps, and whose account heard them.
async fn kept(scratch: &Scratch, room: i64) -> Vec<Option<i64>> {
  scratch
    .texts(&format!(
      r#"SELECT COALESCE("reader_account"::text, 'none') FROM "messages" WHERE "chat_id" = {room} ORDER BY "message_id""#
    ))
    .await
    .iter()
    .map(|kept| if kept == "none" { None } else { kept.parse().ok() })
    .collect()
}

// What the receiver answers a service that asks whether it is to read one account: its status and, where it is
// asked to, the account.
async fn asked(front: &Front, account: i64) -> (u16, Value) {
  asked_on(front, account, ROAD).await
}

// What the receiver answers the service `via` that asks of one account.
async fn asked_on(front: &Front, account: i64, via: &str) -> (u16, Value) {
  let chat = routes(front.standing.receiver.clone(), CHAT_TOKEN);
  let asked = Request::get(format!("/chat/accounts/{account}?via={via}"))
    .header("authorization", format!("Bearer {CHAT_TOKEN}"))
    .body(Body::empty())
    .unwrap();
  let answer = chat.oneshot(asked).await.unwrap();
  let status = answer.status().as_u16();
  let body: Value =
    serde_json::from_slice(&to_bytes(answer.into_body(), usize::MAX).await.unwrap()).unwrap_or(Value::Null);

  assert!(status == 200 || status == 404, "the question was answered oddly: {status} {body}");

  (status, body)
}

#[tokio::test]
async fn a_line_read_through_a_persons_account_is_kept_as_theirs_in_a_one_to_one_of_theirs() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  let status = handed(&front, DIRECT, 1, Some(PERSON), line("hello from a friend", Some(FRIEND))).await;

  assert_eq!(status, 201, "a room nothing is held of is new");
  assert_eq!(kept(&scratch, DIRECT).await, vec![Some(PERSON)]);
  assert!(
    front.standing.taken.handed().is_empty(),
    "a room nobody added answers no one: {:?}",
    front.standing.taken.handed()
  );

  // A second line of the same room is taken on the strength of the first, whatever the room says of itself.
  let again = handed(&front, DIRECT, 2, Some(PERSON), line("and another", None)).await;

  assert_eq!(again, 201);
  assert_eq!(kept(&scratch, DIRECT).await, vec![Some(PERSON), Some(PERSON)]);
}

#[tokio::test]
async fn a_line_read_through_an_account_set_on_the_service_is_taken_in_any_room_and_none_set_takes_nothing()
{
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  let status = handed(&front, GROUP, 1, Some(PERSON), line("a group the person is in", None)).await;

  assert_eq!(status, 201, "a group of the person's account is read as their one-to-ones are");
  assert_eq!(kept(&scratch, GROUP).await, vec![Some(PERSON)]);
  assert!(
    front.standing.taken.handed().is_empty(),
    "a room nobody added answers no one: {:?}",
    front.standing.taken.handed()
  );

  // A person who set no account on the service is read nowhere, one-to-one included. The web unit is simply
  // asked and answers nothing.
  let blank = handed(&front, -702, 1, Some(BLANK), line("my own chat", Some(FRIEND))).await;

  assert_eq!(blank, 200, "the account was never set, so nothing is taken");
  assert_eq!(kept(&scratch, -702).await, Vec::new());

  // Another account is read the same one way as anyone's.
  let owner = handed(&front, -703, 1, Some(ANOTHER), line("his own chat", Some(FRIEND))).await;

  assert_eq!(owner, 201);
  assert_eq!(kept(&scratch, -703).await, vec![Some(ANOTHER)]);
}

#[tokio::test]
async fn a_persons_own_keeping_choice_rules_the_rooms_their_account_reads() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  let (status, _) =
    put(&front, &format!("/providers/{ROAD}/keeping?account={PERSON}"), json!({ "keep": false })).await;
  assert_eq!(status, 200);
  assert_eq!(
    get(&front, &format!("/providers/{ROAD}/keeping?account={PERSON}")).await.1,
    json!({ "keep": false })
  );
  assert_eq!(
    get(&front, &format!("/providers/{ROAD}/keeping?account={ANOTHER}")).await.1,
    json!({ "keep": true }),
    "a person with no choice of their own follows the service's"
  );
  assert_eq!(get(&front, &format!("/providers/{ROAD}/keeping")).await.1, json!({ "keep": true }));

  let status = handed(&front, GROUP, 1, Some(PERSON), line("not to be kept", None)).await;

  assert_eq!(status, 200, "the person chose not to keep the rooms their account reads");
  assert_eq!(kept(&scratch, GROUP).await, Vec::new());

  let status = handed(&front, -705, 1, Some(ANOTHER), line("kept as he chose nothing", None)).await;

  assert_eq!(status, 201, "another person's choice moves nothing of theirs");
  assert_eq!(kept(&scratch, -705).await, vec![Some(ANOTHER)]);
}

#[tokio::test]
async fn a_service_is_told_every_account_it_is_to_read() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;
  // Someone the web unit holds who set nothing on the service is no account to read.
  front.standing.web.setting_messenger(BLANK, "road-b", Some(on_node("node-c")));
  let chat = routes(front.standing.receiver.clone(), CHAT_TOKEN);
  let listed = |query: &str| {
    Request::get(format!("/chat/accounts?via={ROAD}{query}"))
      .header("authorization", format!("Bearer {CHAT_TOKEN}"))
      .body(Body::empty())
      .unwrap()
  };
  let read = |answer: axum::response::Response| async move {
    let status = answer.status().as_u16();
    let body: Value =
      serde_json::from_slice(&to_bytes(answer.into_body(), usize::MAX).await.unwrap()).unwrap();
    let accounts: Vec<(i64, String)> = body["items"]
      .as_array()
      .unwrap()
      .iter()
      .map(|account| {
        (
          account["accountId"].as_i64().unwrap(),
          account["node"].as_str().unwrap_or_default().to_owned(),
        )
      })
      .collect();

    (status, accounts, body["more"].clone())
  };

  assert_eq!(
    read(chat.clone().oneshot(listed("")).await.unwrap()).await,
    (200, vec![(ANOTHER, "node-b".to_owned()), (PERSON, "node-a".to_owned())], json!(false)),
    "everyone who set an account on the service, on the node each chose, every account alike"
  );
  assert_eq!(
    read(chat.clone().oneshot(listed("&limit=1")).await.unwrap()).await,
    (200, vec![(ANOTHER, "node-b".to_owned())], json!(true))
  );
  assert_eq!(
    read(chat.oneshot(listed(&format!("&after={ANOTHER}"))).await.unwrap()).await,
    (200, vec![(PERSON, "node-a".to_owned())], json!(false))
  );
}

#[tokio::test]
async fn a_line_handed_with_no_account_is_kept_as_the_services_own() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  let status = handed(&front, -704, 1, None, line("a room of the service's own", None)).await;

  assert_eq!(status, 201);
  assert_eq!(kept(&scratch, -704).await, vec![None]);
}

#[tokio::test]
async fn an_account_a_service_asks_to_read_is_answered_with_the_rooms_of_it() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  assert_eq!(
    asked(&front, PERSON).await,
    (200, json!({ "accountId": PERSON, "mode": "node", "node": "node-a" })),
    "an account a person set is the asking for their own chats, with no room of it read yet"
  );

  handed(&front, DIRECT, 1, Some(PERSON), line("hello from a friend", Some(FRIEND))).await;

  assert_eq!(
    asked(&front, PERSON).await,
    (
      200,
      json!({
        "accountId": PERSON,
        "mode": "node",
        "node": "node-a",
        "rooms": [{
          "id": DIRECT,
          "listened": false,
          "read": false,
          "oldestMessageId": 1,
          "oldestSentAt": 1_760_000_000_000_i64
        }]
      })
    ),
    "the rooms of an account are the rooms of it the receiver holds words of, a one-to-one read whole as it is"
  );

  // Nothing is asked of an account that set none, nor of an account the receiver has never heard of.
  assert_eq!(
    asked(&front, BLANK).await.0,
    404,
    "the person who set no account is not asked to be read"
  );
  assert_eq!(asked(&front, 9_999).await.0, 404, "no one stands behind the number");

  // Another account is asked of as anyone's is.
  assert_eq!(
    asked(&front, ANOTHER).await,
    (200, json!({ "accountId": ANOTHER, "mode": "node", "node": "node-b" }))
  );
}

#[tokio::test]
async fn a_service_read_on_a_node_that_no_chat_service_is_answered_with_the_node_its_person_chose() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  front.standing.web.setting_messenger(PERSON, "desk-app", Some(on_node("node-c")));
  // The person's account reads and was added rooms on a chat service, none of which the other service reads.
  handed(&front, DIRECT, 1, Some(PERSON), line("hello from a friend", Some(FRIEND))).await;
  added::add(scratch.db(), -710, ROAD, None, Some(PERSON), PERSON).await.unwrap();

  assert_eq!(
    asked_on(&front, PERSON, "desk-app").await,
    (200, json!({ "accountId": PERSON, "mode": "node", "node": "node-c" })),
    "a service the receiver lists no road for is answered with the node set for it, not the one set on a chat service"
  );
  assert_eq!(
    asked_on(&front, BLANK, "desk-app").await.0,
    404,
    "a person who chose no node for it is asked of nothing, so its reader falls back on its own"
  );
}

#[tokio::test]
async fn a_room_read_through_a_persons_account_says_so_on_the_message() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  handed(&front, DIRECT, 1, Some(PERSON), line("hello from a friend", Some(FRIEND))).await;

  let (_, messages) = get(&front, &format!("/rooms/{DIRECT}/messages")).await;

  assert_eq!(
    messages["items"][0]["readerAccount"].as_i64(),
    Some(PERSON),
    "the archive says whose account heard the line: {messages}"
  );
  assert_eq!(messages["items"][0]["via"].as_str(), Some(ROAD));
}

#[tokio::test]
async fn an_added_room_is_told_with_the_account_it_was_added_through_alone() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;
  let rooms = |answer: &Value| -> Vec<(i64, bool)> {
    answer["rooms"]
      .as_array()
      .map(|rooms| {
        rooms
          .iter()
          .map(|room| (room["id"].as_i64().unwrap(), room["read"].as_bool().unwrap()))
          .collect()
      })
      .unwrap_or_default()
  };

  added::add(scratch.db(), -710, ROAD, None, Some(PERSON), PERSON).await.unwrap();
  // A room recorded with no account is given, once at start, the account linked to the deployment's own sender.
  added::add(scratch.db(), -711, ROAD, None, None, OWNERS_ACCOUNT).await.unwrap();

  assert_eq!(rooms(&asked(&front, ANOTHER).await.1), vec![], "a room no account added is nobody's");
  assert_eq!(
    bmo_receiver::receiver::readers::unrecorded_rooms_filled(&front.standing.receiver).await,
    Ok(1)
  );
  assert_eq!(rooms(&asked(&front, PERSON).await.1), vec![(-710, true)]);
  assert_eq!(rooms(&asked(&front, OWNERS_ACCOUNT).await.1), vec![(-711, true)]);
}

// What the receiver answers a service that asks for a person's own PC: its status and, where it holds one, the node.
async fn own(front: &Front, account: i64) -> (u16, Value) {
  let chat = routes(front.standing.receiver.clone(), CHAT_TOKEN);
  let asked = Request::get(format!("/chat/accounts/{account}/own-node?via={ROAD}"))
    .header("authorization", format!("Bearer {CHAT_TOKEN}"))
    .body(Body::empty())
    .unwrap();
  let answer = chat.oneshot(asked).await.unwrap();
  let status = answer.status().as_u16();
  let body: Value =
    serde_json::from_slice(&to_bytes(answer.into_body(), usize::MAX).await.unwrap()).unwrap_or(Value::Null);

  (status, body)
}

// A person who set no account on a service is placed on their own PC for its look on their own sign-in alone: the
// machine their account is bound to; one who set an account there is placed as they set it, and one bound to no
// machine is placed nowhere (docs/receiver.md, 「A person's messenger account」).
#[tokio::test]
async fn a_person_who_set_no_account_is_placed_on_their_own_pc_for_their_own_sign_in_alone() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  front.standing.web.nodes.lock().unwrap().insert(
    BLANK.to_string(),
    UserNode {
      agent: Some("desk-c".to_owned()),
      attached: true,
      left: false,
    },
  );
  front.standing.web.nodes.lock().unwrap().insert(
    PERSON.to_string(),
    UserNode {
      agent: Some("desk-d".to_owned()),
      attached: true,
      left: false,
    },
  );

  let (status, placed) = own(&front, BLANK).await;

  assert_eq!(
    (status, placed["accountId"].as_i64(), placed["node"].as_str()),
    (200, Some(BLANK), Some("desk-c"))
  );
  assert_eq!(own(&front, PERSON).await.0, 404, "a person who set an account is placed as they set it");
  assert_eq!(own(&front, 9).await.0, 404, "a person bound to no machine is placed nowhere");
}

// Another bot's album of ten pictures, read through an account and handed over at once, every picture under one
// sender and one second, is kept whole: one row a picture, none merged into another by its sender and its second.
#[tokio::test]
async fn an_album_read_through_an_account_in_one_second_is_kept_one_row_a_picture() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;
  let picture = |message: i64| {
    let mut body = line("[Photo]", None);

    body["senderName"] = json!("Another bot");
    body["album"] = json!(500);
    body["files"] =
      json!([{ "id": message.to_string(), "name": "photo.jpg", "mime": "image/jpeg", "bytes": "aGk=" }]);
    body
  };

  futures_util::future::join_all((500..510).map(|message| {
    let front = &front;
    async move { handed(front, GROUP, message, Some(ANOTHER), picture(message)).await }
  }))
  .await;

  assert_eq!(kept(&scratch, GROUP).await, vec![Some(ANOTHER); 10]);
}

#[tokio::test]
async fn a_friends_call_read_through_a_persons_account_opens_a_round_in_a_room_added_through_it() {
  let scratch = Scratch::new().await;
  // A guild channel the person's account alone reads: the service answers it in the person's own voices.
  let road = Arc::new(
    StandInChat::new(ROAD)
      .holding(&[GROUP])
      .room_moding(GROUP, &[ChatVoice::HumanReader, ChatVoice::HumanAvatar]),
  );

  road.moding(ChatVoice::HumanReader, ChatModeStanding::Active);
  road.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);

  let front = stood_waking(&scratch, vec![road]).await;

  front.standing.web.setting_messenger(PERSON, ROAD, Some(on_node("node-a")));
  front
    .standing
    .agency
    .registering(vec![registration(AGENT, SENDER, vec![ADDRESS], None)]);
  bmo_receiver::receiver::rows::allow_chat(scratch.db(), GROUP).await.unwrap();
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
      vec![GROUP.into(), AGENT.into()],
    )
    .await;
  added::add(scratch.db(), GROUP, ROAD, None, Some(PERSON), PERSON).await.unwrap();
  // The agent answers there in the person's own account, which takes the room's avatar switch on.
  bmo_receiver::roads::avatar::set(scratch.db(), GROUP, true, 0).await.unwrap();

  handed(&front, GROUP, 1, Some(PERSON), line(&format!("{ADDRESS}, are you there?"), None)).await;

  let woken: Vec<(i64, String)> = front
    .standing
    .taken
    .handed()
    .into_iter()
    .map(|handed| (handed.chat_id, handed.agent))
    .collect();

  assert_eq!(
    woken,
    vec![(GROUP, AGENT.to_owned())],
    "the friend's call read through the person's account reaches the room's agent"
  );
  assert_eq!(
    asked(&front, PERSON).await.1["rooms"][0]["read"],
    json!(true),
    "the room is the one the service is told to read whole"
  );
}
