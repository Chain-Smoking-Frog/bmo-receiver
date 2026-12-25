//! A slot's filler reached: none where nothing fills it, and no call offered again to one the slot no longer names.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::routing::get;
use bmo_app_attach::{Account, Slots};
use receiver_ports::PortFailure;
use receiver_ports::slots::{AttachedSlot, Filled};
use receiver_ports::touch::{HttpTouch, Touch};
use serde_json::json;

#[tokio::test]
async fn a_call_on_a_filler_that_left_the_slot_ends_instead_of_being_offered_for_ever() {
  // Nothing listens where the filler says it is.
  let gone = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
  let reads = Arc::new(AtomicUsize::new(0));
  let counted = reads.clone();
  let account = axum::Router::new().route(
    "/attachments",
    get(move || {
      let filled = counted.fetch_add(1, Ordering::SeqCst) == 0;
      let attachments = match filled {
        true => vec![json!({
          "service": "toucher", "address": format!("http://{gone}"), "name": { "en": "Toucher" }, "icon": "i",
          "fills": [{ "slot": "receiver/touch" }],
        })],
        false => vec![],
      };

      std::future::ready(axum::Json(json!({ "attachments": attachments })))
    }),
  );
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, account).await });

  let slots = Slots::new(Account::new(&address, "token", "key")).reusing(Duration::ZERO);
  let slot = AttachedSlot::new(Some((Arc::new(slots), "key".to_owned())), "receiver/touch", |caller| {
    Arc::new(HttpTouch::with_caller(caller)) as Arc<dyn Touch>
  })
  .offering_every(Duration::from_millis(1));
  let filler = slot.filler().await.expect("the slot is filled");

  assert!(matches!(
    filler.port.register("receiver", "http://r/touch/ping").await,
    Err(PortFailure::Unreachable { .. })
  ));
  assert!(slot.filler().await.is_none(), "nothing fills it now");
}
