//! What a chat service lists — a room's members, an account's rooms and contacts — kept in the store and read
//! beside the call that needs it (`docs/receiver.md`, 「A listing is read beside the call」). A reading answers
//! from what stands kept, with the moment it was listed, and the ask goes in a task of its own: one at a time per
//! listing, bounded, kept a while when it fails, and never widened into what a room lets anyone do. Nothing here
//! knows which reading asked, beyond what the journal line says, nor which chat service it is.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bmo_chat_client::{ChatMessengerAccount, ClientFailure, ErrorCode};
use futures_util::future::BoxFuture;
use receiver_ports::chat::Chat;
use sea_orm::{DatabaseConnection, QueryResult};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use receiver_policy::kept::KEPT;

use crate::{now_ms, one, run};

/// How long each listing answers, and the bounds around the asking of one (`kept.toml`).
#[derive(Clone, Debug)]
pub struct Spans {
  /// How long a room's members answer before they are listed again.
  pub members: Duration,
  /// How long a page of an account's rooms or contacts answers before it is read again.
  pub pages: Duration,
  /// How long one ask may run before the chat service is read as not answering.
  pub ask: Duration,
  /// How long a screen's listing is waited for where nothing is kept to answer with.
  pub wait: Duration,
  /// How long the first listing of a room is waited for by a reading of the room itself, and nothing after it.
  pub first: Duration,
  /// How long a listing that failed is kept as failed before it is asked again.
  pub failed: Duration,
  /// How long a chat service may go quiet on a listing before what it last listed answers nothing at all. The quiet
  /// is the span between the asks that brought nothing after that listing, from the first of them to the last, not
  /// the time since the listing or since the last ask: one failure alone is no quiet, however long ago it was.
  pub stale: Duration,
}

impl Spans {
  /// The spans the policy sets.
  pub fn of_policy() -> Self {
    Self {
      members: Duration::from_secs(KEPT.members_seconds),
      pages: Duration::from_secs(KEPT.pages_seconds),
      ask: Duration::from_secs(KEPT.listing_ask_seconds),
      wait: Duration::from_secs(KEPT.listing_wait_seconds),
      first: Duration::from_secs(KEPT.road_answer_seconds),
      failed: Duration::from_secs(KEPT.failed_ask_seconds),
      stale: Duration::from_secs(KEPT.listing_stale_seconds),
    }
  }
}

/// What asked for a listing, said in the journal line beside the list and what it was read of, so a log of one
/// listing a span for each room also says where the ask came from. Each one says too what its reading answers with
/// where the road's last listing does not stand ready (`Holds`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
  /// Anything else of the receiver's own work, said as its caller words it: a route by its path, a check by
  /// what it decides.
  By(&'static str),
  /// A reading that shows the list itself to whoever asked for it — a room's members, an account's rooms or
  /// contacts — named in the journal line by the route that reads it.
  Screen(&'static str),
  /// The wake judging whom a message in the room reaches.
  Wake,
  /// A round reading a room, other than its own, for the round it answers.
  Round,
  /// A room's audience, read for a round's window.
  Audience,
  /// The check of who governs a room.
  Governing,
  /// A send going out into the room.
  Send,
  /// A conversation started for a person.
  Start,
  /// A line the receiver says in a room.
  Notice,
  /// A quiet instruction looking for the agent that takes it.
  Instruction,
  /// The pass matching a room's senders to the members its road lists.
  Matching,
}

impl Asked {
  /// What this reading answers with where the road's last listing does not stand ready.
  pub fn holds(&self) -> Holds {
    match self {
      // Whom a message reaches is judged even in a room whose members were never listed, so its first message is
      // not lost, and the send that carries an answer back out judges itself by that same evidence, so a
      // supervisor the wake called in by its account answers there in its own account and not the owner's.
      Self::Wake | Self::Send => Holds::Record,
      // Who hears a round, and who governs the room, are not judged off a list that has passed its span.
      Self::Audience | Self::Governing => Holds::Current,
      // A screen shows the list itself, so it is given the ask's own end rather than a list it does not have.
      Self::Screen(_) => Holds::Screen,
      // Every other reading answers what stands kept and calls nobody in beyond it. A round reading another room
      // for the round it answers decides whose words are handed into it, which is a reading and not a placing of
      // words before the room.
      Self::By(_) | Self::Round | Self::Start | Self::Notice | Self::Instruction | Self::Matching => {
        Holds::Kept
      }
    }
  }
}

/// What a reading answers with where the chat service's last listing does not stand ready. A listing never widens
/// what a room lets anyone do (`docs/receiver.md`, 「A listing is read beside the call」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
  /// The people the room's own record keeps words of on that road answer a room never listed, so a first message
  /// in it is not lost. Only a reading that carries words into the room holds this, the wake and the send: what the
  /// record names leads no room, governs none and reads none, and it answers nothing of a room whose listing has
  /// stood and whose road has since gone quiet past the bound the policy names.
  Record,
  /// What stands kept answers, up to the bound past which no listing answers at all, and nobody answers where none
  /// stands.
  Kept,
  /// The list itself answers, with the moment it was listed, up to the same bound. Where nothing usable stands the
  /// reading waits its own bound for the ask rather than answering without the list it was asked for, and is then
  /// told the list is being read. A reading that carries the chat service's own list to whoever asked for it holds
  /// this; a reading that judges something off the list holds `Kept` and waits on nothing after the first of them.
  Screen,
  /// Only a listing within its span answers: a newer one is waited for within the bound the reading gives, and
  /// where none comes nobody answers. A reading that decides whose audience a round is said before, or who governs
  /// a room, holds this.
  Current,
}

