//! What the receiver does as it starts, before it answers (docs/receiver.md, 「Where it stands」): the standing
//! of one receiver on its configuration — its news heard by the event stream, its messages judged by the one
//! rule, its rounds handed to the one runner whose default answerer is the awake agent its registration marks as
//! the default, and its rows handed over by the one instruction pass — and the start's work: the data root's
//! folders made and the agency told of the three hooks the receiver answers; beside it, whoever fills
//! `receiver/touch` is told of the consumer and its one target whenever it appears. Every start reaches these, so what the units are told of this service is what is
//! running. A step that does not register says so and is passed over, since a service a step short still answers.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use receiver_policy::chat_health::CHAT_HEALTH;
use receiver_ports::agency::{Agency, Agents, HttpAgency};
use receiver_ports::touch::Target;
use sea_orm::DatabaseConnection;

use crate::chat::around::Around;
use crate::chat::conversation::{Conversations, Timings};
use crate::chat::cut_off::CutOffs;
use crate::chat::instructions::{Pass, Rooms};
use crate::chat::overtime::Overtime;
use crate::chat::reset::Resets;
use crate::chat::restart::keep as keep_restart;
use crate::chat::runner::Runner;
use crate::config::Config;
use crate::data_root::DataRoot;
use crate::events::Events;
use crate::hearing::{HeardSetting, Hearer, Hearing};
use crate::receiver::wake::Waking;
use crate::receiver::wake::agents::{Designated, default_designated};
use crate::receiver::wake::rest::Rests;
use crate::receiver::{Receiver, Units};
use crate::tool_env::base_address;
use crate::verbs::reload::{Places, Reloads};
use crate::workers::Workers;

/// The agency's hook points the receiver answers.
pub const HOOKS: [&str; 3] = ["room-title", "typed-line", "road-verbs"];

/// Where the agency asks the receiver at a hook point: its own `POST /hooks/{point}`, at the base address it
/// listens on (docs/api.md, 「Hooks」).
pub fn hook_url(base: &str, point: &str) -> String {
  format!("{base}/hooks/{point}")
}

/// The words a room calls the configured agent by, read off its registration: its label and the words its row names,
/// each once. Where the agency does not answer, the agent's own registration name is what a room calls it by.
pub async fn call_names(agency: Arc<dyn Agency>, agent: &str) -> Vec<String> {
  let listed = agency.supervisors().await.unwrap_or(Agents {
    agents: vec![],
    more: false,
  });

  let names: BTreeSet<String> = listed
    .agents
    .iter()
    .filter(|one| one.name == agent)
    .flat_map(|one| Designated::of(one, agent).call_names)
    .filter(|name| !name.is_empty())
    .collect();

  let names = names.iter().map(|name| name.to_owned()).collect::<Vec<String>>();

  if names.is_empty() { vec![agent.to_owned()] } else { names }
}

/// The chat touch target, as the receiver declares it (docs/boundary-api.md, 「The touch slot」, its values
/// the receiver's own policy's).
pub fn chat_touch(agent: &str) -> Target {
  let touch = &CHAT_HEALTH.touch;

  Target {
    kind: "chat-touch".to_owned(),
    label: touch.label.clone(),
    subject_name: Some(agent.to_owned()),
    rank: touch.rank,
    idle_ms: touch.idle_ms,
    ttl_ms: Some(touch.lifetime_ms),
    margin_ms: touch.margin_ms,
    ping_bound_ms: touch.ping_bound_ms,
    group_name: None,
    warm_by_default: Some(touch.warm_by_default),
    failure_touches: touch.failure_touches,
    honours_idle_override: touch.honours_idle_override,
    used_at: None,
  }
}

/// The folders a process of the data root expects before it opens a file under them: the stores that keep a
/// folder per room.
pub fn make_folders(data_root: &DataRoot) {
  for folder in [data_root.collected(), data_root.images(), data_root.outboxes()] {
    if let Err(why) = std::fs::create_dir_all(&folder) {
      eprintln!("bmo-receiver: {} could not be made: {why}", folder.display());
    }
  }
}

