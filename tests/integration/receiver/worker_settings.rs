//! A room as the deployment reads it, where `bmo-receiver` serves the routes bmo-job and the console's owner
//! reach (`docs/api.md`, 「Rooms」 and 「Messages」): a room, its
//! answerers, its messages and its line walked by a cursor the reader holds. Each test stands on a scratch
//! archive of its own.

use std::sync::Arc;

use axum::http::StatusCode;
use bmo_receiver::receiver::rows;
use serde_json::{Value, json};

use crate::integration::common::Scratch;
use crate::integration::common::queue::{get, stood, stood_on};
use crate::integration::common::units::{AGENT, OWNER, OWNERS_ACCOUNT, StandInChat, registration};

#[tokio::test]
async fn a_room_reads_as_the_deployment_sees_it() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  scratch.message(7, 1, OWNER).await;

  assert_eq!(
    get(&front, "/rooms/7").await,
    (
      StatusCode::OK,
      json!({
        "id": 7,
        "title": null,
        "messageCount": 1,
        "lastMessageAt": 1_000,
        "pinned": false,
        "senders": [OWNER],
        "supervisors": [],
        "registered": true,
        "listened": false,
        "workRoom": 7,
        "added": false,
        "privateOf": null,
        "sealed": false,
        "personAndSupervisor": false,
        "ownProgram": false,
        "listed": true,
        "avatarMode": false,
        "federated": false,
        "holder": null,
        "brief": null,
        "programRoom": null,
        "pair": null,
      })
    ),
  );
  assert_eq!(
    get(&front, "/rooms/987654").await,
    (
      StatusCode::OK,
      json!({
        "id": 987654,
        "title": null,
        "messageCount": 0,
        "lastMessageAt": null,
        "pinned": false,
        "senders": [],
        "supervisors": [],
        "registered": false,
        "listened": false,
        "workRoom": null,
        "added": false,
        "privateOf": null,
        "sealed": false,
        "personAndSupervisor": false,
        "ownProgram": false,
        "listed": true,
        "avatarMode": false,
        "federated": false,
        "holder": null,
        "brief": null,
        "programRoom": null,
        "pair": null,
      })
    ),
  );
}

#[tokio::test]
async fn a_room_names_each_of_its_senders_once_and_nobody_elses() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  scratch.message(7, 1, OWNER).await;
  scratch.message(7, 2, -5).await;
  scratch.message(7, 3, -5).await;
  scratch.message(7, 4, 900).await;
  scratch.message(7, 5, 900).await;
  scratch.message(8, 6, 901).await;
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_name", "sent_at", "text", "via")
         VALUES (7, 7, 'Someone', 7000, 'words', 'telegram')"#,
      vec![],
    )
    .await;

  let (_, room) = get(&front, "/rooms/7").await;
  let mut senders: Vec<i64> = room["senders"]
    .as_array()
    .unwrap()
    .iter()
    .map(|sender| sender.as_i64().unwrap())
    .collect();
  senders.sort_unstable();
  let mut expected = vec![-5, 900, OWNER];
  expected.sort_unstable();

  assert_eq!(senders, expected);
}

#[tokio::test]
async fn a_room_is_listened_while_the_owner_allows_it_and_his_private_room_always_is() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;
  let listened = |rooms: Value| -> Vec<(i64, bool)> {
    let mut marks: Vec<(i64, bool)> = rooms["items"]
      .as_array()
      .unwrap()
      .iter()
      .map(|room| (room["id"].as_i64().unwrap(), room["listened"].as_bool().unwrap()))
      .collect();
    marks.sort();
    marks
  };

  for room in [7, 8, OWNER] {
    scratch.message(room, 1, OWNER).await;
  }
  rows::allow_chat(scratch.db(), 7).await.unwrap();

  let mut expected = vec![(7, true), (8, false), (OWNER, true)];
  expected.sort();
  assert_eq!(listened(get(&front, "/rooms").await.1), expected);
  assert_eq!(get(&front, "/rooms/7").await.1["listened"], true);
  assert_eq!(get(&front, &format!("/rooms/{OWNER}")).await.1["listened"], true);

  rows::deny_chat(scratch.db(), 7).await.unwrap();

  assert_eq!(get(&front, "/rooms/7").await.1["listened"], false);
}