impl fmt::Display for Asked {
  fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::By(whose) | Self::Screen(whose) => out.write_str(whose),
      Self::Wake => out.write_str("a wake"),
      Self::Round => out.write_str("a round"),
      Self::Audience => out.write_str("the audience"),
      Self::Governing => out.write_str("the governing check"),
      Self::Send => out.write_str("a send"),
      Self::Start => out.write_str("a start"),
      Self::Notice => out.write_str("a notice"),
      Self::Instruction => out.write_str("an instruction"),
      Self::Matching => out.write_str("the sender match"),
    }
  }
}

/// The listing a reading needs: which list, read from which road, of what, how long it answers, and how long this
/// reading may wait for it where nothing is kept.
pub struct Asking<'a> {
  /// What the list is, as the store keys it: `members`, `rooms`, `contacts`.
  pub key: &'static str,
  /// How it is said in the journal line.
  pub said: &'static str,
  /// The chat service it is read from.
  pub road: &'a str,
  /// What it is read of, said in the journal line and stood in the key: a room, or an account and the page of it.
  pub subject: &'a str,
  /// The person's messenger account the listing goes through, where one does. It stands in the listing's key, so a
  /// page read through one setting is never shown for another, and not in its journal line, which carries no
  /// account of a person's own.
  pub through: Option<&'a ChatMessengerAccount>,
  /// The room whose listing this is, whose number the kept row carries so the room's removal takes the row with
  /// it; none for a listing of an account's page.
  pub room: Option<i64>,
  /// Where the reading stands.
  pub asked: Asked,
  /// How long a listing of it answers before it is read again.
  pub span: Duration,
  /// How long this reading waits for it where nothing usable is kept; zero waits on nothing.
  pub wait: Duration,
}

impl Asking<'_> {
  /// What this reading answers with where the listing does not stand ready, as the reading that asked for it holds.
  fn holds(&self) -> Holds {
    self.asked.holds()
  }
}

/// What a chat service brought back for a listing that was no list: its own refusal, or why nothing came back.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Denial {
  /// The status it answered with, where it answered at all.
  pub status: Option<u16>,
  /// The code of its refusal, as the protocol names it, where it gave one.
  pub code: Option<String>,
  /// Its own sentence, or why no answer came.
  pub said: String,
}

impl Denial {
  /// What a client's failure to list is as it is kept: what the service answered, or that nothing answered.
  fn of(why: &ClientFailure) -> Self {
    match why {
      ClientFailure::Answered { status, answer, .. } => Self {
        status: Some(*status),
        code: answer.as_ref().and_then(|said| coded(said.code)),
        said: answer
          .as_ref()
          .map_or_else(|| format!("it answered {status}"), |said| said.error.clone()),
      },
      other => Self {
        status: None,
        code: None,
        said: other.to_string(),
      },
    }
  }