/// The spool emptied of what a receiver that stopped left in it: at the start nothing has arrived yet, so every
/// file there is one no holder will let go of again (docs/store.md, 「The data root's folders」).
pub fn emptied_spool(data_root: &DataRoot) {
  let Ok(entries) = std::fs::read_dir(data_root.spool()) else {
    return;
  };

  for entry in entries.flatten() {
    if entry.file_type().is_ok_and(|kind| kind.is_file())
      && let Err(why) = std::fs::remove_file(entry.path())
    {
      eprintln!("bmo-receiver: {} could not be removed from the spool: {why}", entry.path().display());
    }
  }
}

/// The start's work, in order, for the receiver standing on this configuration: the folders made, the spool
/// emptied, and the agency told of the three hooks it answers.
pub async fn settle(receiver: &Receiver, listen: &str, token: &str) {
  make_folders(receiver.data_root());
  emptied_spool(receiver.data_root());

  let base = base_address(listen);
  let units: Units = receiver.units().clone();

  for point in HOOKS {
    let url = hook_url(&base, point);

    if let Err(refusal) = units.agency.register_hook(point, &url, token).await {
      eprintln!("bmo-receiver: the agency was not told of the {point} hook: {refusal}");
    }
  }
}

// How often the touch slot is looked at; the list behind it is read once a minute.
const TOUCH_LOOKED: Duration = Duration::from_secs(60);

/// What the filler of `receiver/touch` has been told of this receiver.
#[derive(Default)]
pub struct Told {
  filler: Option<String>,
  refusal: Option<String>,
}

/// Whoever fills `receiver/touch` told of this consumer, its hook and its chat touch, where it has not been told
/// yet; with the slot empty nothing is called, and whoever fills it next is told anew.
pub async fn tell_touch(receiver: &Receiver, consumer: &str, hook: &str, told: &mut Told) {
  let Some(filler) = receiver.units().touch.filler().await else {
    *told = Told::default();

    return;
  };

  if told.filler.as_ref() == Some(&filler.at) {
    return;
  }

  let target = chat_touch(&receiver.default_answerer());
  let registered = async {
    filler.port.register(consumer, hook).await?;
    filler.port.target(consumer, "chat-touch", &target).await
  };

  match registered.await {
    Ok(()) => {
      *told = Told {
        filler: Some(filler.at),
        refusal: None,
      };
    }
    Err(refusal) => {
      let refusal = refusal.to_string();

      if told.refusal.as_ref() != Some(&refusal) {
        eprintln!("bmo-receiver: {} was not told of this consumer: {refusal}", filler.at);
        told.refusal = Some(refusal);
      }
    }
  }
}

/// The touch slot's filler kept told for as long as the service runs.
pub async fn keep_touch(receiver: Receiver, consumer: String, listen: String, token: String) {
  let hook = format!("{}/touch/ping?token={token}", base_address(&listen));
  let mut told = Told::default();

  loop {
    tell_touch(&receiver, &consumer, &hook, &mut told).await;
    tokio::time::sleep(TOUCH_LOOKED).await;
  }
}

/// The receiver as a running service stands it: on its configuration's database, hearing its news on the
/// event stream, judging every message by the one rule, handing every woken round to the one runner whose
/// default answerer is the awake agent its registration marks as the default, and handing every agent's rows
/// to its conversations through the one instruction pass, with where a document reload reads what it names.
/// Nothing is started here: the clocks are the service's, and a check runs one pass over the same standing.
pub struct Standing {
  pub receiver: Receiver,
  pub runner: Runner,
  pub pass: Arc<Pass>,
  pub news: Arc<Events>,
  pub conversations: Conversations,
  pub places: Places,
  pub deploy_roots: Option<PathBuf>,
}

