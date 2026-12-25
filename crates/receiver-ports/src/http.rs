//! How a port reaches its unit: a call of a JSON body, a GET with its query, or a GET held open for the events
//! it streams, at a path under the unit's base address and behind the unit's token, offered again for as long as
//! the connection is refused, and, for a call that changes nothing by being made twice, for as long as its
//! connection is cut before an answer (`docs/boundary-api.md`, 「Calls the receiver makes」).

use std::fmt;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures_util::future::BoxFuture;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::{Client, Method, Url};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// How long a connection stays silent before the first keep-alive probe asks whether its peer is still there.
const KEEP_ALIVE: Duration = Duration::from_secs(30);

/// Where a unit answers and the token it is called with, as the receiver's configuration gives them. A unit that
/// takes no token is given none, and its calls carry no `Authorization` header.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Peer {
  pub base: String,
  #[serde(default)]
  pub token: String,
  /// The token the unit took before it took keys, which a call that was refused under `token` as a key is made
  /// once more under. The configuration does not carry it: the receiver sets it where it calls the unit under its
  /// key and the file still gives the unit a token.
  #[serde(skip)]
  pub old_token: Option<String>,
}

impl fmt::Debug for Peer {
  // The credentials are not shown, only whether each is held.
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Peer")
      .field("base", &self.base)
      .field("token", &!self.token.is_empty())
      .field("old_token", &self.old_token.is_some())
      .finish()
  }
}

impl Peer {
  /// The old token worth a second try: one that is given and is not the token already sent.
  pub fn second_token(&self) -> Option<&str> {
    self.old_token.as_deref().filter(|old| !old.trim().is_empty() && *old != self.token)
  }
}

/// How a wait between two offers of a call is spent.
pub trait Wait: Send + Sync {
  fn wait(&self, interval: Duration) -> BoxFuture<'_, ()>;

  /// Whether the call is still worth offering once a wait ends.
  fn again(&self) -> BoxFuture<'_, bool> {
    Box::pin(std::future::ready(true))
  }
}

/// Waits on the real clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct RealClock;

impl Wait for RealClock {
  fn wait(&self, interval: Duration) -> BoxFuture<'_, ()> {
    Box::pin(tokio::time::sleep(interval))
  }
}

/// How often a call whose connection was refused is offered again, until the unit listens: a refusal is the unit
/// down or coming up, so the call waits for it, and only its own caller giving it up ends that wait.
#[derive(Clone)]
pub struct Patience {
  /// The wait before each new offer; zero offers a call only once, so a refusal ends it.
  pub every: Duration,
  pub waiter: Arc<dyn Wait>,
}

impl Default for Patience {
  /// Offered every two seconds, on the real clock.
  fn default() -> Self {
    Self {
      every: Duration::from_secs(2),
      waiter: Arc::new(RealClock),
    }
  }
}

impl fmt::Debug for Patience {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Patience").field("every", &self.every).finish_non_exhaustive()
  }
}

/// The error shape a unit answers a status that is no success with: its code and its English sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireError {
  pub code: String,
  pub error: String,
}

/// Why a call came to no answer of the call's shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortFailure {
  /// The base address is no `http` address a path can be put under.
  NotAnAddress { base: String },
  /// Nothing listened at the address, for a call offered only once.
  Unreachable { url: String, why: String },
  /// The unit answered, and not with success. Such a call is never offered again.
  Answered {
    url: String,
    status: u16,
    /// The error shape, where the answer carried one.
    answer: Option<WireError>,
  },
  /// The unit answered with success, in a body that is not the call's answer.
  Undecodable { url: String, why: String },
  /// The call failed after it may have reached a listener, so it is not offered again.
  Transport { url: String, why: String },
  /// The unit was given no token, so a call that is to carry one was not made.
  NoToken { base: String },
}

impl PortFailure {
  /// The code the unit refused with, where it answered with its error shape.
  pub fn code(&self) -> Option<&str> {
    match self {
      Self::Answered {
        answer: Some(answer),
        ..
      } => Some(&answer.code),
      _ => None,
    }
  }

  /// The status the unit answered with, where it answered.
  pub fn status(&self) -> Option<u16> {
    match self {
      Self::Answered { status, .. } => Some(*status),
      _ => None,
    }
  }
}