  /// Whether the service's refusal will stand until something changes: its account no longer stands in the room,
  /// the room is not its, it lists no such thing. A refusal that says only that it cannot answer right now — the
  /// road is busy or still reading, it was asked too often, it fell over — is read as the service answering
  /// nothing, and what stands kept goes on answering within its own bound
  /// (`docs/receiver.md`, 「A listing is read beside the call」).
  pub fn lasting(&self) -> bool {
    match self.status {
      None => false,
      Some(408) | Some(429) => false,
      Some(status) => status < 500,
    }
  }

  /// The code of the service's refusal, as the protocol's own, where it gave one.
  pub fn coded(&self) -> Option<ErrorCode> {
    self
      .code
      .as_deref()
      .and_then(|code| serde_json::from_value(Value::String(code.to_owned())).ok())
  }

  /// What an ask left behind where it ran out its bound before the service answered.
  fn outlasted(span: Duration) -> Self {
    Self {
      status: None,
      code: None,
      said: format!("it did not answer within {} s", span.as_secs()),
    }
  }
}

/// Where the row holds a refusal the road answered with since its last list. Those words stand: a later failure
/// that says only that the road cannot answer now takes nothing over them, a refusal the road means replaces them,
/// and only a listing coming in ends them (`docs/receiver.md`, 「A listing is read beside the call」).
const ROAD_HAS_SAID: &str = r#"("chat_listings"."ask_status" IS NOT NULL AND "chat_listings"."failed_at" > "chat_listings"."listed_at")"#;

/// The code of a refusal as it is kept, in the words the wire carries it in.
fn coded(code: ErrorCode) -> Option<String> {
  serde_json::to_value(code).ok().and_then(|said| said.as_str().map(str::to_owned))
}

/// What a reading of a listing came to.
#[derive(Debug)]
pub enum Read<T> {
  /// What the chat service listed, and the moment it listed it, in epoch milliseconds.
  Listed(T, i64),
  /// What the last ask left behind where it brought no list: the service's own refusal, or why nothing answered.
  /// `Denial::lasting` tells a refusal the service means, which takes the list it kept before away with it, from
  /// one that says only it cannot answer now, which is read as the service answering nothing.
  Failed(Denial),
  /// No list answers this reading and no ask has failed since: the listing is being read now, by this reading or
  /// by the one before it.
  Pending,
  /// A list stands kept and its road has gone quiet on it past the bound the policy names: what stands kept lets no
  /// one read a room, lead one, answer one or sit in one's audience, and no screen shows it
  /// (`docs/receiver.md`, 「A listing is read beside the call」).
  Aged,
}

impl<T> Read<T> {
  /// The list, where there is one, and the moment it was listed.
  pub fn listed(self) -> Option<(T, i64)> {
    match self {
      Self::Listed(value, at) => Some((value, at)),
      Self::Failed(_) | Self::Pending | Self::Aged => None,
    }
  }

  /// Whether this reading has no list and none failed: the list is being read.
  pub fn pending(&self) -> bool {
    matches!(self, Self::Pending)
  }
}

/// A store row: what was listed, when, the last ask that brought nothing, and the first of them since that list.
struct Row {
  answer: Option<String>,
  listed_at: i64,
  failed_at: i64,
  silent_since: i64,
  status: Option<i64>,
  code: Option<String>,
  said: Option<String>,
}

impl Row {
  /// The list that stands kept, and the moment it was listed, whatever its age.
  fn listed(&self) -> Option<(String, i64)> {
    self.answer.clone().map(|answer| (answer, self.listed_at))
  }

  /// Whether this row was ever listed at all.
  fn ever_listed(&self) -> bool {
    self.listed().is_some()
  }

  /// What the road has said of the listing since it last answered with a list: the first ask that brought
  /// nothing, and the first refusal the road meant after it. A later failure that says only that the road cannot
  /// answer now takes nothing over those words, so a refusal the road meant stands as the answer however long ago
  /// it was answered, however often the listing is asked about again and whatever fails while it waits; only a
  /// listing coming in ends it.
  fn refusal(&self) -> Option<Denial> {
    let said = self.said.as_ref()?;

    (self.failed_at > self.listed_at).then(|| Denial {
      status: self.status.map(|status| status as u16),
      code: self.code.clone(),
      said: said.clone(),
    })
  }

