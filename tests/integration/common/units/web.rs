//! The stand-in for the web unit.

use super::*;

/// The web unit: the account model's links a test gives it, and a fixed line rendered as its code and the language asked; nothing else is asked.
pub struct StandInWeb {
  pub users: Mutex<BTreeMap<i64, String>>,
  // The names the web unit says are the administrator's.
  pub admins: Mutex<BTreeSet<String>>,
  // The relation tuples its relation store holds, exactly as written.
  pub relations: Mutex<BTreeSet<Relation>>,
  // Whether it serves no relation route yet, answering each 404 as a web unit before them does.
  pub relations_unserved: Mutex<bool>,
  // The machine each user's account is bound to, and whether it is attached.
  pub nodes: Mutex<BTreeMap<String, UserNode>>,
  // The users whose machine standing it does not answer.
  pub unread_nodes: Mutex<BTreeSet<String>>,
  // Each (head, user) where the head heads the user's unit.
  pub heads: Mutex<BTreeSet<(String, String)>>,
  // Each (head, unit) where the head heads the organisation unit.
  pub unit_heads: Mutex<BTreeSet<(String, i64)>>,
  // Whether it answers no sender's user, no user's standing and no unit check, as a web unit restarting does.
  pub down: Mutex<bool>,
  // The organisation units it holds, by number.
  pub organisation: Mutex<BTreeMap<i64, OrganisationUnit>>,
  // The company each user stands in, by the user.
  pub companies: Mutex<BTreeMap<String, i64>>,
  // Each entry its entry check lets through.
  pub entries: Mutex<Vec<EntryCheck>>,
  // The chat services the delegation chain leaves each account a link narrows them for; none for an account whose
  // chain it cannot read.
  pub chat_services: Mutex<BTreeMap<i64, Option<Vec<String>>>>,
  // How many reads of an account's chat services are still answered; every one where a test set no bound.
  pub chat_service_reads: Mutex<Option<usize>>,
  // How often the chat services left to an account were asked for.
  pub chains_asked: std::sync::atomic::AtomicUsize,
  // The messenger account each account set on each chat service, by account and service; none for one whose
  // chain it cannot read.
  pub messenger_accounts: Mutex<BTreeMap<(i64, String), Option<ChatMessengerAccount>>>,
  // Each sender linked to a user, with the user, and word of each link.
  pub linked: Mutex<Vec<(String, i64)>>,
  pub link_heard: tokio::sync::Notify,
  // Whether it answers no sender's user while every other read of it stands.
  pub links_down: std::sync::atomic::AtomicBool,
  // How often it was asked for a sender's user, answered or not.
  pub links_asked: std::sync::atomic::AtomicUsize,
  // Whether an owner itself holds no `admin` on what it owns, as the web unit's store answers; off, the stand-in
  // lets an owner govern what it owns.
  pub owners_ungoverning: std::sync::atomic::AtomicBool,
  // The keys it knows, each the unit it belongs to.
  pub keys: Mutex<BTreeMap<String, String>>,
  // Every list of relations a unit declared to it, and the status it refuses the next declaration with, where it
  // refuses one.
  pub declared: Mutex<Vec<Vec<Designed>>>,
  pub declaration_refused: Mutex<Option<u16>>,
}

impl StandInWeb {
  pub fn new() -> Self {
    StandInWeb {
      users: Mutex::default(),
      admins: Mutex::default(),
      relations: Mutex::default(),
      relations_unserved: Mutex::default(),
      nodes: Mutex::default(),
      unread_nodes: Mutex::default(),
      heads: Mutex::default(),
      unit_heads: Mutex::default(),
      down: Mutex::default(),
      organisation: Mutex::default(),
      companies: Mutex::default(),
      entries: Mutex::default(),
      chat_services: Mutex::default(),
      chat_service_reads: Mutex::default(),
      chains_asked: std::sync::atomic::AtomicUsize::new(0),
      messenger_accounts: Mutex::default(),
      linked: Mutex::default(),
      link_heard: tokio::sync::Notify::new(),
      links_down: std::sync::atomic::AtomicBool::new(false),
      links_asked: Default::default(),
      owners_ungoverning: std::sync::atomic::AtomicBool::new(false),
      keys: Mutex::default(),
      declared: Mutex::default(),
      declaration_refused: Mutex::default(),
    }
  }