#[tokio::test]
async fn a_rooms_answerers_are_read_as_the_wake_judges_them() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  front
    .standing
    .agency
    .registering([registration(AGENT, "Agent A", ["a"].to_vec(), None)].to_vec());
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES (7, 'agent-a')"#,
      vec![],
    )
    .await;

  assert_eq!(
    get(&front, "/rooms/7/answerers").await,
    (
      StatusCode::OK,
      json!({
        "default": AGENT,
        "voice": AGENT,
        "items": [{
          "agentName": AGENT,
          "defaultAnswerer": true,
          "named": true,
          "byAccount": false,
          "on": true,
          "voice": "record",
          "voiceless": null,
          "ownProgram": false,
        }],
        "more": false,
        "ownerVoice": null,
      }),
    ),
  );
}

#[tokio::test]
async fn a_message_said_in_a_room_is_read_back_whole() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  scratch.message(7, 11, OWNER).await;

  assert_eq!(
    get(&front, "/rooms/7/messages/11").await,
    (
      StatusCode::OK,
      json!({
        "id": 11,
        "room": 7,
        "senderId": OWNER,
        "senderName": "someone",
        "sentAt": 1_000,
        "text": "words",
        "imagePath": null,
        "pictures": [],
        "albumPictures": null,
        "transcript": null,
        "voiceSeconds": null,
        "voiceState": null,
        "fileState": null,
        "replyToMessageId": null,
        "quotedPassage": null,
        "answerSeconds": null,
        "round": null,
        "album": null,
        "via": null,
        "readerAccount": null,
        "readCount": null,
        "agentName": null,
        "voice": null,
        "kind": null,
        "line": null,
        "place": null,
        "editedAt": null,
        "deletedAt": null,
        "pinnedAt": null,
        "undelivered": [],
        "reactions": [],
        "forwardedFrom": null,
        "heardSpeaker": null,
        "heardUnknown": null,
        "sounds": null,
        "situation": null,
        "files": [],
      })
    ),
  );
  assert_eq!(get(&front, "/rooms/7/messages/12").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_console_reads_its_rooms_each_with_its_name_and_counts() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  scratch.message(7, 1, OWNER).await;
  scratch.message(7, 2, OWNER).await;
  scratch.message(8, 3, OWNER).await;
  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (7, 'The room')"#, vec![])
    .await;
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('console_pinned_rooms', '[8]')"#,
      vec![],
    )
    .await;

  let (_, listed) = get(&front, "/rooms").await;

  assert_eq!(
    listed["items"]
      .as_array()
      .unwrap()
      .iter()
      .map(|room| room["id"].as_i64().unwrap())
      .collect::<Vec<i64>>(),
    [8, 7],
  );
  assert_eq!(
    listed["items"]
      .as_array()
      .unwrap()
      .iter()
      .map(|room| room["pinned"].as_bool().unwrap())
      .collect::<Vec<bool>>(),
    [true, false],
  );
  assert_eq!(
    listed["items"]
      .as_array()
      .unwrap()
      .iter()
      .map(|room| room["messageCount"].as_i64().unwrap())
      .collect::<Vec<i64>>(),
    [1, 2],
  );
  assert_eq!(get(&front, "/rooms/7/title").await, (StatusCode::OK, json!({ "title": "The room" })),);
}

#[tokio::test]
async fn two_messages_sent_in_one_second_keep_the_order_they_were_sent_in() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  // The later message is written first, so the row order alone would put it before the earlier one.
  for (message, sent) in [(1, 1_760_000_000_500_i64), (2, 1_760_000_000_100_i64)] {
    scratch
      .run(
        r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text")
           VALUES (7, $1, $3, 'someone', $2, 'words')"#,
        vec![message.into(), sent.into(), OWNER.into()],
      )
      .await;
  }

  let (_, page) = get(&front, "/rooms/7/messages?limit=10").await;

  assert_eq!(
    page["items"]
      .as_array()
      .unwrap()
      .iter()
      .map(|page| page["id"].as_i64().unwrap())
      .collect::<Vec<i64>>(),
    [2, 1],
    "the room's line follows the moment each was sent, to the millisecond",
  );
}