  /// The same, only while it stands kept as failed: the span a listing is left unasked for after an ask brought
  /// nothing.
  fn denial(&self, kept_for: Duration) -> Option<Denial> {
    self.refusal().filter(|_| now_ms() - self.failed_at < whole(kept_for))
  }

  /// Whether the road has gone quiet on this listing for `bound` or longer, measured between the asks: `silent_since`
  /// stands at the first ask that brought nothing after the last list and `failed_at` at the last of them, so the
  /// quiet is the span across which asks went on bringing nothing, and the bound is reached where that span has
  /// itself grown past it. One ask that brought nothing is no quiet however long ago it was answered, and a list
  /// nobody has read has not been asked against meanwhile: a room or a page nobody has read holds a list that is
  /// only old, and an old one answers. Once the bound is reached the list is taken back and stays taken back until a
  /// listing comes in, whether or not anybody reads meanwhile, so the room stays narrow while its road stays out of
  /// reach. A room that was never listed at all has no list to be taken back.
  fn quiet(&self, bound: Duration) -> bool {
    self.listed_at > 0
      && self.silent_since > self.listed_at
      && self.failed_at - self.silent_since >= whole(bound)
  }
}

// The key a listing is kept under where it is read of no messenger account.
fn plain_key(key: &str, road: &str, subject: &str) -> String {
  format!("{key} {road} {subject}")
}

/// One listing's ask, its answer brought back as the JSON it is kept as.
type Ask = Box<dyn FnOnce(Arc<dyn Chat>) -> BoxFuture<'static, Result<Value, Denial>> + Send + 'static>;

/// The ask running for one listing, which every reading waiting on it is told the end of. One ask stands per
/// listing: a reading that joins the one already running waits no longer than it said it would, rather than
/// starting a second ask or answering without the list that comes a moment later.
type Ends = Arc<tokio::sync::watch::Sender<bool>>;

/// The listings of every chat service, kept in the store, each asked at most once at a time.
#[derive(Clone)]
pub struct Listings {
  db: DatabaseConnection,
  spans: Arc<Spans>,
  // The ask running for each listing, which every later reading of that listing waits on rather than starting.
  running: Arc<Mutex<HashMap<String, Ends>>>,
}

impl Listings {
  /// The listings of the receiver's own store, each kept for the spans the policy sets.
  pub fn new(db: DatabaseConnection) -> Self {
    Self::keeping_for(db, Spans::of_policy())
  }

  /// The listings of the receiver's own store, each kept for `spans`.
  pub fn keeping_for(db: DatabaseConnection, spans: Spans) -> Self {
    Self {
      db,
      spans: Arc::new(spans),
      running: Arc::default(),
    }
  }

  /// The spans these listings answer for.
  pub fn spans(&self) -> &Spans {
    &self.spans
  }

