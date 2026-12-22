//! The one decision of whose a handed-over line is (docs/messages.md, 「The archive」). A room read through a
//! person's own messenger account files the agent's avatar lines and that person's words under one and the same
//! number (docs/receiver.md, 「A room read through a person's account」), so the sender alone can never say whose
//! a line is: the decision reads what is known of the line itself, in the one order below, and the kept row
//! carries its verdict as the agent's name. Every reading that afterwards asks whose a kept line is reads that
//! mark (`docs/wake.md`, 「Who reaches the session」), never a sender's number.

use bmo_chat_client::ChatVoice;
use receiver_ports::web::Web;
use sea_orm::DatabaseConnection;

use super::{Context, Inbound, NotReceived, Receiver, Room};
use crate::one;
use crate::roads::Road;
use crate::roads::added;
use crate::roads::added::voice_key;
use crate::store::Fault;

/// The key an account's record identity stands under, beside an agent's name (docs/receiver.md, 「Console rooms
/// and accounts」).
const ACCOUNT_KEY: &str = "account:";

/// How the record's numbered people from other servers stand under their user ids.
pub const REMOTE_PERSON: &str = "federation:account:";

/// Whether a line handed over to the receiver is one of the agent's own, in this order:
///
/// - a line that came in on the record road — put in on the console, or by a program, for a person — is that
///   person's, whatever it begins with and whatever the room's identity is; the name tag is read on lines a chat
///   service hands over, never on these;
/// - a line standing under no sender at all is one the chat service put in the room itself and nobody's words;
/// - a line a chat service read in the agent's avatar voice is the agent's where it stands under a number the
///   road files an agent's words under: the room's identity, or the number this road gave one of the platform's
///   agents. No voice decides on its own, for a service that reads every line of a person's account in that voice
///   says nothing of who spoke, and a line under any other number is whoever's messenger numbered it, whatever
///   voice it came in;
/// - a line standing under the room's identity — the number the room's road files the agent's words under
///   (`docs/receiver.md`, 「Identity, and whose account acts」) — is the agent's, its name tag among the registered
///   agents' being its mark; where the line was read through a person's own account, that identity is the number
///   of the account it was read through, and the line stays the agent's only where this road gave that number to
///   one of the platform's registered agents or the road speaks in the room with an account of its own
///   (`docs/receiver.md`, 「A room read through a person's account」), and is that person's every other time;
/// - a line standing under any other number is the agent's where that number is the one this road gave one of the
///   platform's agents, and otherwise whoever's messenger numbered it, which is a person's.
///
/// A name tag is read on a line under the identity alone: the tag marks which agent's words a line under that
/// number holds, and a tag typed by a member of a group, or by a stranger, marks nothing.
///
/// Whose a line read through a person's account is is asked of the road, never of a list of numbers: the receiver
/// keeps no list of people, and a person whose number is linked nowhere is a person in such a room like every
/// other.
pub async fn is_agents_own(
  receiver: &Receiver,
  inbound: &Inbound,
  context: &Context,
  room: Room,
) -> Result<bool, NotReceived> {
  // 1. The record's own road carries a person's words and none else: the agent's lines stand in the record from
  //    its own sends and the receiver's own lines, never from a hand-over here.
  // A federated room hands over its people's words likewise: this server's own lines never come back.
  if matches!(Road::of(&inbound.via), Road::Record | Road::Federation) {
    return Ok(false);
  }

  let Some(sender) = inbound.sender_id else {
    // 2. A line the chat service put in its own room carries no sender and says nothing of its own.
    return Ok(false);
  };

  // 3. The avatar voice is the agent speaking in behind a person's account, read where the line also stands
  //    under a number the road files an agent's words under. The voice alone decides nothing: a service that
  //    hands over every line it reads through a person's account in that voice tells nothing of its own with it,
  //    and a member's line under the member's own number stays theirs however the service read it.
  if inbound.mode.as_deref().is_some_and(|voice| Some(voice) == avatar_voice().as_deref())
    && (Some(sender) == room.identity || agent_of_number(receiver, &inbound.via, sender).await?.is_some())
  {
    return Ok(true);
  }

  if Some(sender) == room.identity {
    // 4. The name tag is the chat service's mark of an agent's line, read where the line stands under the number
    //    the agent's words go under there, and nowhere a member of a room could borrow it.
    let tags = super::wake::agents::name_tags(receiver).await;
    let typed = context.spoken_text.as_deref().unwrap_or(&inbound.text);

    if super::wake::agents::tag_beginning(&tags, typed).is_some() {
      return Ok(true);
    }

    // 5. A line read through a person's account stands under the number that account speaks the room under, which
    //    is the account's own where the road has no account of its own in the room and is that person's number.
    //    Such a line is the agent's only where this road filed one of the platform's agents under that number, or
    //    where the road speaks in the room with an account of its own; every other line under it is the person's,
    //    whoever their number is known to.
    if inbound.reader_account.is_some() {
      return Ok(
        agent_of_number(receiver, &inbound.via, sender).await?.is_some()
          || added::speaks_in_its_own_account(receiver.roads(), &inbound.via, inbound.chat_id).await?,
      );
    }

    // 6. Else the room's own number is the number of the agent's own voice, the account the road sends through
    //    where the service reads the room with one of its own, and the lines that voice speaks there stay the
    //    agent's however the room was read.
    return Ok(true);
  }

  // 7. Any other number is the agent's where this road gave it to one of the platform's agents — a room with
  //    several answerers files each under the number its own account has there — and a person's everywhere else.
  Ok(agent_of_number(receiver, &inbound.via, sender).await?.is_some())
}