  /// A key it knows from now on, belonging to the unit named.
  pub fn keying(&self, key: &str, unit: &str) {
    self.keys.lock().unwrap().insert(key.to_owned(), unit.to_owned());
  }

  /// A unit given a relation on an object from now on: `service:<unit>` holds it, as a declaration gives it.
  pub fn granting(&self, unit: &str, relation: &str, object: &str) {
    self.relating(relations::tuple(format!("service:{unit}"), relation, object));
  }

  // Whether a subject holds a relation on an object as the store reads it: the tuple itself or on the object standing
  // for its kind, a relation implying the weaker (`owner` and `editor` for `viewer`, `owner` for `editor`).
  fn holds_as_written(&self, subject: &str, relation: &str, object: &str) -> bool {
    let wide = object.rsplit_once(':').map(|(kind, _)| format!("{kind}:*"));
    let implied: &[&str] = match relation {
      "viewer" => &["viewer", "editor", "owner"],
      "editor" => &["editor", "owner"],
      other => &[other],
    };

    self.relations.lock().unwrap().iter().any(|held| {
      held.subject == subject
        && implied.contains(&held.relation.as_str())
        && (held.object == object || wide.as_deref() == Some(held.object.as_str()))
    })
  }

  /// An owner governs nothing it owns from now on, as the web unit's store answers: `admin` on what it owns is held
  /// only by whoever governs the owner, while the owner holds `owner` and `editor`.
  pub fn owners_governing_nothing(&self) {
    self.owners_ungoverning.store(true, Ordering::SeqCst);
  }

  /// The messenger account an account set on a chat service from now on, or none where its chain cannot be read.
  pub fn setting_messenger(&self, account: i64, service: &str, set: Option<ChatMessengerAccount>) {
    self.messenger_accounts.lock().unwrap().insert((account, service.to_owned()), set);
  }

  /// The chat services the delegation chain leaves an account from now on, or none where its chain cannot be read.
  pub fn narrowing(&self, account: i64, services: Option<&[&str]>) {
    let services = services.map(|keys| keys.iter().map(|key| (*key).to_owned()).collect());

    self.chat_services.lock().unwrap().insert(account, services);
  }

  /// The next `count` reads of the chat services left to an account are answered, and none after them.
  pub fn answering_chat_services(&self, count: usize) {
    *self.chat_service_reads.lock().unwrap() = Some(count);
  }

  /// One entry its entry check lets through from now on.
  pub fn letting(&self, entry: EntryCheck) {
    self.entries.lock().unwrap().push(entry);
  }

  /// A user placed in a company from now on.
  pub fn placing(&self, user: &str, company: i64) {
    self.companies.lock().unwrap().insert(user.to_owned(), company);
  }

  /// An organisation unit it holds from now on, with the people standing in it.
  pub fn organising(&self, unit: i64, name: &str, people: &[i64]) {
    let held = OrganisationUnit {
      id: unit,
      name: name.to_owned(),
      people: people.to_vec(),
    };

    self.organisation.lock().unwrap().insert(unit, held);
  }

  /// Answering no sender's user, no user's standing and no unit check from now on.
  pub fn going_down(&self) {
    *self.down.lock().unwrap() = true;
  }

  /// Reading no sender's user from now on, while every other read of it answers.
  pub fn linking_nothing(&self) {
    self.links_down.store(true, Ordering::SeqCst);
  }

  /// Every sender's user answered again.
  pub fn linking_again(&self) {
    self.links_down.store(false, Ordering::SeqCst);
  }