#[tokio::test]
async fn a_page_of_a_room_walks_the_line_by_the_cursor_the_reader_holds() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  for (message, sent) in [(1, 1_000), (2, 2_000), (3, 3_000)].to_vec() {
    scratch
      .run(
        r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text")
           VALUES (7, $1, $3, 'someone', $2, 'words')"#,
        vec![message.into(), sent.into(), OWNER.into()],
      )
      .await;
  }

  let (_, whole) = get(&front, "/rooms/7/messages?limit=2").await;

  assert_eq!(
    whole["items"]
      .as_array()
      .unwrap()
      .iter()
      .map(|page| page["id"].as_i64().unwrap())
      .collect::<Vec<i64>>(),
    [2, 3],
  );
  assert!(whole["more"].as_bool().unwrap());

  let (_, older) = get(&front, "/rooms/7/messages?before=3&limit=2").await;

  assert_eq!(
    older["items"]
      .as_array()
      .unwrap()
      .iter()
      .map(|page| page["id"].as_i64().unwrap())
      .collect::<Vec<i64>>(),
    [1, 2],
  );
  assert!(!older["more"].as_bool().unwrap());

  let (_, past) = get(&front, "/rooms/7/messages?after=1&limit=2").await;

  assert_eq!(
    past["items"]
      .as_array()
      .unwrap()
      .iter()
      .map(|page| page["id"].as_i64().unwrap())
      .collect::<Vec<i64>>(),
    [2, 3],
  );
  assert!(!past["more"].as_bool().unwrap());

  assert_eq!(
    get(&front, "/rooms/7/day-start?from=2000").await,
    (StatusCode::OK, json!({ "messageId": 2 })),
  );
  let (status, one) = get(&front, "/rooms/7/messages/3").await;

  assert_eq!(status, StatusCode::OK);
  assert_eq!(one["id"], 3);
  assert_eq!(one["sentAt"], 3_000);
  assert_eq!(one["text"], "words");
}

#[tokio::test]
async fn a_text_query_finds_the_rooms_messages_that_carry_it_newest_page_first() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  // The Korean words stand in a fixture: the first message's, the fourth's and the text searched for.
  let korean =
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/search-korean.txt"))
      .unwrap();
  let korean: Vec<&str> = korean.lines().collect();
  let (first_words, fourth_words, searched) = (korean[0], korean[1], korean[2]);

  for (message, text) in [
    (1, first_words),
    (2, "something else"),
    (3, "The Meeting moved"),
    (4, fourth_words),
    (5, "50% off"),
  ] {
    scratch
      .run(
        r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text")
           VALUES (7, $1, $2, 'someone', $3, $4)"#,
        vec![message.into(), OWNER.into(), (1_000 + message).into(), text.into()],
      )
      .await;
  }

  let ids = |page: &serde_json::Value| -> Vec<i64> {
    page["items"]
      .as_array()
      .unwrap()
      .iter()
      .filter_map(|item| item["id"].as_i64())
      .collect()
  };
  let (_, korean) = get(&front, &format!("/rooms/7/messages?q={}&limit=10", urlencode(searched))).await;
  let (_, english) = get(&front, "/rooms/7/messages?q=meeting&limit=10").await;
  let (_, literal) = get(&front, &format!("/rooms/7/messages?q={}&limit=10", urlencode("%"))).await;
  let (_, first) = get(&front, &format!("/rooms/7/messages?q={}&limit=1", urlencode(searched))).await;
  let (_, older) =
    get(&front, &format!("/rooms/7/messages?q={}&limit=1&before=4", urlencode(searched))).await;

  assert_eq!(ids(&korean), [1, 4], "the words that carry the text, oldest first in the page");
  assert_eq!(ids(&english), [3], "case set aside");
  assert_eq!(ids(&literal), [5], "the text read as given, no pattern");
  assert_eq!((ids(&first), first["more"].as_bool()), (vec![4], Some(true)), "the newest page first");
  assert_eq!(ids(&older), [1], "walked by before");
}

fn urlencode(text: &str) -> String {
  text.bytes().map(|byte| format!("%{byte:02X}")).collect()
}

// The ids of a page's messages, in its order.
fn ids(page: &Value) -> Vec<i64> {
  page["items"]
    .as_array()
    .unwrap()
    .iter()
    .map(|message| message["id"].as_i64().unwrap())
    .collect()
}

