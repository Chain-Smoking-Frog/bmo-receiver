//! Words pushed into a working send (docs/boundary-api.md, 「The agency」; docs/bmo-window.md, `push`): what the
//! round offers goes to the agency's session push under the send's session, the round settles on what the agency
//! said, words a send did not take are offered again at once,
//! and a push answered that no such send is going tells the round its send ended unheard.

use std::sync::Mutex;

use bmo_receiver::chat::ask::{Offered, pushed};
use bmo_receiver::chat::conversation::{Aside, AsideOutcome, BoxFuture, Offer};
use receiver_ports::agency::Said;

use crate::integration::common::units::StandInAgency;

const SESSION: &str = "agent-a@-7";
const ANSWERS: [i64; 2] = [41, 43];

// A round offering its words once, and keeping what it was told became of them.
struct Offering {
  words: Mutex<Option<Offer>>,
  settled: Mutex<Vec<AsideOutcome>>,
}

impl Offering {
  fn of(words: Option<&str>) -> Self {
    Offering {
      words: Mutex::new(words.map(|words| Offer {
        words: words.to_owned(),
        answers: ANSWERS.to_vec(),
        now: false,
      })),
      settled: Mutex::default(),
    }
  }

  fn settled(&self) -> Vec<AsideOutcome> {
    self.settled.lock().unwrap().clone()
  }
}

impl Aside for Offering {
  fn offer(&self) -> BoxFuture<'_, Option<Offer>> {
    let words = self.words.lock().unwrap().take();

    Box::pin(async move { words })
  }

  fn settle(&self, outcome: AsideOutcome) -> BoxFuture<'_, ()> {
    self.settled.lock().unwrap().push(outcome);

    Box::pin(async {})
  }
}

// An agency saying `said` of every push, or failing every push where it says nothing.
fn saying(said: Option<Said>) -> StandInAgency {
  let agency = StandInAgency::new();

  *agency.saying.lock().unwrap() = said;
  agency
}

#[tokio::test]
async fn words_the_send_took_settle_as_delivered() {
  let agency = saying(Some(Said::Delivered));
  let round = Offering::of(Some("more words"));

  assert_eq!(
    pushed(&agency, SESSION, &round).await,
    Offered {
      said: Some(Said::Delivered),
      ..Offered::default()
    }
  );
  assert_eq!(*agency.pushes.lock().unwrap(), [(SESSION.to_owned(), "more words".to_owned())]);
  assert_eq!(*agency.pushed_answers.lock().unwrap(), [ANSWERS.to_vec()]);
  assert_eq!(round.settled(), [AsideOutcome::Delivered]);
}

#[tokio::test]
async fn a_push_the_send_did_not_take_settles_as_such_and_says_what_was_answered() {
  for (said, answered, settled) in [
    (Some(Said::Waiting), Said::Waiting, AsideOutcome::Waiting),
    (Some(Said::Refused), Said::Refused, AsideOutcome::Refused),
    (None, Said::Refused, AsideOutcome::Refused),
  ] {
    let agency = saying(said);
    let round = Offering::of(Some("more words"));
    let offered = pushed(&agency, SESSION, &round).await;

    assert!(
      !offered.run_gone,
      "an answer and a call that did not arrive say nothing of the send's end"
    );
    assert_eq!(offered.said, Some(answered));
    assert_eq!(round.settled(), [settled]);
  }
}

#[tokio::test]
async fn a_round_with_nothing_to_offer_pushes_nothing_and_asks_the_agency_nothing() {
  let agency = saying(Some(Said::Delivered));
  let round = Offering::of(None);

  // `unasked` is what tells the round's look to read the send itself where the push could not speak for it.
  assert_eq!(
    pushed(&agency, SESSION, &round).await,
    Offered {
      unasked: true,
      ..Offered::default()
    }
  );
  assert!(agency.pushes.lock().unwrap().is_empty());
  assert!(round.settled().is_empty());
}

#[tokio::test]
async fn a_push_answered_that_no_such_run_is_going_settles_as_refused_and_tells_the_run_is_gone() {
  let agency = saying(Some(Said::Delivered));
  let round = Offering::of(Some("more words"));

  *agency.run_gone.lock().unwrap() = true;

  let offered = pushed(&agency, SESSION, &round).await;

  assert!(offered.run_gone);
  assert_eq!(round.settled(), [AsideOutcome::Refused]);
}