impl fmt::Display for PortFailure {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::NotAnAddress { base } => write!(f, "{base} is not an http address a unit can be reached at"),
      Self::Unreachable { url, why } => write!(f, "Nothing was listening at {url}: {why}"),
      Self::Answered {
        url,
        status,
        answer: Some(answer),
      } => write!(f, "{url} answered {status}: {}", answer.error),
      Self::Answered {
        url,
        status,
        answer: None,
      } => write!(f, "{url} answered {status}."),
      Self::Undecodable { url, why } => {
        write!(f, "{url} answered in a shape the call does not have: {why}")
      }
      Self::Transport { url, why } => write!(f, "The call to {url} failed: {why}"),
      Self::NoToken { base } => write!(f, "{base} was given no token, so the call was not made"),
    }
  }
}

impl std::error::Error for PortFailure {}

/// What a call on a unit comes back with.
pub type Answer<T> = Result<T, PortFailure>;

/// One unit as a port reaches it.
#[derive(Clone)]
pub struct Caller {
  base: String,
  token: String,
  /// The old token a call refused under `token` is made again under, once.
  old_token: Option<String>,
  /// Whether the retry has been told of already, which is done once for the unit.
  told: Arc<AtomicBool>,
  /// The key the call names itself by beside the token, where the unit it calls asks who calls it.
  key: Option<String>,
  patience: Patience,
  client: Client,
}

impl fmt::Debug for Caller {
  // The credentials are not shown, only whether each is held.
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Caller")
      .field("base", &self.base)
      .field("token", &!self.token.is_empty())
      .field("old_token", &self.old_token.is_some())
      .field("key", &self.key.is_some())
      .field("patience", &self.patience)
      .finish_non_exhaustive()
  }
}

/// Whether an answer refuses the credential it came under, which a call made under a key is made once more under
/// the unit's old token for.
#[must_use]
pub fn refuses_credential(status: reqwest::StatusCode) -> bool {
  status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN
}

/// The header a call names the key of the unit making it in, which the web unit reads beside its bearer.
pub const CALLER_KEY: &str = "Caller-Key";

impl Caller {
  /// A caller of the unit at the peer's base address, with the default patience. It reads no environment of its
  /// own, so no proxy is taken from it. Its connections carry TCP keep-alive, which tells a peer gone from a
  /// connection held open; nothing bounds how long a live peer takes to answer.
  pub fn new(peer: &Peer) -> Self {
    // The road is the base's: the unit's socket where one answers beside the port of its address on
    // this machine, the address itself everywhere else. The URL the calls carry does not change.
    let client =
      bmo_app_transport::apply(Client::builder().no_proxy().tcp_keepalive(KEEP_ALIVE), &peer.base)
        .build()
        .expect("a client with no TLS and no proxy always builds");

    Self::on(peer, client)
  }

  /// The same caller naming itself by `key` in a `Caller-Key` header on every call.
  #[must_use]
  pub fn with_key(mut self, key: impl Into<String>) -> Self {
    self.key = Some(key.into()).filter(|key| !key.trim().is_empty());
    self
  }

  /// A caller of a unit that answers on a Unix socket rather than at an address: the peer's base names the path's
  /// scheme and host the requests carry, and every connection is the socket's.
  pub fn over_socket(socket: &std::path::Path, peer: &Peer) -> Self {
    let client = Client::builder()
      .no_proxy()
      .unix_socket(socket)
      .build()
      .expect("a client on a socket with no TLS and no proxy always builds");

    Self::on(peer, client)
  }

  fn on(peer: &Peer, client: Client) -> Self {
    Self {
      base: peer.base.clone(),
      token: peer.token.clone(),
      old_token: peer.second_token().map(str::to_owned),
      told: Arc::default(),
      key: None,
      patience: Patience::default(),
      client,
    }
  }

  /// Nothing where the unit was given a token, else the failure of a call that is to carry one, which is then not
  /// made: an empty token is no credential.
  pub fn token_given(&self) -> Answer<()> {
    if self.token.trim().is_empty() {
      return Err(PortFailure::NoToken {
        base: self.base.clone(),
      });
    }

    Ok(())
  }

  pub fn with_patience(mut self, patience: Patience) -> Self {
    self.patience = patience;
    self
  }

  /// The address of the path made of `segments` under the base, each percent-encoded.
  pub fn url(&self, segments: &[&str]) -> Answer<Url> {
    let not_an_address = || PortFailure::NotAnAddress {
      base: self.base.clone(),
    };
    let mut url = Url::parse(&self.base).map_err(|_| not_an_address())?;

    if url.scheme() != "http" {
      return Err(not_an_address());
    }

    url.path_segments_mut().map_err(|()| not_an_address())?.pop_if_empty().extend(segments);

    Ok(url)
  }

