//! One room out of a set of events, the same for every server that holds the same set.
//!
//! The events are ordered by `prev`; concurrent ones stand by power before the rest, then by the sender's role,
//! then by id, and no clock is read. An event counts where its signature holds and the state folded from the
//! counting events before it permits it. Removal is strong: a kick takes back every concurrent event of its
//! target, a revoke or a dismissal those its target could not have sent without what was taken, and a
//! revoke_invite the concurrent joins on its token. Removals do not take each other back, and neither is a room
//! key taken back. A claim of succession is void where the owner it claims against sent an event it had not
//! seen.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::Error;
use crate::events::{Event, Kind, RedactContent};
use crate::ids::{EventId, RoomId, ServerName, UserId};
use crate::keys::PublicKey;
use crate::state::{Content, Deed, State};
use crate::tokens::TokenId;

/// The most passes over the room before what is taken back is settled as everything any pass took back.
const PASSES: usize = 16;

/// What a set of events comes to.
#[derive(Debug)]
pub struct Resolution {
  pub state: State,
  /// Every event whose ancestors are all at hand, in the room's order.
  pub order: Vec<EventId>,
  /// The messages that count and were not redacted, in the room's order.
  pub messages: Vec<EventId>,
  valid: BTreeSet<EventId>,
  authentic: BTreeSet<EventId>,
}

impl Resolution {
  /// Whether a server keeps an event, counting or not: it and every event before it are signed under a key the
  /// room has held for their server, a join also countersigned under one. This only widens as events arrive, so
  /// servers that hold different views still come to hold the same events.
  pub fn is_authentic(&self, id: &EventId) -> bool {
    self.authentic.contains(id)
  }

  /// Whether an event counts.
  pub fn is_valid(&self, id: &EventId) -> bool {
    self.valid.contains(id)
  }
}

/// A set of bits, kept without a trailing empty word so that equal sets compare equal.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Bits(Vec<u64>);

impl Bits {
  fn insert(&mut self, bit: usize) {
    if self.0.len() <= bit / 64 {
      self.0.resize(bit / 64 + 1, 0);
    }
    self.0[bit / 64] |= 1 << (bit % 64);
  }

  fn contains(&self, bit: usize) -> bool {
    self.0.get(bit / 64).is_some_and(|word| word & (1 << (bit % 64)) != 0)
  }

  fn extend(&mut self, other: &Bits) {
    self.0.resize(self.0.len().max(other.0.len()), 0);
    for (word, more) in self.0.iter_mut().zip(&other.0) {
      *word |= more;
    }
  }

  /// The bits `other` holds too.
  fn and(&self, other: &Bits) -> Bits {
    let mut both = Bits(self.0.iter().zip(&other.0).map(|(left, right)| left & right).collect());
    both.trim();
    both
  }

  fn trim(&mut self) {
    while self.0.last() == Some(&0) {
      self.0.pop();
    }
  }

  fn highest(&self) -> Option<usize> {
    self.0.last().map(|word| self.0.len() * 64 - 1 - word.leading_zeros() as usize)
  }
}

struct Node<'a> {
  id: EventId,
  /// The copies of the event, which may differ in their signatures alone.
  copies: Vec<&'a Event>,
  content: Content,
  prev: Vec<usize>,
  /// `None` where `auth` names something that is no ancestor.
  auth: Option<Vec<usize>>,
  /// Its bit among the events that carry power, where it is one.
  power: Option<usize>,
  /// The power events among its ancestors.
  past: Bits,
  verified: RefCell<BTreeMap<PublicKey, bool>>,
}