  /// The name the web unit answers for as the administrator's, and its relation store holds as a platform
  /// administrator.
  pub fn admin(&self, name: String) {
    self.relations.lock().unwrap().insert(relations::tuple(
      relations::user(&name),
      relations::ADMIN,
      relations::PLATFORM,
    ));
    self.admins.lock().unwrap().insert(name);
  }

  /// One relation its relation store holds from now on.
  pub fn relating(&self, relation: Relation) {
    self.relations.lock().unwrap().insert(relation);
  }

  // The rules the web unit holds for what the receiver and the agency name (a room, a person, a supervisor, an
  // agent): `admin` on it is held by its owners unless they govern nothing ([`Self::owners_governing_nothing`]), by a
  // head of an owner's unit or of an owning unit, and, on what no one owns, by a platform administrator; `editor` by
  // its written owners and editors and by whoever holds `admin`.
  fn derived(&self, asked: &Relation) -> bool {
    if asked.relation == relations::EDITOR && asked.object != relations::PLATFORM {
      let written = self.relations.lock().unwrap().iter().any(|held| {
        held.subject == asked.subject
          && held.object == asked.object
          && (held.relation == relations::OWNER || held.relation == relations::EDITOR)
      });

      return written
        || self.derived(&relations::tuple(
          asked.subject.as_str(),
          relations::ADMIN,
          asked.object.as_str(),
        ));
    }

    if asked.relation != relations::ADMIN || asked.object == relations::PLATFORM {
      return false;
    }

    let Some(account) = asked.subject.strip_prefix("user:") else {
      return false;
    };
    let held = self.relations.lock().unwrap();
    let platform = relations::tuple(asked.subject.as_str(), relations::ADMIN, relations::PLATFORM);
    let owned = held
      .iter()
      .any(|owned| owned.relation == relations::OWNER && owned.object == asked.object);

    if !owned {
      return held.contains(&platform);
    }

    let heads = self.heads.lock().unwrap();
    let unit_heads = self.unit_heads.lock().unwrap();

    held
      .iter()
      .filter(|owned| owned.relation == relations::OWNER && owned.object == asked.object)
      .any(|owned| {
        if let Some(owner) = owned.subject.strip_prefix("user:") {
          (owner == account && !self.owners_ungoverning.load(Ordering::SeqCst))
            || heads.contains(&(account.to_owned(), owner.to_owned()))
        } else if let Some(unit) = owned.subject.strip_prefix("unit:") {
          unit.parse().is_ok_and(|unit: i64| unit_heads.contains(&(account.to_owned(), unit)))
        } else {
          false
        }
      })
  }

  pub fn linking(&self, sender: i64, user: String) {
    self.users.lock().unwrap().insert(sender, user.to_owned());
  }

  /// No account is linked to the sender.
  pub fn unlinking(&self, sender: i64) {
    self.users.lock().unwrap().remove(&sender);
  }
}

impl StandInWeb {
  /// A user's account bound to a machine, attached or not.
  pub fn binding(&self, user: &str, attached: bool) {
    self.nodes.lock().unwrap().insert(
      user.to_owned(),
      UserNode {
        agent: Some(format!("u{user}")),
        attached,
        left: false,
      },
    );
  }

  /// A user's account marked left, bound to no machine.
  pub fn leaving(&self, user: &str) {
    let left = UserNode {
      left: true,
      ..UserNode::default()
    };

    self.nodes.lock().unwrap().insert(user.to_owned(), left);
  }

  /// A user whose machine standing it answers no more.
  pub fn not_answering_node_of(&self, user: &str) {
    self.unread_nodes.lock().unwrap().insert(user.to_owned());
  }
}

// What a web unit that is down answers a call on the path.
fn unserved(path: &str) -> PortFailure {
  PortFailure::Answered {
    url: format!("http://web.invalid/{path}"),
    status: 404,
    answer: None,
  }
}

