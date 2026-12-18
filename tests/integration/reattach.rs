//! A send is a resource the round re-attaches to, never one held call (docs/bmo-window.md, 「Quiet instruction」):
//! a stream the agency cut mid-run is opened again, the end that came meanwhile read off the events kept, a run
//! the agency holds no record of fails uncounted, a send never named asks to be sent again under its key, and a
//! look that carried no words probes the named run where the stream stays silent.

use std::sync::Arc;
use std::time::Duration;

use bmo_receiver::chat::attach::{Followed, Probed, Step};
use bmo_receiver::chat::conversation::Failure;
use receiver_ports::agency::{Event, Output};
use serde_json::json;

use crate::integration::common::units::StandInAgency;

const SESSION: &str = "agent-a@agent";
const KINDS: &[&str] = &["session.changed"];

fn start(id: i64, run: &str) -> Event {
  Event {
    kind: "session.changed".to_owned(),
    data: json!({ "session": SESSION, "run": run, "at": 0 }),
    id: Some(id),
    at: Some(id),
  }
}

fn ended(id: i64, run: &str, answer: &str) -> Event {
  Event {
    kind: "session.changed".to_owned(),
    data: json!({
      "session": SESSION,
      "run": run,
      "at": 0,
      "end": { "delivery": "taken", "run": run, "outcome": "answered", "answer": answer },
    }),
    id: Some(id),
    at: Some(id),
  }
}

// A run named on a stream that the agency then cut, followed from the event before it; what the agency answers
// after the cut is set before it.
async fn cut_after_its_start(agency: &Arc<StandInAgency>) -> Followed {
  agency.streaming(vec![vec![start(10, "run-1")], vec![]]);

  let mut followed =
    Followed::open(agency.clone(), SESSION, KINDS, Some(9), Duration::from_millis(1)).await;

  assert!(matches!(followed.next().await, Ok(Step::Event(_))));
  assert_eq!(followed.run().as_deref(), Some("run-1"));

  followed
}

#[tokio::test]
async fn an_end_that_came_while_the_stream_was_cut_is_read_off_the_events_kept() {
  let agency = Arc::new(StandInAgency::new());

  agency.keeping(vec![start(10, "run-1"), ended(11, "run-1", "kept")]);

  let mut followed = cut_after_its_start(&agency).await;

  let Ok(Step::Ended(end)) = followed.next().await else {
    panic!("the kept end is the send's")
  };

  assert_eq!(end["answer"].as_str(), Some("kept"));
}

#[tokio::test]
async fn a_run_the_agency_holds_no_record_of_fails_uncounted() {
  let agency = Arc::new(StandInAgency::new());
  let mut followed = cut_after_its_start(&agency).await;

  let failure = followed.next().await.unwrap_err();

  assert!(matches!(failure, Failure::Transport(_)), "{failure:?}");
  assert!(!failure.counted(), "a run the agency lost counts against nothing");
}

#[tokio::test]
async fn a_send_never_named_asks_to_be_sent_again() {
  let agency = Arc::new(StandInAgency::new());

  agency.streaming(vec![vec![], vec![]]);

  let mut followed =
    Followed::open(agency.clone(), SESSION, KINDS, Some(9), Duration::from_millis(1)).await;

  assert!(matches!(followed.next().await, Ok(Step::Unnamed)));
  assert_eq!(followed.run(), None);
}

#[tokio::test]
async fn a_run_read_as_ended_with_its_end_nowhere_fails_uncounted_rather_than_answer_nothing() {
  let agency = Arc::new(StandInAgency::new());

  agency.reading(
    SESSION,
    Output {
      run: "run-1".to_owned(),
      running: false,
      ..Output::default()
    },
  );

  let mut followed = cut_after_its_start(&agency).await;

  let failure = followed.next().await.unwrap_err();

  assert!(matches!(failure, Failure::Transport(_)), "{failure:?}");
  assert!(!failure.counted());
}

#[tokio::test]
async fn an_end_the_agency_names_under_another_run_is_not_this_sends() {
  let agency = Arc::new(StandInAgency::new());

  agency.keeping(vec![
    start(10, "run-1"),
    ended(11, "run-0", "an earlier run's"),
    ended(12, "run-1", "its own"),
  ]);

  let mut followed = cut_after_its_start(&agency).await;

  let Ok(Step::Ended(ended)) = followed.next().await else {
    panic!("the kept end is the send's")
  };

  assert_eq!(ended["answer"].as_str(), Some("its own"));
}

#[tokio::test]
async fn a_re_attachment_to_a_running_run_gives_what_it_waits_for() {
  let agency = Arc::new(StandInAgency::new());

  agency.reading(
    SESSION,
    Output {
      run: "run-1".to_owned(),
      running: true,
      text: String::new(),
      waiting: Some(json!({ "for": "card", "service": "card-a", "reason": "queued", "since": 5 })),
    },
  );

  let mut followed = cut_after_its_start(&agency).await;

  let Ok(Step::Event(event)) = followed.next().await else {
    panic!("a running send is told as what it waits for now")
  };

  assert_eq!(event.kind, "session.changed");
  assert_eq!(
    event.data["waiting"]["for"].as_str(),
    Some("card"),
    "the wait the cut swallowed stands again"
  );
}

#[tokio::test]
async fn a_probe_of_the_named_run_tells_it_gone_or_running_or_says_nothing() {
  let running = Arc::new(StandInAgency::new());
  running.reading(
    SESSION,
    Output {
      run: "run-1".to_owned(),
      running: true,
      ..Output::default()
    },
  );
  let followed = cut_after_its_start(&running).await;

  assert!(matches!(followed.probe().await, Probed::Going), "a run still working is followed on");

  let ended = Arc::new(StandInAgency::new());
  ended.reading(
    SESSION,
    Output {
      run: "run-1".to_owned(),
      running: false,
      ..Output::default()
    },
  );
  let followed = cut_after_its_start(&ended).await;

  assert!(
    matches!(followed.probe().await, Probed::Gone),
    "a run read ended is cut and re-attached to read its end"
  );

  let other = Arc::new(StandInAgency::new());
  other.reading(
    SESSION,
    Output {
      run: "run-2".to_owned(),
      running: true,
      ..Output::default()
    },
  );
  let followed = cut_after_its_start(&other).await;

  assert!(
    matches!(followed.probe().await, Probed::Gone),
    "a newer run standing means the followed one is no longer the session's current run"
  );

  let absent = Arc::new(StandInAgency::new());
  absent.output_unreachable.store(true, std::sync::atomic::Ordering::SeqCst);
  let followed = cut_after_its_start(&absent).await;

  assert!(
    matches!(followed.probe().await, Probed::Going),
    "an agency that answers nothing says nothing"
  );
}

#[tokio::test]
async fn an_end_published_after_the_first_reading_is_read_once_the_output_says_ended() {
  let agency = Arc::new(StandInAgency::new());

  agency.reading(
    SESSION,
    Output {
      run: "run-1".to_owned(),
      running: false,
      ..Output::default()
    },
  );
  agency.keeping(vec![start(10, "run-1")]);
  agency.keeping_after_output(vec![start(10, "run-1"), ended(11, "run-1", "late")]);

  let mut followed = cut_after_its_start(&agency).await;

  let Ok(Step::Ended(end)) = followed.next().await else {
    panic!("the end that stands after the output read is the send's")
  };

  assert_eq!(end["answer"].as_str(), Some("late"));
}