  /// The listing, answered off what stands kept and asked again beside the reading. `ask` lists it afresh from
  /// `service`, and its answer is kept as the JSON of it, so every reading of one listing shares the one ask.
  pub async fn read<T>(
    &self,
    asking: Asking<'_>,
    service: Arc<dyn Chat>,
    ask: impl FnOnce(Arc<dyn Chat>) -> BoxFuture<'static, Result<T, ClientFailure>> + Send + 'static,
  ) -> Read<T>
  where
    T: Serialize + DeserializeOwned + Send + 'static,
  {
    // The listing's own key: what it is, the road it is read from and what it is read of, with the messenger
    // account a page goes through, whose own words the journal never carries.
    let key = match asking.through {
      Some(through) => format!(
        "{} {} {} {}",
        asking.key,
        asking.road,
        asking.subject,
        serde_json::to_string(through).unwrap_or_default()
      ),
      None => plain_key(asking.key, asking.road, asking.subject),
    };
    let ask: Ask = Box::new(move |service| {
      Box::pin(async move {
        ask(service)
          .await
          .map(|listed| serde_json::to_value(&listed).unwrap_or(Value::Null))
          .map_err(|why| Denial::of(&why))
      })
    });

    let row = self.row(&key).await;
    let answer = self.answer_of::<T>(&asking, row.as_ref());

    match &answer {
      // What stands kept answers, beside the ask of a newer one once its span has gone by.
      Read::Listed(_, listed_at) if now_ms() - listed_at >= whole(asking.span) => {
        self.beside(&asking, Duration::ZERO, key, service, ask).await;
      }
      // A listing within its span answers, and nothing is asked for.
      Read::Listed(..) => {}
      // Nothing usable answers this reading: the list is being read, or its road has gone quiet past its bound, or
      // the last ask brought a refusal. The ask goes out beside the reading all the same, kept as failed for a span
      // before the listing is asked again: a road that refused a listing in earnest is asked about once that span
      // has gone by, so a service that takes listing up again is asked, and the room answers off its list again
      // rather than standing refused for good
      // (`docs/receiver.md`, 「A listing is read beside the call」).
      Read::Failed(_) | Read::Pending | Read::Aged => {
        // The reading waits where it cannot answer without the list: a screen with nothing usable to show, a
        // reading that answers off a listing of its own span alone, or the wake of a room whose members were never
        // listed at all, waiting for the first listing it ever had. It waits on nothing where a refusal the road
        // means stands, since that refusal is itself the narrow answer the reading gives meanwhile.
        let means = row.as_ref().and_then(Row::refusal).is_some_and(|denial| denial.lasting());
        let waits = !means
          && match asking.holds() {
            // A room that has been listed once answers a reading that carries words into it, or judges anything
            // off its members, off what stands kept however long ago that was: only the first listing the room ever
            // had is waited for, and a road slow to re-list holds up no wake, no leader and no round.
            Holds::Record | Holds::Kept => !row.as_ref().is_some_and(Row::ever_listed),
            // A screen was asked for the list itself and has nothing to show, and a reading that answers off a
            // listing of its own span alone has no answer at all: both wait the bound they name.
            Holds::Screen | Holds::Current => true,
          };
        let wait = if waits { asking.wait } else { Duration::ZERO };

        self.beside(&asking, wait, key.clone(), service, ask).await;

        // What the ask this reading waited on brought back is the answer, refusal and all.
        if waits {
          return self.answer_of::<T>(&asking, self.row(&key).await.as_ref());
        }
      }
    }

    answer
  }

  /// What stands kept of a listing that is read of no messenger account, read off the store alone: nobody is asked
  /// and no ask starts beside the reading. None where nothing answers, as a listing never made, one whose road
  /// has gone quiet past the bound, or one the road refused and means it.
  pub async fn standing<T: DeserializeOwned>(&self, key: &str, road: &str, subject: &str) -> Option<T> {
    let row = self.row(&plain_key(key, road, subject)).await?;

    if row.quiet(self.spans.stale) || row.refusal().is_some_and(|denial| denial.lasting()) {
      return None;
    }

    let (answer, _) = row.listed()?;

    serde_json::from_str(&answer).ok()
  }

  /// What a reading answers of a listing's row as it stands: the refusal the road means ahead of everything, since
  /// it takes whatever list the road left behind out of the answer; the list where one may answer for this reading;
  /// and where none does, that the road has gone quiet on the listing past the bound no listing answers with, that
  /// the last ask brought nothing, or that the listing is being read.
  fn answer_of<T: DeserializeOwned>(&self, asking: &Asking<'_>, row: Option<&Row>) -> Read<T> {
    if let Some(denial) = row.and_then(Row::refusal).filter(|denial| denial.lasting()) {
      return Read::Failed(denial);
    }

    if let Some((answer, listed_at)) = row.and_then(|row| self.listed_for(asking, row)) {
      return read_of(answer, listed_at);
    }

    // No list answers this reading. Where its road has been quiet on the listing for as long as the bound the
    // policy names, what stands kept answers nothing at all: that bound is what takes a list back. Otherwise what
    // the last ask left behind is the answer, and where none did, the listing is being read.
    match row {
      Some(row) if row.quiet(self.spans.stale) => Read::Aged,
      Some(row) => match row.denial(self.spans.failed) {
        Some(denial) => Read::Failed(denial),
        None => Read::Pending,
      },
      None => Read::Pending,
    }
  }