impl Node<'_> {
  fn kind(&self) -> Kind {
    self.copies[0].body.kind
  }

  fn sender(&self) -> &UserId {
    &self.copies[0].body.sender
  }

  fn signed_by(&self, key: &PublicKey) -> bool {
    *self
      .verified
      .borrow_mut()
      .entry(*key)
      .or_insert_with(|| self.copies.iter().any(|copy| copy.verify(key).is_ok()))
  }

  fn countersigned_in(&self, state: &State) -> bool {
    self.copies.iter().any(|copy| {
      copy.accepted_by.as_ref().is_some_and(|accepted| {
        state.current_servers().contains(&accepted.server)
          && state
            .servers
            .get(&accepted.server)
            .is_some_and(|keys| copy.verify_acceptance(&keys.signing).is_ok())
      })
    })
  }

  fn token(&self) -> Option<TokenId> {
    match &self.content {
      Content::Join(join) => join.token.as_ref().map(|token| token.claims.token_id),
      _ => None,
    }
  }
}

/// One pass's judgement of each event.
#[derive(Default)]
struct Pass {
  /// Permitted and signed, whether or not a removal took it back.
  allowed: Vec<bool>,
  valid: Vec<bool>,
  /// The valid power events.
  power: Bits,
  used_tokens: BTreeSet<TokenId>,
}

struct Graph<'a> {
  room: RoomId,
  nodes: Vec<Node<'a>>,
  at: BTreeMap<EventId, usize>,
  /// The node of each power bit.
  powers: Vec<usize>,
  /// The state after each set of power events met so far.
  states: RefCell<BTreeMap<Bits, Rc<State>>>,
}

