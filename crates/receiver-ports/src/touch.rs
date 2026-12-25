//! The port of `receiver/touch`, filled by whoever keeps the cache warm: the receiver registered as a consumer with its hook, and its chat touch registered
//! as a target (`docs/boundary-api.md`, 「The touch slot」;
//! the keeper's `docs/api.md`). The bodies are the keeper's published shapes: camelCase keys, epoch milliseconds,
//! and the bearer token the configuration holds for it, as every route takes.

use futures_util::future::BoxFuture;
use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::http::{Answer, Caller, Peer};

/// A target as the consumer registers or restates it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
  pub kind: String,
  pub label: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub subject_name: Option<String>,
  pub rank: i64,
  pub idle_ms: i64,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub ttl_ms: Option<i64>,
  pub margin_ms: i64,
  pub ping_bound_ms: i64,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub group_name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub warm_by_default: Option<bool>,
  pub failure_touches: bool,
  pub honours_idle_override: bool,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub used_at: Option<i64>,
}

/// Every call the receiver makes on the cache keeper.
pub trait Touch: Send + Sync {
  /// The consumer registered, or its hook moved.
  fn register<'a>(&'a self, consumer: &'a str, url: &'a str) -> BoxFuture<'a, Answer<()>>;

  /// A target registered or restated.
  fn target<'a>(
    &'a self,
    consumer: &'a str,
    target: &'a str,
    declared: &'a Target,
  ) -> BoxFuture<'a, Answer<()>>;
}

/// The cache keeper over HTTP.
#[derive(Debug, Clone)]
pub struct HttpTouch {
  caller: Caller,
}

impl HttpTouch {
  pub fn new(peer: &Peer) -> Self {
    Self::with_caller(Caller::new(peer))
  }

  pub fn with_caller(caller: Caller) -> Self {
    Self { caller }
  }
}

#[derive(Serialize)]
struct Hook<'a> {
  url: &'a str,
}

impl Touch for HttpTouch {
  fn register<'a>(&'a self, consumer: &'a str, url: &'a str) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move { self.caller.done(Method::PUT, &["consumers", consumer], &Hook { url }).await })
  }

  fn target<'a>(
    &'a self,
    consumer: &'a str,
    target: &'a str,
    declared: &'a Target,
  ) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move {
      self
        .caller
        .done(Method::PUT, &["consumers", consumer, "targets", target], declared)
        .await
    })
  }
}
