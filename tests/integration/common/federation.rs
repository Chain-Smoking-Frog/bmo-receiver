//! A server of federated rooms for a test: a receiver on a database and a data root of its own, answering other
//! servers over HTTP at a loopback address, with the stand-in units around it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::{
  Router, extract::Request, http::StatusCode, middleware, middleware::Next, response::IntoResponse,
};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::federation::{Federation, outbox, store};
use bmo_receiver::now_ms;
use bmo_receiver::receiver::Receiver;
use bmo_receiver::routes::routes;
use federation::ids::{ServerName, UserId};
use tempfile::TempDir;

use crate::integration::common::Scratch;
use crate::integration::common::queue::{TOKEN, as_console};
use crate::integration::common::units::{Standing, standing};

pub struct Server {
  _scratch: Scratch,
  pub data: TempDir,
  pub standing: Standing,
  pub receiver: Receiver,
  pub name: ServerName,
  /// While set, every request to it is answered 503.
  pub away: Arc<AtomicBool>,
}

pub async fn server() -> Server {
  let scratch = Scratch::unseeded().await;
  let data = tempfile::tempdir().unwrap();
  let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await.unwrap();
  let name: ServerName = listener.local_addr().unwrap().to_string().parse().unwrap();
  let federation = Federation::new(name.clone(), true, data.path().join("federation"));
  let mut standing = standing(scratch.db(), DataRoot::new(data.path()), vec![]);
  let receiver = standing.receiver.clone().in_federation(federation);
  standing.receiver = receiver.clone();
  let away = Arc::new(AtomicBool::new(false));
  let switch = away.clone();
  let gate = move |request: Request, next: Next| {
    let away = switch.load(Ordering::SeqCst);
    async move {
      match away {
        true => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        false => next.run(request).await,
      }
    }
  };
  let app = Router::new()
    .nest("/api", routes(receiver.clone(), as_console(TOKEN)))
    .layer(middleware::from_fn(gate));
  tokio::spawn(async move { axum::serve(listener, app).await });

  Server {
    _scratch: scratch,
    data,
    standing,
    receiver,
    name,
    away,
  }
}

impl Server {
  pub fn federation(&self) -> &Federation {
    self.receiver.federation().unwrap()
  }

  pub fn account(&self, account: i64) -> UserId {
    UserId::account(account, self.name.clone()).unwrap()
  }

  pub async fn sends(&self, now: i64) {
    outbox::tick(&self.receiver, now).await.unwrap();
  }

  /// Sends what waits for the other servers now.
  pub async fn delivers(&self) {
    self.sends(now_ms()).await;
  }

  pub async fn waiting(&self, to: &Server) -> usize {
    store::waiting(self.receiver.db(), &to.name, 100).await.unwrap().len()
  }
}