impl<'a> Graph<'a> {
  fn deed(&self, place: usize) -> Deed<'_> {
    let node = &self.nodes[place];
    Deed {
      id: node.id,
      kind: node.kind(),
      sender: node.sender(),
      content: &node.content,
      place,
    }
  }

  // Every set asked for holds the create event's bit, which the first state is made from.
  fn state(&self, set: &Bits) -> Rc<State> {
    if let Some(state) = self.states.borrow().get(set) {
      return state.clone();
    }
    let highest = set.highest().unwrap_or(0);
    let mut rest = set.clone();
    if let Some(word) = rest.0.get_mut(highest / 64) {
      *word &= !(1 << (highest % 64));
    }
    rest.trim();
    let known = self.states.borrow().get(&rest).cloned();
    let (mut state, from) = match known {
      Some(state) => ((*state).clone(), highest),
      None => {
        let create = &self.nodes[0];
        let Content::Create(keys) = &create.content else {
          unreachable!("the first node is the create event");
        };
        (State::created(self.room, create.sender(), *keys), 1)
      }
    };
    for bit in (from..=highest).filter(|bit| *bit > 0 && set.contains(*bit)) {
      let place = self.powers[bit];
      state.apply(&self.deed(place));
    }
    let state = Rc::new(state);
    self.states.borrow_mut().insert(set.clone(), state.clone());
    state
  }

  /// The state an event is judged in: that of its ancestors which count.
  fn before(&self, place: usize, pass: &Pass) -> Rc<State> {
    self.state(&self.nodes[place].past.and(&pass.power))
  }

  fn permits(&self, state: &State, place: usize) -> bool {
    let node = &self.nodes[place];
    let signed = match &node.content {
      Content::Join(join) => node.signed_by(&join.keys.signing) && node.countersigned_in(state),
      _ => state
        .servers
        .get(node.sender().server())
        .is_some_and(|keys| node.signed_by(&keys.signing)),
    };
    signed && state.permits(&self.deed(place))
  }

  fn judge(&self, place: usize, taken: &[bool], pass: &mut Pass) {
    let node = &self.nodes[place];
    let (allowed, mut valid) = if place == 0 {
      (true, true)
    } else {
      let allowed = self.permits(&self.before(place, pass), place)
        && node.auth.as_ref().is_some_and(|auth| auth.iter().all(|at| pass.valid[*at]));
      (allowed, allowed && !taken.get(place).copied().unwrap_or(false))
    };
    // The first join in the room's order spends the token.
    if valid && let Some(token) = node.token() {
      valid = pass.used_tokens.insert(token);
    }
    pass.allowed.push(allowed);
    pass.valid.push(valid);
    if valid && let Some(bit) = node.power {
      pass.power.insert(bit);
    }
  }

  fn authentic(&self) -> BTreeSet<EventId> {
    let mut keys: BTreeMap<&ServerName, BTreeSet<PublicKey>> = BTreeMap::new();
    let mut held = vec![false; self.nodes.len()];
    for (place, node) in self.nodes.iter().enumerate() {
      let server = node.sender().server();
      let signed = |keys: &BTreeMap<&ServerName, BTreeSet<PublicKey>>| {
        keys.get(server).is_some_and(|known| known.iter().any(|key| node.signed_by(key)))
      };
      if !node.prev.iter().all(|at| held[*at]) {
        continue;
      }
      held[place] = match &node.content {
        Content::Create(created) => {
          keys.entry(server).or_default().insert(created.signing);
          true
        }
        Content::Join(join) => {
          let countersigned = node.copies.iter().any(|copy| {
            copy.accepted_by.as_ref().is_some_and(|accepted| {
              keys
                .get(&accepted.server)
                .is_some_and(|known| known.iter().any(|key| copy.verify_acceptance(key).is_ok()))
            })
          });
          let held = countersigned && node.signed_by(&join.keys.signing);
          if held {
            keys.entry(server).or_default().insert(join.keys.signing);
          }
          held
        }
        Content::ServerKey(rotation) => {
          let held = signed(&keys);
          let known = keys.entry(server).or_default();
          if held && known.iter().any(|key| rotation.verify(server, key).is_ok()) {
            known.insert(rotation.keys.signing);
          }
          held
        }
        _ => signed(&keys),
      };
    }
    self.nodes.iter().zip(held).filter(|(_, held)| *held).map(|(node, _)| node.id).collect()
  }

  fn ancestors(&self, place: usize) -> Vec<bool> {
    let mut found = vec![false; self.nodes.len()];
    let mut next = self.nodes[place].prev.clone();
    while let Some(at) = next.pop() {
      if !found[at] {
        found[at] = true;
        next.extend(&self.nodes[at].prev);
      }
    }
    found
  }

  /// What the removals and the owner's own events of a pass take back.
  fn taken(&self, pass: &Pass) -> Vec<bool> {
    let mut taken = vec![false; self.nodes.len()];
    for (place, node) in self.nodes.iter().enumerate() {
      if pass.valid[place] {
        self.strike(place, pass, &mut taken);
      }
      if pass.allowed[place] && node.kind() == Kind::SuccessionClaim {
        taken[place] |= self.owner_spoke_past(place, pass);
      }
    }
    taken
  }

  fn strike(&self, removal: usize, pass: &Pass, taken: &mut [bool]) {
    let node = &self.nodes[removal];
    let (target, revoked_token) = match &node.content {
      Content::Kick(user) | Content::DismissAdmin(user) => (Some(user), None),
      Content::Revoke(change) => (Some(&change.user), None),
      Content::RevokeInvite(token) => (None, Some(*token)),
      _ => return,
    };
    let Some(bit) = node.power else {
      return;
    };
    let seen = self.ancestors(removal);
    let moderator = self.before(removal, pass).rank(node.sender()) <= 1;
    for (place, other) in self.nodes.iter().enumerate() {
      if place == removal || seen[place] || other.past.contains(bit) {
        continue;
      }
      if let Some(token) = revoked_token {
        if let Content::Join(join) = &other.content
          && join.token.as_ref().is_some_and(|held| {
            held.claims.token_id == token && (moderator || held.claims.issuer == *node.sender())
          })
        {
          taken[place] = true;
        }
        continue;
      }
      let state = self.before(place, pass);
      if other.kind().outlives_removal() || *other.sender() == state.owner {
        continue;
      }
      let sponsor = match &other.content {
        Content::Join(join) => join.owner.as_ref(),
        _ => state.members.get(other.sender()).and_then(|member| member.sponsor.as_ref()),
      };
      let theirs = target == Some(other.sender()) || target == sponsor;
      // A join is judged whoever sends it: it may rest on the target's token or its server's countersignature.
      if !theirs && other.kind() != Kind::Join {
        continue;
      }
      if theirs && node.kind() == Kind::Kick {
        taken[place] = true;
        continue;
      }
      let mut after = (*state).clone();
      after.apply(&self.deed(removal));
      if !self.permits(&after, place) {
        taken[place] = true;
      }
    }
  }

  fn owner_spoke_past(&self, claim: usize, pass: &Pass) -> bool {
    let claimed = self.before(claim, pass);
    let seen = self.ancestors(claim);
    self.nodes.iter().enumerate().any(|(place, node)| {
      place != claim && !seen[place] && pass.valid[place] && *node.sender() == claimed.owner && {
        let state = self.before(place, pass);
        state.reign == claimed.reign && state.owner == claimed.owner
      }
    })
  }

  fn settle(&self, first: Pass) -> Pass {
    let mut pass = first;
    let mut taken = vec![false; self.nodes.len()];
    let mut earlier: Vec<Vec<bool>> = Vec::new();
    loop {
      let next = self.taken(&pass);
      if next == taken {
        return pass;
      }
      earlier.push(taken);
      // Removals that undo what each other rests on go round: what any turn took back stays taken back.
      let round = earlier.iter().position(|seen| *seen == next);
      let last = round.is_some() || earlier.len() >= PASSES;
      taken = next;
      if last {
        for seen in &earlier[round.unwrap_or(0)..] {
          for (now, then) in taken.iter_mut().zip(seen) {
            *now |= then;
          }
        }
      }
      pass = Pass::default();
      for place in 0..self.nodes.len() {
        self.judge(place, &taken, &mut pass);
      }
      if last {
        return pass;
      }
    }
  }

  /// The power events before an event that follows `prev`.
  fn past(&self, prev: &[usize]) -> Bits {
    let mut past = Bits::default();
    for at in prev {
      let node = &self.nodes[*at];
      past.extend(&node.past);
      if let Some(bit) = node.power {
        past.insert(bit);
      }
    }
    past
  }

  /// The node of an event whose ancestors are all in the graph.
  fn node(&self, id: EventId, copies: Vec<&'a Event>) -> Node<'a> {
    let body = &copies[0].body;
    let prev: Vec<usize> = body.prev.iter().map(|prev| self.at[prev]).collect();
    let past = self.past(&prev);
    let power = body.kind.is_power().then_some(self.powers.len());
    let mut node = Node {
      id,
      content: Content::Unread,
      auth: None,
      power,
      past,
      verified: RefCell::default(),
      prev,
      copies,
    };
    let seen: BTreeSet<usize> = {
      let mut found = BTreeSet::new();
      let wanted = !body.auth.is_empty() || body.kind == Kind::Redact;
      let mut next = if wanted { node.prev.clone() } else { Vec::new() };
      while let Some(at) = next.pop() {
        if found.insert(at) {
          next.extend(&self.nodes[at].prev);
        }
      }
      found
    };
    let ancestor = |id: &EventId| self.at.get(id).copied().filter(|at| seen.contains(at));
    node.auth = body.auth.iter().map(ancestor).collect();
    let content = if body.kind == Kind::Redact {
      serde_json::from_value::<RedactContent>(body.content.clone()).ok().map(|redact| {
        let target = ancestor(&redact.event).map(|at| &self.nodes[at]);
        Content::Redact(
          target.filter(|node| node.kind() == Kind::Message).map(|node| node.sender().clone()),
        )
      })
    } else {
      Content::read(body.kind, &body.content)
    };
    match content {
      Some(content) => node.content = content,
      // Content that does not fit its kind never counts.
      None => node.auth = None,
    }
    node
  }
}

