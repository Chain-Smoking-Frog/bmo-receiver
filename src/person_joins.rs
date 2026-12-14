//! One person's senders told to the brain (docs/receiver.md, 「One person's senders in the brain」): the web unit
//! knows which senders are one person's and the brain calls no unit, so the receiver reads every person's senders
//! and tells the brain they are one, again and again, which also covers a link or a brain made since.

use std::time::Duration;

use receiver_policy::person_joins::PERSON_JOINS;

use crate::receiver::Receiver;

/// Every person with two senders or more told to the brain once, the owner's own number first among his.
pub async fn pass(receiver: &Receiver) {
  let Some(brain) = receiver.units().brain.clone() else { return };
  let people = match receiver.roads().people().await {
    Ok(people) => people,
    Err(why) => return eprintln!("bmo-receiver: no person's senders were joined in the brain: {why}"),
  };

  for account in people {
    let mut senders = match receiver.units().web.senders_of_user(&account.to_string()).await {
      Ok(senders) => senders,
      Err(why) => {
        eprintln!("bmo-receiver: the senders of account {account} were not joined in the brain: {why}");
        continue;
      }
    };

    if senders.len() < 2 {
      continue;
    }

    // The subject under the first key is the one that stands.
    senders.sort_by_key(|sender| *sender != receiver.owner_id());

    let keys: Vec<String> = senders.iter().map(i64::to_string).collect();

    match brain.join_person(&keys).await {
      Ok(joined) if joined == Default::default() => {}
      Ok(joined) => println!(
        "bmo-receiver: the brain joined the senders of account {account}: {} subjects merged, {} links, {} keys",
        joined.subjects, joined.subject_links, joined.keys
      ),
      Err(why) => {
        eprintln!("bmo-receiver: the senders of account {account} were not joined in the brain: {why}")
      }
    }
  }
}

/// The clock every person's senders are told again by, from the start on.
pub fn keep(receiver: Receiver) {
  tokio::spawn(async move {
    loop {
      pass(&receiver).await;
      tokio::time::sleep(Duration::from_secs(PERSON_JOINS.again_seconds.max(1))).await;
    }
  });
}