impl Standing {
  /// The receiver standing on a connected database and its configuration.
  pub async fn stood(config: &Config, db: DatabaseConnection) -> Result<Self, String> {
    let agency = Arc::new(HttpAgency::new(&config.reaching(&config.agency)));
    let names = call_names(agency, &config.agent).await;

    let receiver = config.receiver(db, names);
    let news = Arc::new(Events::new());
    let mut receiver = receiver.with_news(news.clone()).with_wake(Arc::new(Waking));

    receiver.load_default_answerer().await.map_err(|why| why.detail.clone())?;

    let default = default_designated(&receiver).await.map_err(|why| format!("{why}"))?;
    let runner = Runner::new(
      receiver.clone(),
      Arc::new(Around::new(receiver.clone()).reading_deploys(config.deploy_roots())),
      Timings::of_policy(),
      default.name.as_str(),
    );
    let conversations = runner.default_answerer().clone();
    let rooms: Arc<dyn Rooms> = Arc::new(runner.clone());

    receiver.hold_runner(Arc::new(runner.clone()));
    receiver.clone().hold_touching(Arc::new(runner.clone()));
    receiver.clone().hold_typing(Arc::new(runner.clone()));
    receiver = receiver.hold_talks(Arc::new(runner.clone()));

    let pass = Pass::new(receiver.clone(), rooms);

    receiver.hold_pass(pass.clone());

    Ok(Standing {
      receiver,
      runner,
      pass,
      news,
      conversations,
      places: config.places(),
      deploy_roots: config.deploy_roots(),
    })
  }
}

/// Every part of the receiver that hears the agency's events, each the owner of its events' effect
/// (docs/boundary-api.md, 「The agency」).
pub fn hearing(standing: &Standing) -> Hearing {
  let receiver = &standing.receiver;
  let hearers: Vec<Arc<dyn Hearer>> = vec![
    Arc::new(CutOffs::new(receiver.clone(), standing.runner.clone())),
    Arc::new(Resets::new(receiver.clone())),
    Arc::new(Reloads::new(receiver.clone(), standing.places.clone())),
    Arc::new(Rests::new(receiver.clone())),
    Arc::new(Workers::new(receiver.clone())),
    Arc::new(Overtime::new(receiver.clone())),
    Arc::new(crate::road_facts::RoadChanges::new(receiver.clone())),
    standing.pass.clone(),
  ];

  Hearing::new(hearers)
    .marking(Arc::new(HeardSetting(receiver.db().clone())))
    .telling(standing.pass.clone())
}

/// The clocks of a running service: the window ends still to come, the open-file watch, the instruction pass over
/// every agent's rows, the conversations' own clock, the telling of the rest's lines and the restart; the chat
/// services' profile pictures taken once; the agency's events, heard for as long as the service runs; and the
/// double's slots the store kept before its migration, `left`, given back once.
pub fn keep(standing: &Standing, left: Vec<crate::chat::double_slots::Held>) {
  let watching = standing.receiver.clone();
  let releasing = standing.receiver.clone();

  tokio::spawn(async move {
    crate::chat::double_slots::give_back(releasing.units().agency.as_ref(), &left).await;
  });

  tokio::spawn(async move {
    if let Err(why) = crate::receiver::wake::agents::watch_windows(&watching).await {
      eprintln!("bmo-receiver: the windows still open were not watched: {why}");
    }
  });
  // A stop of the voice engine's briefings a restart cut short is asked again while the whole briefing stands off
  // (docs/voiced-notices.md, 「The switches」).
  let silencing = standing.receiver.clone();

  tokio::spawn(async move {
    if !crate::chat::briefing::on(&silencing, crate::chat::briefing::SWITCH).await {
      crate::chat::briefing::silence(&silencing);
    }
  });
  // Every chat service's profile pictures taken as the service starts, so a word that they changed missed while
  // it was down is caught up (docs/pictures.md, 「Profile pictures」); then every sender left holding none is
  // matched to its room's members (docs/messages.md, 「A sender matched to the room's members」).
  let picturing = standing.receiver.clone();

  tokio::spawn(async move {
    crate::receiver::avatars::walk_every(&picturing).await;
    crate::receiver::senders::match_every(&picturing).await;
  });
  crate::room_moves::keep(standing.receiver.clone());
  crate::person_joins::keep(standing.receiver.clone());
  crate::brain_signals::keep(standing.receiver.clone(), standing.deploy_roots.clone());
  crate::open_files::keep();
  crate::receiver::resends::keep_trying(standing.receiver.clone());
  standing.pass.clone().keep();
  standing.conversations.clone().keep_clocks();
  standing.runner.keep_watch();
  crate::receiver::wake::rest::keep(standing.receiver.clone());
  keep_restart(standing.receiver.clone(), standing.runner.clone());
  hearing(standing).keep(standing.receiver.units().agency.clone());
}