/// The voice key of the agent's avatar voice, as rows and hand-overs name it.
pub fn avatar_voice() -> Option<String> {
  voice_key(ChatVoice::HumanAvatar)
}

/// The voice key of the person's own voice, which a room is never answered by.
pub fn reader_voice() -> Option<String> {
  voice_key(ChatVoice::HumanReader)
}

/// Whether a number is one a person speaks under: the deployment's owner's own number, a number the record holds
/// as an account's identity, or a sender the web unit links to a user — the readings of a person the receiver has
/// by name, to which an agent's own number answers none. The mending of misfiled rows asks it of a kept row
/// (`docs/messages.md`, 「The archive」), which holds no hand-over to ask the road about; the decision of whose a
/// line being handed over is never asks a number of this list, since a person whose number is linked nowhere is
/// still a person. A messenger number none of the three names is no person's number to the receiver, which holds
/// no route of its own for which number an account it reads through stands under on that chat service.
pub async fn a_persons_number(receiver: &Receiver, number: i64) -> Result<bool, Fault> {
  Ok(persons_number_reading(receiver, number).await?.unwrap_or(false))
}

/// Whether a number reads as a person's the way `a_persons_number` reads it, none where the web unit could not be
/// asked and nothing else named the number: a writer that must never take a person's number for an agent's waits
/// on that answer.
pub async fn persons_number_reading(receiver: &Receiver, number: i64) -> Result<Option<bool>, Fault> {
  persons_reading(receiver.db(), receiver.deployment().owner_id, receiver.units().web.as_ref(), number)
    .await
}

/// The reading `persons_number_reading` makes, of the parts it reads: the deployment's owner's number, the record,
/// and the web unit.
pub async fn persons_reading(
  db: &DatabaseConnection,
  owner: i64,
  web: &dyn Web,
  number: i64,
) -> Result<Option<bool>, Fault> {
  if number == owner {
    return Ok(Some(true));
  }

  let held = one(
    db,
    r#"SELECT 1 AS "one" FROM "provider_users" WHERE "user_id" LIKE $1 AND "sender_id" = $2 LIMIT 1"#,
    vec![format!("{ACCOUNT_KEY}%").into(), number.into()],
  )
  .await?;

  if held.is_some() {
    return Ok(Some(true));
  }

  // A person of another server of a federated room.
  let remote = one(
    db,
    r#"SELECT 1 AS "one" FROM "provider_users" WHERE "user_id" LIKE $1 AND "sender_id" = $2 LIMIT 1"#,
    vec![format!("{REMOTE_PERSON}%").into(), number.into()],
  )
  .await?;

  if remote.is_some() {
    return Ok(Some(true));
  }

  Ok(
    web
      .user_of_sender(number)
      .await
      .ok()
      .map(|user| user.is_some_and(|user| !user.trim().is_empty())),
  )
}

/// Which registered agent a road files its words under `number`, where it gave that agent the number
/// (`docs/store.md`, 「The tables」: one number stands under one user id of one chat service, so a person
/// never wears an agent's number on the road they both speak in). None where the road gave the number to
/// nobody, or to a person, or to a name the agency no longer registers.
pub async fn agent_of_number(receiver: &Receiver, via: &str, number: i64) -> Result<Option<String>, Fault> {
  let held = one(
    receiver.db(),
    r#"SELECT "user_id" FROM "provider_users" WHERE "provider" = $1 AND "sender_id" = $2 LIMIT 1"#,
    vec![via.into(), number.into()],
  )
  .await?;
  let Some(user_id) = held.and_then(|row| row.try_get::<String>("", "user_id").ok()) else {
    return Ok(None);
  };

  Ok(
    super::wake::agents::name_tags(receiver)
      .await
      .into_iter()
      .find(|(agent, _)| *agent == user_id)
      .map(|(agent, _)| agent),
  )
}