  /// The list standing in `row`, where it answers this reading.
  fn listed_for(&self, asking: &Asking<'_>, row: &Row) -> Option<(String, i64)> {
    let (answer, listed_at) = row.listed()?;

    self.answers(asking, row, listed_at).then_some((answer, listed_at))
  }

  /// Whether the listing stood at `listed_at` answers this reading: where its road has not gone quiet on it past the
  /// bound, and within its own span where the reading answers off a listing of its span alone.
  fn answers(&self, asking: &Asking<'_>, row: &Row, listed_at: i64) -> bool {
    !row.quiet(self.spans.stale)
      && (asking.holds() != Holds::Current || now_ms() - listed_at < whole(asking.span))
  }

  /// The ask's answer written for a listing, with the room it was read of where it was read of one.
  async fn wrote(&self, key: &str, road: &str, room: Option<i64>, answer: Value) {
    if let Err(why) = run(
      &self.db,
      r#"INSERT INTO "chat_listings"
           ("listing", "road", "chat_id", "answer", "listed_at", "failed_at", "silent_since", "ask_status", "ask_code", "ask_said")
         VALUES ($1, $2, $3, $4, $5, 0, 0, NULL, NULL, NULL)
         ON CONFLICT ("listing") DO UPDATE SET
           "road" = $2, "chat_id" = $3, "answer" = $4, "listed_at" = $5,
           "failed_at" = 0, "silent_since" = 0, "ask_status" = NULL, "ask_code" = NULL, "ask_said" = NULL"#,
      vec![key.into(), road.into(), room.into(), answer.to_string().into(), now_ms().into()],
    )
    .await
    {
      eprintln!("bmo-receiver: the {key} listing was not kept: {}", why.detail);
    }
  }

  /// An ask that brought no list, kept a while before the listing is asked again. What stands kept of the list
  /// itself is left where it stands, so a room that answered once is read off that answer while its service is
  /// out of reach. The first such ask after a list is the moment the service went quiet on the listing, and it
  /// stands till a list comes: a list nobody asked for is only old, and one no ask brought back for the bound the
  /// policy names is taken back. What the road said of the listing is kept the same way: its own refusal once
  /// answered stands until a listing comes or the road means a newer one, and a failure that only says it cannot
  /// answer now never takes it over (`docs/receiver.md`, 「A listing is read beside the call」).
  async fn failed(&self, key: &str, road: &str, room: Option<i64>, denial: &Denial) {
    eprintln!("bmo-receiver: the {key} listing brought no list: {}", denial.said);

    if let Err(why) = run(
      &self.db,
      &format!(
        r#"INSERT INTO "chat_listings"
           ("listing", "road", "chat_id", "answer", "listed_at", "failed_at", "silent_since", "ask_status", "ask_code", "ask_said")
         VALUES ($1, $2, $3, NULL, 0, $4, $4, $5, $6, $7)
         ON CONFLICT ("listing") DO UPDATE SET
           "road" = $2, "failed_at" = $4,
           "ask_status" = CASE WHEN $8 OR NOT {ROAD_HAS_SAID} THEN $5 ELSE "chat_listings"."ask_status" END,
           "ask_code" = CASE WHEN $8 OR NOT {ROAD_HAS_SAID} THEN $6 ELSE "chat_listings"."ask_code" END,
           "ask_said" = CASE WHEN $8 OR NOT {ROAD_HAS_SAID} THEN $7 ELSE "chat_listings"."ask_said" END,
           "silent_since" = CASE
             WHEN "chat_listings"."silent_since" > "chat_listings"."listed_at" THEN "chat_listings"."silent_since"
             ELSE $4 END"#
      ),
      vec![
        key.into(),
        road.into(),
        room.into(),
        now_ms().into(),
        denial.status.map(i64::from).into(),
        denial.code.clone().into(),
        denial.said.clone().into(),
        sea_orm::Value::Bool(Some(denial.lasting())),
      ],
    )
    .await
    {
      eprintln!("bmo-receiver: the failure of the {key} listing was not kept: {}", why.detail);
    }
  }