fn unanswered(path: &str) -> PortFailure {
  PortFailure::Answered {
    url: format!("http://web.invalid/{path}"),
    status: 503,
    answer: None,
  }
}

impl Web for StandInWeb {
  fn user_of_sender(&self, sender: i64) -> BoxFuture<'_, Answer<Option<String>>> {
    self.links_asked.fetch_add(1, Ordering::SeqCst);

    if *self.down.lock().unwrap() || self.links_down.load(Ordering::SeqCst) {
      return Box::pin(async move { Err(unanswered(&format!("senders/{sender}/user"))) });
    }

    let user = self.users.lock().unwrap().get(&sender).cloned();

    Box::pin(async move { Ok(user) })
  }

  fn relation_allowed<'a>(&'a self, relation: &'a Relation) -> BoxFuture<'a, Answer<bool>> {
    if *self.down.lock().unwrap() {
      return Box::pin(async move { Err(unanswered("relations/check")) });
    }

    if *self.relations_unserved.lock().unwrap() {
      return Box::pin(async move { Err(unserved("relations/check")) });
    }

    let direct = self.relations.lock().unwrap().contains(relation);
    let held = direct || self.derived(relation);

    Box::pin(async move { Ok(held) })
  }

  fn relation_holders<'a>(
    &'a self,
    relation: &'a str,
    object: &'a str,
  ) -> BoxFuture<'a, Answer<Vec<String>>> {
    if *self.down.lock().unwrap() {
      return Box::pin(async move { Err(unanswered("relations/subjects")) });
    }

    if *self.relations_unserved.lock().unwrap() {
      return Box::pin(async move { Err(unserved("relations/subjects")) });
    }

    let held = self
      .relations
      .lock()
      .unwrap()
      .iter()
      .filter(|held| held.relation == relation && held.object == object)
      .map(|held| held.subject.clone())
      .collect();

    Box::pin(async move { Ok(held) })
  }

  fn relation_written<'a>(&'a self, relation: &'a Relation) -> BoxFuture<'a, Answer<()>> {
    self.relations.lock().unwrap().insert(relation.clone());

    Box::pin(async { Ok(()) })
  }

  fn relation_removed<'a>(&'a self, relation: &'a Relation) -> BoxFuture<'a, Answer<()>> {
    self.relations.lock().unwrap().remove(relation);

    Box::pin(async { Ok(()) })
  }

  fn caller_verdict<'a>(
    &'a self,
    key: &'a str,
    relation: &'a str,
    object: &'a str,
    acting_for: Option<&'a str>,
  ) -> BoxFuture<'a, Answer<Verdict>> {
    if *self.down.lock().unwrap() {
      return Box::pin(async move { Err(unanswered("callers/check")) });
    }

    let caller = self.keys.lock().unwrap().get(key).cloned();
    let holds = caller.as_ref().is_some_and(|caller| {
      let service = format!("service:{caller}");

      match acting_for {
        None => self.holds_as_written(&service, relation, object),
        Some(person) => {
          let id = person.strip_prefix("user:").unwrap_or_default();
          let acts = self.holds_as_written(&service, "act_for", &format!("receiver/user:{id}"));

          acts && self.holds_as_written(person, relation, object)
        }
      }
    });

    Box::pin(async move { Ok(Verdict { caller, holds }) })
  }

  fn declare_designed<'a>(
    &'a self,
    _key: &'a str,
    lines: &'a [Designed],
    _pause: Duration,
  ) -> BoxFuture<'a, Result<(), Declined>> {
    if let Some(status) = *self.declaration_refused.lock().unwrap() {
      return Box::pin(async move {
        Err(Declined::Answered {
          status,
          said: "refused".to_owned(),
        })
      });
    }

    self.declared.lock().unwrap().push(lines.to_vec());

    Box::pin(async { Ok(()) })
  }

  fn senders_of_user<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<Vec<i64>>> {
    let linked = self
      .users
      .lock()
      .unwrap()
      .iter()
      .filter(|(_, one)| one.as_str() == user)
      .map(|(sender, _)| *sender)
      .collect::<Vec<i64>>();

    Box::pin(async move { Ok(linked) })
  }

  fn render<'a>(&'a self, line: &'a Render) -> BoxFuture<'a, Answer<String>> {
    Box::pin(async move { Ok(format!("{} in {}", line.code, line.language)) })
  }

  fn node_of<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<UserNode>> {
    if self.unread_nodes.lock().unwrap().contains(user) {
      return Box::pin(async move {
        Err(PortFailure::Answered {
          url: format!("http://web.invalid/users/{user}/node"),
          status: 503,
          answer: None,
        })
      });
    }

    let node = self.nodes.lock().unwrap().get(user).cloned().unwrap_or_default();

    Box::pin(async move { Ok(node) })
  }

  fn organisation_unit(&self, unit: i64) -> BoxFuture<'_, Answer<Option<OrganisationUnit>>> {
    let held = self.organisation.lock().unwrap().get(&unit).cloned();

    Box::pin(async move { Ok(held) })
  }

  fn company_of<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<Option<i64>>> {
    let company = self.companies.lock().unwrap().get(user).copied();

    Box::pin(async move { Ok(company) })
  }

  fn entry_allowed<'a>(&'a self, entry: &'a EntryCheck) -> BoxFuture<'a, Answer<bool>> {
    if *self.down.lock().unwrap() {
      return Box::pin(async move { Err(unanswered("checks/entry")) });
    }

    let allowed = self.entries.lock().unwrap().contains(entry);

    Box::pin(async move { Ok(allowed) })
  }

  fn chat_services_of(&self, account: i64) -> BoxFuture<'_, Answer<Offered>> {
    self.chains_asked.fetch_add(1, Ordering::SeqCst);

    let answered = match self.chat_service_reads.lock().unwrap().as_mut() {
      Some(0) => false,
      Some(left) => {
        *left -= 1;
        true
      }
      None => true,
    };
    let answer = match self.chat_services.lock().unwrap().get(&account).cloned() {
      _ if !answered => Err(unanswered("chain/kinds/chat.services/resolve")),
      None => Ok(Offered::Unnarrowed),
      Some(Some(keys)) => Ok(Offered::Keys(keys)),
      Some(None) => Err(unanswered("chain/kinds/chat.services/resolve")),
    };

    Box::pin(async move { answer })
  }

  fn link_sender<'a>(&'a self, user: &'a str, sender: i64) -> BoxFuture<'a, Answer<()>> {
    self.linked.lock().unwrap().push((user.to_owned(), sender));
    self.link_heard.notify_one();

    Box::pin(async { Ok(()) })
  }

  // Every account it knows: each platform administrator, each account a messenger account is set for and each user
  // it holds.
  fn users(&self) -> BoxFuture<'_, Answer<Vec<String>>> {
    if *self.down.lock().unwrap() {
      return Box::pin(async move { Err(unanswered("users")) });
    }

    let mut users: BTreeSet<String> = self.admins.lock().unwrap().iter().cloned().collect();

    users.extend(self.messenger_accounts.lock().unwrap().keys().map(|(account, _)| account.to_string()));
    users.extend(self.users.lock().unwrap().values().cloned());

    Box::pin(async move { Ok(users.into_iter().collect()) })
  }

  fn messenger_account_of<'a>(
    &'a self,
    account: i64,
    service: &'a str,
  ) -> BoxFuture<'a, Answer<Option<ChatMessengerAccount>>> {
    let answer = match self.messenger_accounts.lock().unwrap().get(&(account, service.to_owned())).cloned()
    {
      None => Ok(None),
      Some(Some(set)) => Ok(Some(set)),
      Some(None) => Err(unanswered("chain/kinds/chat.service.account/resolve")),
    };

    Box::pin(async move { answer })
  }
}
