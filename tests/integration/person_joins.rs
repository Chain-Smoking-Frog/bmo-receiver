//! One person's senders told to the brain (`docs/receiver.md`, 「One person's senders in the brain」).

use bmo_receiver::person_joins::pass;

use crate::integration::common::Scratch;
use crate::integration::common::queue::stood;
use crate::integration::common::units::{OWNER, OWNERS_ACCOUNT};

#[tokio::test]
async fn every_person_with_two_senders_is_told_to_the_brain_the_owners_own_number_first() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;
  let web = front.standing.web.clone();
  let brain = front.standing.brain.clone();

  web.linking(7, OWNERS_ACCOUNT.to_string());
  web.linking(100, "55".to_owned());
  web.linking(200, "55".to_owned());
  web.linking(300, "56".to_owned());
  pass(&front.standing.receiver).await;

  let owner = vec![OWNER.to_string(), "7".to_owned()];
  let two = vec!["100".to_owned(), "200".to_owned()];
  let joins = brain.joins();

  assert_eq!(joins[0], owner);
  assert_eq!(sorted(joins[1].clone()), two);
  assert_eq!(joins.len(), 2, "a person with one sender is not told: {joins:?}");

  web.linking(400, "56".to_owned());
  pass(&front.standing.receiver).await;

  let joins: Vec<Vec<String>> = brain.joins().into_iter().map(sorted).collect();

  assert!(
    joins.contains(&vec!["300".to_owned(), "400".to_owned()]),
    "a link made since is told: {joins:?}"
  );
}

fn sorted(mut keys: Vec<String>) -> Vec<String> {
  keys.sort();
  keys
}