  /// Starts the ask where none runs and waits for it where `wait` says this reading cannot answer without it,
  /// whether it started the ask or joined one already running. The ask never runs in the reading's own task: a
  /// reading that stops waiting, or whose call ends, leaves it running to its end, and what it brings back stands
  /// for whoever reads next.
  async fn beside(
    &self,
    asking: &Asking<'_>,
    wait: Duration,
    key: String,
    service: Arc<dyn Chat>,
    ask: Ask,
  ) {
    // An ask that brought nothing is kept as failed for a span before the listing is asked again, so a road that
    // fails fast, or refuses in earnest, is asked once that span and not once a reading, whatever the age of the
    // list that stands beside it.
    if self.row(&key).await.as_ref().and_then(|row| row.denial(self.spans.failed)).is_some() {
      return;
    }

    let (started, ends) = self.claim(&key);
    let mut ended = ends.subscribe();

    if started {
      let road = asking.road.to_owned();
      let (said, subject, asked) = (asking.said, asking.subject, asking.asked);

      println!("bmo-receiver: asking the {road} road to list {said} of {subject} ({asked})");

      let room = asking.room;
      let listings = self.clone();

      tokio::spawn(async move {
        let outcome = tokio::time::timeout(listings.spans.ask, ask(service)).await;

        match outcome {
          Ok(Ok(answer)) => listings.wrote(&key, &road, room, answer).await,
          Ok(Err(denial)) => listings.failed(&key, &road, room, &denial).await,
          Err(_) => {
            listings.failed(&key, &road, room, &Denial::outlasted(listings.spans.ask)).await;
          }
        }

        // The claim is let go only once the row stands written, so no reading claims an ask of what is already
        // kept, and no second ask runs behind the one that just answered.
        listings.let_go(&key);

        let _ = ends.send(true);
      });
    }

    // A reading waits for the listing no longer than it said it would, and no reading waits twice for one ask.
    if !wait.is_zero() {
      let _ = tokio::time::timeout(wait, ended.wait_for(|listed| *listed)).await;
    }
  }

  /// The ask standing for the listing and whether this reading is the one that starts it.
  fn claim(&self, key: &str) -> (bool, Ends) {
    let mut running = self.running.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    if let Some(ends) = running.get(key) {
      return (false, ends.clone());
    }

    let (ends, _) = tokio::sync::watch::channel(false);
    let ends = Arc::new(ends);

    running.insert(key.to_owned(), ends.clone());

    (true, ends)
  }

  /// The listing's ask let go, so the next reading may claim another.
  fn let_go(&self, key: &str) {
    self
      .running
      .lock()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .retain(|claimed, _| claimed != key);
  }

  /// The listing's row: what stands kept of it, when it was listed, what the last ask left behind, and when the
  /// road went quiet on it.
  async fn row(&self, key: &str) -> Option<Row> {
    one(
      &self.db,
      r#"SELECT "answer", "listed_at", "failed_at", "silent_since", "ask_status", "ask_code", "ask_said"
         FROM "chat_listings" WHERE "listing" = $1"#,
      vec![key.into()],
    )
    .await
    .ok()
    .flatten()
    .map(|row| Row {
      answer: text(&row, "answer"),
      listed_at: number(&row, "listed_at"),
      failed_at: number(&row, "failed_at"),
      silent_since: number(&row, "silent_since"),
      status: row.try_get::<Option<i64>>("", "ask_status").ok().flatten(),
      code: text(&row, "ask_code"),
      said: text(&row, "ask_said"),
    })
  }
}

/// What a reading answers with, of a kept answer that is no list at all read as no answer.
fn read_of<T: DeserializeOwned>(answer: String, listed_at: i64) -> Read<T> {
  match serde_json::from_str::<T>(&answer) {
    Ok(value) => Read::Listed(value, listed_at),
    Err(why) => Read::Failed(Denial {
      status: None,
      code: None,
      said: format!("what stands kept is no list: {why}"),
    }),
  }
}

fn whole(span: Duration) -> i64 {
  i64::try_from(span.as_millis()).unwrap_or(i64::MAX)
}

fn text(row: &QueryResult, column: &str) -> Option<String> {
  row.try_get::<Option<String>>("", column).ok().flatten()
}

fn number(row: &QueryResult, column: &str) -> i64 {
  row.try_get::<i64>("", column).unwrap_or(0)
}
