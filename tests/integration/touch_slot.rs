//! `receiver/touch`: whoever fills it told of the receiver as it appears, and nothing called while nobody does.

use std::sync::Arc;

use bmo_receiver::data_root::DataRoot;
use bmo_receiver::service_start::{Told, tell_touch};
use receiver_ports::touch::Touch;

use crate::integration::common::Scratch;
use crate::integration::common::units::{StandInTouch, standing};

#[tokio::test]
async fn an_empty_slot_is_not_called_and_each_filler_that_appears_is_told_once() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let front = standing(scratch.db(), DataRoot::new(data.path()), vec![]);
  let receiver = front.receiver.clone();
  let mut told = Told::default();
  let tell = async |told: &mut Told| tell_touch(&receiver, "receiver", "http://r/touch/ping", told).await;

  front.touch_slot.empty();
  tell(&mut told).await;

  assert!(front.touch.registered.lock().unwrap().is_empty());

  front.touch_slot.fill("first", front.touch.clone() as Arc<dyn Touch>);
  tell(&mut told).await;
  tell(&mut told).await;

  assert_eq!(front.touch.registered.lock().unwrap().len(), 1, "told once, without a restart");
  assert_eq!(front.touch.targets.lock().unwrap().len(), 1);

  let next = Arc::new(StandInTouch::new());

  front.touch_slot.fill("second", next.clone() as Arc<dyn Touch>);
  tell(&mut told).await;

  assert_eq!(next.registered.lock().unwrap().len(), 1, "another filler is told anew");
}
