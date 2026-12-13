//! The road a port's calls take: the unit's socket where one answers beside its port on this machine,
//! its address everywhere else (`docs/boundary-api.md`, 「Calls the receiver makes」).

use axum::Router;
use axum::routing::get;
use receiver_ports::{Caller, Peer};
use serde_json::Value;

/// A router saying which road answered it, for a route every port's read can be made against.
fn road(said: &'static str) -> Router {
  Router::new().route("/road", get(move || async move { axum::Json(serde_json::json!({ "by": said })) }))
}

/// A caller of the address, with no token, since the road is not about the credential.
fn caller(base: &str) -> Caller {
  Caller::new(&Peer {
    base: base.to_owned(),
    token: String::new(),
    old_token: None,
  })
}

async fn answered_by(base: &str) -> String {
  let answered: Value = caller(base).get(&["road"], &[]).await.expect("the unit answered");
  answered["by"].as_str().expect("the answer named its road").to_owned()
}

#[tokio::test]
async fn a_call_to_a_unit_with_a_socket_beside_its_port_is_answered_on_that_socket() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let sockets = bmo_app_transport::beside(&listener);
  let held = sockets.into_iter().next().expect("the socket beside the port");
  // The road is answered by the listener, the path kept by its standing: the test serves on the
  // one and clears the other when its own assertions have run.
  let (on_socket, standing) = held.into_parts();
  let over_address = tokio::spawn(async move { axum::serve(listener, road("address")).await });
  let over_socket = tokio::spawn(async move { axum::serve(on_socket, road("socket")).await });

  let said = answered_by(&base).await;

  assert_eq!(said, "socket", "the port's call reached the unit by its socket");
  over_address.abort();
  over_socket.abort();
  drop(standing);
}

#[tokio::test]
async fn a_call_to_a_unit_with_no_socket_beside_its_port_is_answered_on_its_address() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  if let Some(standing) = bmo_app_transport::path_for(&base) {
    let _ = std::fs::remove_file(standing);
  }
  let over_address = tokio::spawn(async move { axum::serve(listener, road("address")).await });

  let said = answered_by(&base).await;

  assert_eq!(said, "address", "with no socket the address carries the call");
  over_address.abort();
}

/// The chat services the configuration lists are called on the same road as every other peer
/// (`docs/boundary-api.md`, "Calls the receiver makes").
#[tokio::test]
async fn a_chat_service_with_a_socket_beside_its_port_is_called_on_that_socket() {
  use receiver_ports::chat::ChatServices;

  let answered = |version: &'static str| {
    axum::Router::new().route(
      "/health",
      axum::routing::get(move || async move {
        axum::Json(serde_json::json!({ "ready": true, "version": version }))
      }),
    )
  };

  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let standing = bmo_app_transport::beside(&listener)
    .into_iter()
    .next()
    .expect("the socket beside the port");
  let (on_socket, held) = standing.into_parts();
  let over_address = tokio::spawn(async move { axum::serve(listener, answered("address")).await });
  let over_socket = tokio::spawn(async move { axum::serve(on_socket, answered("socket")).await });

  let mut peers = std::collections::BTreeMap::new();
  peers.insert(
    "road-test".to_owned(),
    Peer {
      base: base.clone(),
      token: String::new(),
      old_token: None,
    },
  );
  let services = ChatServices::from_peers(&peers, &std::env::temp_dir());
  let health = services
    .road("road-test")
    .expect("the road stands")
    .health()
    .await
    .expect("the provider answered");
  assert_eq!(health.version, "socket", "the provider was called by its socket");

  // Once the socket goes, a client built after it is back on the address.
  over_socket.abort();
  drop(held);
  let mut plain_peers = std::collections::BTreeMap::new();
  plain_peers.insert(
    "road-test".to_owned(),
    Peer {
      base,
      token: String::new(),
      old_token: None,
    },
  );
  let plain = ChatServices::from_peers(&plain_peers, &std::env::temp_dir());
  let health = plain
    .road("road-test")
    .expect("the road stands")
    .health()
    .await
    .expect("the provider answered");
  assert_eq!(health.version, "address", "with no socket the address carries the call");

  over_address.abort();
}
