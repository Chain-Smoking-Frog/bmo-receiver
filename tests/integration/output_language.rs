//! The message language a supervisor's setting holds its written words to: read for each send, refusing words
//! in another language before they reach the room.

use room_calls::sends::{Act, PhotoInput, Picture, SayInput};
use serde_json::{Value, json};

use crate::integration::common::helpers::timings;
use crate::integration::common::session::StandInSession;
use crate::integration::common::units::{ADDRESS, AGENT, registration};
use crate::integration::room_round::{ANSWER, FIRST, Round, SESSION};

fn words(key: &str) -> String {
  let fixture: Value = serde_json::from_str(include_str!("../fixtures/output-language.json")).unwrap();

  fixture["round"][key].as_str().unwrap().to_owned()
}

fn held_to(round: &Round, language: Option<&str>) {
  let mut agent = registration(AGENT, "Agent A", vec![ADDRESS], None);

  agent.row.insert("messageLanguage".to_owned(), json!(language));
  round.standing.agency.registering(vec![agent]);
}

fn say(text: &str, as_is: &[&str]) -> Act {
  Act::Say(SayInput {
    chat: None,
    via: None,
    text: text.to_owned(),
    reply: false,
    reply_to: None,
    as_is: as_is.iter().map(|phrase| (*phrase).to_owned()).collect(),
  })
}

fn refusal(answer: &Value) -> &str {
  answer["refusal"].as_str().unwrap_or_default()
}

// A round at work in the owner's room.
async fn working() -> Round {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  round.hear(1, FIRST).await;
  crate::integration::common::helpers::until("the round's send", || round.session.working()).await;

  round
}

#[tokio::test]
async fn words_in_another_language_stay_out_of_the_room_from_the_very_send_after_the_setting() {
  let round = working().await;
  let (foreign, written, translated) = (words("foreign"), words("written"), words("translated"));

  held_to(&round, Some("ko"));

  let answer = round.sends(say(&foreign, &[])).await;

  assert!(refusal(&answer).contains(&foreign), "{answer}");

  let captioned = round
    .sends(Act::Photo(PhotoInput {
      chat: None,
      via: None,
      pictures: vec![Picture {
        url: "https://example.com/a.png".to_owned(),
        label: None,
      }],
      caption: Some(foreign.clone()),
      reply_to: None,
      owner_message: None,
      as_is: vec![],
    }))
    .await;

  assert!(refusal(&captioned).contains(&foreign), "{captioned}");

  let absent = round.sends(say(&written, &[&foreign])).await;

  assert!(refusal(&absent).contains("asIs"), "{absent}");
  assert!(round.chat.sent().is_empty(), "{:?}", round.chat.sent());

  for act in [say(&written, &[]), say(&translated, &[&foreign])] {
    let answer = round.sends(act).await;

    assert!(answer.get("refusal").is_none(), "{answer}");
  }

  held_to(&round, None);

  let answer = round.sends(say(&foreign, &[])).await;

  assert!(answer.get("refusal").is_none(), "{answer}");
  assert_eq!(round.chat.sent().len(), 3);
  round.session.let_go();
}

#[tokio::test]
async fn a_setting_that_cannot_be_read_leaves_the_language_last_read_and_none_where_none_was() {
  let round = working().await;
  let foreign = words("foreign");

  held_to(&round, Some("ko"));
  *round.standing.agency.unread.lock().unwrap() = true;

  let unread = round.sends(say(&foreign, &[])).await;

  assert!(unread.get("refusal").is_none(), "{unread}");

  *round.standing.agency.unread.lock().unwrap() = false;
  round.sends(say(&foreign, &[])).await;
  *round.standing.agency.unread.lock().unwrap() = true;

  let answer = round.sends(say(&foreign, &[])).await;

  assert!(refusal(&answer).contains(&foreign), "{answer}");
  assert_eq!(round.chat.sent().len(), 1);
  round.session.let_go();
}
