//! The requests this server makes of another, each signed with its key, to public addresses alone.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use ::federation::ids::ServerName;
use ::federation::keys::{KeyDocument, ServerSecret};
use ::federation::tokens::{Request, RequestSignature};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Where a server answers the others, after its name: the console passes `…/api/federation/…` on to the
/// receiver's `/federation/…`, the path the request is signed over.
pub const PREFIX: &str = "/api";

// The most bytes of an answer that are read.
const ANSWER_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Unreached {
  #[error("{0} is not a public address")]
  Private(ServerName),
  #[error("{server} was not reached: {why}")]
  Road { server: ServerName, why: String },
  #[error("{server} answered {status}")]
  Refused { server: ServerName, status: u16 },
  #[error("{0} answered what is not expected")]
  Answer(ServerName),
}

/// Whether an address is one of the internet's: not this machine's, a private network's or a link's.
pub fn is_public(address: IpAddr) -> bool {
  match address {
    IpAddr::V4(address) => public_v4(address),
    IpAddr::V6(address) => match address.to_ipv4_mapped() {
      Some(mapped) => public_v4(mapped),
      None => public_v6(address),
    },
  }
}

fn public_v4(address: Ipv4Addr) -> bool {
  let [first, second, third, _] = address.octets();
  let shared = first == 100 && (64..128).contains(&second);
  let reserved = first == 0 || first >= 240 || (first == 192 && second == 0 && third == 0);
  let measured = first == 198 && (18..20).contains(&second);

  !(address.is_loopback()
    || address.is_private()
    || address.is_link_local()
    || address.is_multicast()
    || address.is_documentation()
    || shared
    || reserved
    || measured)
}

fn public_v6(address: Ipv6Addr) -> bool {
  let first = address.segments()[0];
  // Global unicast is 2000::/3; 2002::/16 carries an IPv4 address of anyone's choosing, and 2001:db8::/32 is
  // documentation's.
  first & 0xe000 == 0x2000 && first != 0x2002 && !(first == 0x2001 && address.segments()[1] == 0x0db8)
}

// Resolves a name to its public addresses alone, so that no name leads a request inward.
struct Public;

impl Resolve for Public {
  fn resolve(&self, name: Name) -> Resolving {
    Box::pin(async move {
      let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
      let public: Vec<SocketAddr> = found.filter(|address| is_public(address.ip())).collect();
      if public.is_empty() {
        return Err("no public address".into());
      }

      Ok(Box::new(public.into_iter()) as Addrs)
    })
  }
}

pub struct Client {
  me: ServerName,
  private_peers: bool,
  http: reqwest::Client,
}

impl Client {
  pub fn new(me: ServerName, private_peers: bool) -> Self {
    let mut builder = reqwest::Client::builder()
      .connect_timeout(Duration::from_secs(5))
      .timeout(Duration::from_secs(30))
      .redirect(reqwest::redirect::Policy::none())
      .no_proxy();
    if !private_peers {
      builder = builder.dns_resolver(Arc::new(Public));
    }
    // It fails only where the machine has no TLS roots or resolver; a default client would refuse no address.
    let http = builder.build().expect("the federation client is built");

    Self {
      me,
      private_peers,
      http,
    }
  }

  fn url(&self, server: &ServerName, path: &str) -> Result<reqwest::Url, Unreached> {
    let scheme = if self.private_peers { "http" } else { "https" };
    let url = reqwest::Url::parse(&format!("{scheme}://{server}{PREFIX}{path}"))
      .map_err(|_| Unreached::Answer(server.clone()))?;
    // An address written as a number is never resolved, so it is judged here.
    let written = url.host_str().map(|host| host.trim_matches(['[', ']']).parse::<IpAddr>());
    if !self.private_peers && matches!(written, Some(Ok(address)) if !is_public(address)) {
      return Err(Unreached::Private(server.clone()));
    }

    Ok(url)
  }

  async fn answer(
    &self,
    server: &ServerName,
    request: reqwest::RequestBuilder,
  ) -> Result<Vec<u8>, Unreached> {
    let road = |why: reqwest::Error| Unreached::Road {
      server: server.clone(),
      why: why.to_string(),
    };
    let mut response = request.send().await.map_err(road)?;
    if !response.status().is_success() {
      return Err(Unreached::Refused {
        server: server.clone(),
        status: response.status().as_u16(),
      });
    }
    let mut body = Vec::new();
    while let Some(part) = response.chunk().await.map_err(road)? {
      if body.len() + part.len() > ANSWER_BYTES {
        return Err(Unreached::Answer(server.clone()));
      }
      body.extend_from_slice(&part);
    }

    Ok(body)
  }

  /// The key document a server publishes, unsigned as a request.
  pub async fn key_document(&self, server: &ServerName) -> Result<KeyDocument, Unreached> {
    let url = self.url(server, "/federation/v1/server")?;
    let body = self.answer(server, self.http.get(url)).await?;

    serde_json::from_slice(&body).map_err(|_| Unreached::Answer(server.clone()))
  }

  /// A signed request, answered as the bytes it came back with.
  pub async fn send(
    &self,
    server: &ServerName,
    method: reqwest::Method,
    path: &str,
    content: Option<&Value>,
    secret: &ServerSecret,
  ) -> Result<Vec<u8>, Unreached> {
    let request = Request {
      method: method.as_str(),
      path,
      content,
    };
    let signature = RequestSignature::signed(request, self.me.clone(), server.clone(), secret)
      .map_err(|_| Unreached::Answer(server.clone()))?;
    let mut built = self
      .http
      .request(method.clone(), self.url(server, path)?)
      .header(reqwest::header::AUTHORIZATION, signature.header());
    if let Some(content) = content {
      built = built.json(content);
    }

    self.answer(server, built).await
  }

  /// A signed request whose answer is JSON.
  pub async fn ask<T: DeserializeOwned>(
    &self,
    server: &ServerName,
    method: reqwest::Method,
    path: &str,
    content: &Value,
    secret: &ServerSecret,
  ) -> Result<T, Unreached> {
    let body = self.send(server, method, path, Some(content), secret).await?;

    serde_json::from_slice(&body).map_err(|_| Unreached::Answer(server.clone()))
  }
}