/// The room `room` comes to from `events`, given in any order. An event of another room, or one that misses an
/// ancestor, is left out of the order. Fails where the room's create event is not there or does not hold.
pub fn resolve(room: RoomId, events: &[Event]) -> Result<Resolution, Error> {
  let mut copies: BTreeMap<EventId, Vec<&Event>> = BTreeMap::new();
  for event in events {
    if event.room_id() == Ok(room) {
      copies.entry(event.id()?).or_default().push(event);
    }
  }
  let create = EventId(room.0);
  let holds = copies.get(&create).is_some_and(|copies| {
    let body = &copies[0].body;
    body.kind == Kind::Create
      && body.prev.is_empty()
      && body.depth == 0
      && body.origin == *body.sender.server()
      && matches!(Content::read(Kind::Create, &body.content), Some(Content::Create(keys))
        if copies.iter().any(|copy| copy.verify(&keys.signing).is_ok()))
  });
  if !holds {
    return Err(Error::Room);
  }

  let mut children: BTreeMap<EventId, Vec<EventId>> = BTreeMap::new();
  let mut waiting: BTreeMap<EventId, usize> = BTreeMap::new();
  for (id, copies) in &copies {
    let before: BTreeSet<&EventId> = copies[0].body.prev.iter().collect();
    waiting.insert(*id, before.len());
    for prev in before {
      children.entry(*prev).or_default().push(*id);
    }
  }

  let mut graph = Graph {
    room,
    nodes: Vec::new(),
    at: BTreeMap::new(),
    powers: Vec::new(),
    states: RefCell::default(),
  };
  let mut first = Pass::default();
  // Ready events: power before the rest, then the higher role, then the smaller id.
  let mut ready = BTreeSet::from([(false, 0_u8, create)]);
  while let Some((_, _, id)) = ready.pop_first() {
    let Some(found) = copies.remove(&id) else {
      continue;
    };
    let place = graph.nodes.len();
    let node = graph.node(id, found);
    if node.power.is_some() {
      graph.powers.push(place);
    }
    graph.nodes.push(node);
    graph.at.insert(id, place);
    graph.judge(place, &[], &mut first);

    for child in children.get(&id).into_iter().flatten() {
      let Some(left) = waiting.get_mut(child) else {
        continue;
      };
      *left -= 1;
      if *left > 0 {
        continue;
      }
      let body = &copies[child][0].body;
      let prev: Vec<usize> = body.prev.iter().map(|prev| graph.at[prev]).collect();
      let depth = prev.iter().map(|at| graph.nodes[*at].copies[0].body.depth).max();
      if depth.and_then(|depth| depth.checked_add(1)) != Some(body.depth)
        || body.origin != *body.sender.server()
      {
        continue;
      }
      let past = graph.past(&prev);
      let rank = graph.state(&past.and(&first.power)).rank(&body.sender);
      ready.insert((!body.kind.is_power(), rank, *child));
    }
  }

  let pass = graph.settle(first);
  let state = (*graph.state(&pass.power)).clone();
  let valid_nodes = &pass.valid;
  let counted = |kind: Kind| {
    graph
      .nodes
      .iter()
      .zip(valid_nodes)
      .filter(move |(node, valid)| **valid && node.kind() == kind)
  };
  let redacted: BTreeSet<EventId> = counted(Kind::Redact)
    .filter_map(|(node, _)| {
      serde_json::from_value::<RedactContent>(node.copies[0].body.content.clone()).ok()
    })
    .map(|content| content.event)
    .collect();
  let messages = counted(Kind::Message)
    .map(|(node, _)| node.id)
    .filter(|id| !redacted.contains(id))
    .collect();
  let valid = graph
    .nodes
    .iter()
    .enumerate()
    .filter(|(place, _)| pass.valid[*place])
    .map(|(_, node)| node.id);
  Ok(Resolution {
    state,
    order: graph.nodes.iter().map(|node| node.id).collect(),
    messages,
    valid: valid.collect(),
    authentic: graph.authentic(),
  })
}