// "`by=agent` holds the messages whose `agentName` names an agent, whatever name they stand under, and `by=person`
// those whose `agentName` is null", in a console record room whose messages are numbered below zero.
#[tokio::test]
async fn a_page_tells_an_agents_messages_from_a_persons_by_the_record_not_the_name_they_stand_under() {
  const ROOM: i64 = -900;
  const SUPERVISOR: &str = "bench-subject-a";
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  // The supervisor's label is not its name, and its words stand under the label.
  front
    .standing
    .agency
    .registering(vec![registration(SUPERVISOR, "Bench subject", vec![], None)]);

  for (message, sender, name, agent, sent) in [
    (-1_i64, Some(OWNER), "someone", None, 1_000_i64),
    (-2, None, "Bench subject", Some(SUPERVISOR), 2_000),
    (-3, Some(OWNER), "someone", None, 3_000),
  ] {
    scratch
      .run(
        r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "agent_name")
           VALUES ($1, $2, $3, $4, $5, 'words', $6)"#,
        vec![ROOM.into(), message.into(), sender.into(), name.into(), sent.into(), agent.into()],
      )
      .await;
  }

  for (by, expected) in [("agent", vec![-2]), ("person", vec![-1, -3]), ("any", vec![-1, -2, -3])] {
    let (status, page) = get(&front, &format!("/rooms/{ROOM}/messages?by={by}&limit=10")).await;

    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(ids(&page), expected, "by={by}: {page}");
  }

  let (_, both) = get(&front, &format!("/rooms/{ROOM}/messages?limit=10")).await;

  assert_eq!(ids(&both), [-1, -2, -3], "with no `by` the page holds both");
}

#[tokio::test]
async fn the_owner_is_answered_as_the_sender_every_road_knows_him_by() {
  let scratch = Scratch::new().await;
  let front = stood_on(&scratch, OWNER, vec![Arc::new(StandInChat::new("road-a").owners(OWNER))]).await;

  let web = front.standing.web.clone();
  let alone = (StatusCode::OK, json!({ "sender": OWNER, "senders": [OWNER] }));

  assert_eq!(get(&front, "/owner").await, alone);

  web.linking(7, OWNERS_ACCOUNT.to_string());

  assert_eq!(
    get(&front, "/owner").await,
    (StatusCode::OK, json!({ "sender": OWNER, "senders": [OWNER, 7] })),
  );

  web.linking_nothing();

  assert_eq!(
    get(&front, "/owner").await,
    alone,
    "a web unit that cannot say leaves his own number alone"
  );
}

#[tokio::test]
async fn a_persons_private_room_is_found_the_same_way_for_the_owner_and_anyone_else() {
  let scratch = Scratch::new().await;
  let road = StandInChat::new("road-a").owners(OWNER).privating(-500, 5_005);
  let front = stood_on(&scratch, OWNER, vec![Arc::new(road)]).await;
  let web = front.standing.web.clone();

  web.linking(OWNER, OWNERS_ACCOUNT.to_string());
  web.linking(5_005, "55".to_owned());

  assert_eq!(
    get(&front, &format!("/accounts/{OWNERS_ACCOUNT}/private-room")).await,
    (StatusCode::OK, json!({ "account": OWNERS_ACCOUNT, "room": OWNER })),
  );
  assert_eq!(
    get(&front, &format!("/senders/{OWNER}/private-room")).await,
    (StatusCode::OK, json!({ "account": OWNERS_ACCOUNT, "room": OWNER })),
  );

  // Anyone else's is the one-to-one a service answers for one of the account's senders.
  assert_eq!(
    get(&front, "/senders/5005/private-room").await,
    (StatusCode::OK, json!({ "account": 55, "room": -500 })),
  );

  // A person no service reaches one to one has no private room, and nothing stands in for it.
  web.linking(7_007, "77".to_owned());

  let (status, refusal) = get(&front, "/accounts/77/private-room").await;
  assert_eq!(
    (status, refusal["code"].clone()),
    (StatusCode::NOT_FOUND, json!("private-room-missing"))
  );

  let (status, refusal) = get(&front, "/senders/7007/private-room").await;
  assert_eq!(
    (status, refusal["code"].clone()),
    (StatusCode::NOT_FOUND, json!("private-room-missing"))
  );

  // A sender linked to no account has none either.
  let (status, refusal) = get(&front, "/senders/8008/private-room").await;
  assert_eq!(
    (status, refusal["code"].clone()),
    (StatusCode::NOT_FOUND, json!("private-room-missing"))
  );
}

// "No sender is the administrator's in particular": his sender linked to no account has no private room, as anyone's,
// though a room stands up on the record for him.
#[tokio::test]
async fn the_owners_sender_linked_to_no_account_has_no_private_room_as_anyones() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  front.standing.web.unlinking(OWNER);
  bmo_receiver::store::settings::set(scratch.db(), bmo_receiver::owner_room::MADE, "-900")
    .await
    .unwrap();

  for sender in [OWNER, 8008] {
    let (status, refusal) = get(&front, &format!("/senders/{sender}/private-room")).await;

    assert_eq!(
      (status, refusal["code"].clone()),
      (StatusCode::NOT_FOUND, json!("private-room-missing")),
      "{sender}"
    );
  }
}