  /// A call of `method` with a JSON body, its successful answer decoded as the call's.
  pub async fn call<T: DeserializeOwned>(
    &self,
    method: Method,
    segments: &[&str],
    body: &impl Serialize,
  ) -> Answer<T> {
    let (url, answer) = self.sent(method, segments, Some(body), &[]).await?;

    decoded(url, answer).await
  }

  /// A call of `method` with a JSON body whose success carries nothing the receiver reads.
  pub async fn done(&self, method: Method, segments: &[&str], body: &impl Serialize) -> Answer<()> {
    let (url, answer) = self.sent(method, segments, Some(body), &[]).await?;

    succeeded(url, answer).await
  }

  /// A call of `method` with no body, whose success carries nothing the receiver reads.
  pub async fn without(&self, method: Method, segments: &[&str]) -> Answer<()> {
    let (url, answer) = self.sent::<()>(method, segments, None, &[]).await?;

    succeeded(url, answer).await
  }

  /// A call of `method` with no body and `headers` beside the token, whose success carries nothing the receiver
  /// reads.
  pub async fn without_headed(
    &self,
    method: Method,
    segments: &[&str],
    headers: &[(&'static str, String)],
  ) -> Answer<()> {
    let (url, answer) = self.sent_as::<()>(method, segments, None, &[], headers, false).await?;

    succeeded(url, answer).await
  }

  /// A POST with a JSON body, its successful answer decoded as the call's.
  pub async fn post<T: DeserializeOwned>(&self, segments: &[&str], body: &impl Serialize) -> Answer<T> {
    self.call(Method::POST, segments, body).await
  }

  /// A POST with a JSON body and `headers` beside the token, its successful answer decoded as the call's.
  pub async fn post_headed<T: DeserializeOwned>(
    &self,
    segments: &[&str],
    body: &impl Serialize,
    headers: &[(&'static str, String)],
  ) -> Answer<T> {
    let (url, answer) = self.sent_as(Method::POST, segments, Some(body), &[], headers, true).await?;

    decoded(url, answer).await
  }

  /// A PATCH with a JSON body, its successful answer decoded as the call's.
  pub async fn patch<T: DeserializeOwned>(&self, segments: &[&str], body: &impl Serialize) -> Answer<T> {
    self.call(Method::PATCH, segments, body).await
  }

  /// A POST with a JSON body whose refusal of the body is an answer of its own: success decoded as the call's,
  /// a 400 whose body reads as the unit's refusal handed back as that refusal, and anything else the failure it
  /// is.
  pub async fn checked<T: DeserializeOwned, R: DeserializeOwned>(
    &self,
    segments: &[&str],
    body: &impl Serialize,
  ) -> Answer<Result<T, R>> {
    let (url, answer) = self.sent(Method::POST, segments, Some(body), &[]).await?;

    if answer.status() != reqwest::StatusCode::BAD_REQUEST {
      return decoded(url, answer).await.map(Ok);
    }

    read_refusal(url, answer).await.map(Err)
  }

  /// A DELETE with the query's fields whose success carries nothing the receiver reads.
  pub async fn emptied(&self, segments: &[&str], query: &[(&str, String)]) -> Answer<()> {
    let (url, answer) = self.sent::<()>(Method::DELETE, segments, None, query).await?;

    succeeded(url, answer).await
  }

  /// A GET with the query's fields, its successful answer decoded as the call's.
  pub async fn get<T: DeserializeOwned>(&self, segments: &[&str], query: &[(&str, String)]) -> Answer<T> {
    let (url, answer) = self.sent::<()>(Method::GET, segments, None, query).await?;

    decoded(url, answer).await
  }

  /// A GET with the query's fields asking the answer as JSON, for a route that answers a stream otherwise, its
  /// successful answer decoded as the call's.
  pub async fn get_json<T: DeserializeOwned>(
    &self,
    segments: &[&str],
    query: &[(&str, String)],
  ) -> Answer<T> {
    let (url, answer) = self.sent_as::<()>(Method::GET, segments, None, query, &[], true).await?;

    decoded(url, answer).await
  }

  /// A DELETE with the query's fields, its successful answer decoded as the call's.
  pub async fn delete<T: DeserializeOwned>(
    &self,
    segments: &[&str],
    query: &[(&str, String)],
  ) -> Answer<T> {
    let (url, answer) = self.sent::<()>(Method::DELETE, segments, None, query).await?;

    decoded(url, answer).await
  }

  /// A GET with the query's fields, answered `None` where the unit says it found nothing (404).
  pub async fn found<T: DeserializeOwned>(
    &self,
    segments: &[&str],
    query: &[(&str, String)],
  ) -> Answer<Option<T>> {
    let (url, answer) = self.sent::<()>(Method::GET, segments, None, query).await?;

    if answer.status() == reqwest::StatusCode::NOT_FOUND {
      return Ok(None);
    }

    decoded(url, answer).await.map(Some)
  }

  /// A GET with the query's fields, answered `None` where the unit says there is nothing to read now (204).
  pub async fn present<T: DeserializeOwned>(
    &self,
    segments: &[&str],
    query: &[(&str, String)],
  ) -> Answer<Option<T>> {
    let (url, answer) = self.sent::<()>(Method::GET, segments, None, query).await?;

    if answer.status() == reqwest::StatusCode::NO_CONTENT {
      return Ok(None);
    }

    decoded(url, answer).await.map(Some)
  }

  /// A GET with the query's fields whose answer goes on arriving, a stream of server-sent events, answered once
  /// its head says it succeeded.
  pub async fn open(&self, segments: &[&str], query: &[(&str, String)]) -> Answer<reqwest::Response> {
    let (url, answer) = self.sent::<()>(Method::GET, segments, None, query).await?;

    if answer.status().is_success() {
      return Ok(answer);
    }

    Err(failed(url, answer).await)
  }

  /// A POST of raw bytes of a content type with the query's fields and `headers` beside the token, its successful
  /// answer decoded as the call's.
  pub async fn post_bytes<T: DeserializeOwned>(
    &self,
    segments: &[&str],
    query: &[(&str, String)],
    content_type: &str,
    bytes: Vec<u8>,
    headers: &[(&'static str, String)],
  ) -> Answer<T> {
    let url = self.url(segments)?;
    let shown = url.to_string();
    let answer = self
      .credentialed(&shown, false, |token| {
        let mut request = self.request(Method::POST, &url, token).query(query);

        for (name, value) in headers {
          request = request.header(*name, value);
        }

        request.header(CONTENT_TYPE, content_type).body(bytes.clone())
      })
      .await?;

    decoded(shown, answer).await
  }

  /// A POST with a JSON body whose answer goes on arriving, a stream of server-sent events, answered once its
  /// head says it succeeded.
  pub async fn open_posted(&self, segments: &[&str], body: &impl Serialize) -> Answer<reqwest::Response> {
    let headers = [("accept", "text/event-stream".to_owned())];
    let (url, answer) = self.sent_as(Method::POST, segments, Some(body), &[], &headers, false).await?;

    if answer.status().is_success() {
      return Ok(answer);
    }

    Err(failed(url, answer).await)
  }

  // The request sent, offered again for as long as the connection is refused.
  async fn sent<B: Serialize>(
    &self,
    method: Method,
    segments: &[&str],
    body: Option<&B>,
    query: &[(&str, String)],
  ) -> Answer<(String, reqwest::Response)> {
    self.sent_as(method, segments, body, query, &[], false).await
  }

  // The request sent, asking its answer as JSON where `json` says so.
  async fn sent_as<B: Serialize>(
    &self,
    method: Method,
    segments: &[&str],
    body: Option<&B>,
    query: &[(&str, String)],
    headers: &[(&'static str, String)],
    json: bool,
  ) -> Answer<(String, reqwest::Response)> {
    let url = self.url(segments)?;
    let shown = url.to_string();
    let body = body.map(serde_json::to_vec).transpose().map_err(|error| PortFailure::Transport {
      url: shown.clone(),
      why: error.to_string(),
    })?;
    let request = |token: &str| {
      let mut request = self.request(method.clone(), &url, token);

      if !query.is_empty() {
        request = request.query(query);
      }

      for (name, value) in headers {
        request = request.header(*name, value);
      }

      if json {
        request = request.header(ACCEPT, "application/json");
      }

      match &body {
        Some(body) => request.header(CONTENT_TYPE, "application/json").body(body.clone()),
        None => request,
      }
    };
    let repeatable = [Method::GET, Method::HEAD, Method::PUT, Method::DELETE].contains(&method);
    let answer = self.credentialed(&shown, repeatable, request).await?;

    Ok((shown, answer))
  }

  // A request of `method` under `token`, naming the caller's key.
  fn request(&self, method: Method, url: &Url, token: &str) -> reqwest::RequestBuilder {
    let mut request = self.client.request(method, url.clone());

    if !token.is_empty() {
      request = request.bearer_auth(token);
    }

    if let Some(key) = &self.key {
      request = request.header(CALLER_KEY, key);
    }

    request
  }

  // The request offered under the unit's token, and once more under its old token where the unit refuses the first.
  async fn credentialed(
    &self,
    shown: &str,
    repeatable: bool,
    request: impl Fn(&str) -> reqwest::RequestBuilder,
  ) -> Answer<reqwest::Response> {
    let answer = self.offered(shown, repeatable, || request(&self.token)).await?;

    // A unit that has not taken keys yet refuses the key, and answers the token it knew: the same request is
    // made once more under that token, and its answer, whatever it is, stands.
    let Some(old) = self.old_token.as_deref().filter(|_| refuses_credential(answer.status())) else {
      return Ok(answer);
    };

    if !self.told.swap(true, Ordering::Relaxed) {
      eprintln!("bmo-receiver: {} refused the key, retried under the old token", self.base);
    }

    self.offered(shown, repeatable, || request(old)).await
  }

  // The request sent, offered again for as long as the connection is refused, and for a call that may be repeated
  // for as long as it is cut.
  async fn offered(
    &self,
    shown: &str,
    repeatable: bool,
    request: impl Fn() -> reqwest::RequestBuilder,
  ) -> Answer<reqwest::Response> {
    let Patience { every, waiter } = &self.patience;

    loop {
      let error = match request().send().await {
        Ok(answer) => return Ok(answer),
        Err(error) => error,
      };

      if !refused(&error) && !(repeatable && cut(&error)) {
        return Err(PortFailure::Transport {
          url: shown.to_owned(),
          why: chain(&error),
        });
      }

      if !every.is_zero() {
        waiter.wait(*every).await;

        if waiter.again().await {
          continue;
        }
      }

      return Err(PortFailure::Unreachable {
        url: shown.to_owned(),
        why: chain(&error),
      });
    }
  }
}

// A successful answer read as the call's, and any other as the failure it is.
async fn decoded<T: DeserializeOwned>(url: String, answer: reqwest::Response) -> Answer<T> {
  if !answer.status().is_success() {
    return Err(failed(url, answer).await);
  }

  let bytes = answer.bytes().await.map_err(|error| PortFailure::Transport {
    url: url.clone(),
    why: chain(&error),
  })?;

  serde_json::from_slice(&bytes).map_err(|error| PortFailure::Undecodable {
    url,
    why: error.to_string(),
  })
}

// A successful answer whatever it carries, and any other as the failure it is.
async fn succeeded(url: String, answer: reqwest::Response) -> Answer<()> {
  if answer.status().is_success() {
    return Ok(());
  }

  Err(failed(url, answer).await)
}

// A 400's body read as the unit's refusal of a field.
async fn read_refusal<R: DeserializeOwned>(url: String, answer: reqwest::Response) -> Answer<R> {
  let bytes = answer.bytes().await.map_err(|error| PortFailure::Transport {
    url: url.clone(),
    why: chain(&error),
  })?;

  serde_json::from_slice(&bytes).map_err(|_| PortFailure::Answered {
    url,
    status: 400,
    answer: serde_json::from_slice(&bytes).ok(),
  })
}

// An answer that is no success, with the error shape it carried where it carried one.
async fn failed(url: String, answer: reqwest::Response) -> PortFailure {
  let status = answer.status().as_u16();

  match answer.bytes().await {
    Ok(bytes) => PortFailure::Answered {
      url,
      status,
      answer: serde_json::from_slice(&bytes).ok(),
    },
    Err(error) => PortFailure::Transport {
      url,
      why: chain(&error),
    },
  }
}

/// Whether the connection was refused, so nothing listened and the call cannot have been received.
fn refused(error: &reqwest::Error) -> bool {
  let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(error);

  while let Some(error) = cause {
    if error
      .downcast_ref::<io::Error>()
      .is_some_and(|error| error.kind() == io::ErrorKind::ConnectionRefused)
    {
      return true;
    }

    cause = error.source();
  }

  false
}

/// Whether the connection was cut before an answer came, as a unit stopping cuts it: a call that changes nothing by
/// being made twice may be made again. A call no answer came to within a timeout of its own is no cut.
fn cut(error: &reqwest::Error) -> bool {
  !error.is_timeout()
    && !error.is_builder()
    && !error.is_redirect()
    && !error.is_status()
    && !error.is_decode()
}

/// The error and every cause beneath it, in one line.
fn chain(error: &reqwest::Error) -> String {
  let mut words = error.to_string();
  let mut cause = std::error::Error::source(error);

  while let Some(error) = cause {
    words.push_str(": ");
    words.push_str(&error.to_string());
    cause = error.source();
  }

  words
}

/// The body of a call that sends nothing.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Nothing {}
