//! The receiver's configuration (docs/boundary-api.md, 「Configuration」): the one TOML file the binary reads at
//! start and holds for the process's life — its listen address, its token, its database, the deployment's names,
//! and each unit it calls with that unit's base address and token. Nothing a deployment chooses stands in the code.

use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use receiver_ports::agency::HttpAgency;
use receiver_ports::brain::{BrainUnit, HttpBrain};
use receiver_ports::chat::ChatServices;
use receiver_ports::gate::HttpGate;
use receiver_ports::hearing::{Hearing, HttpHearing};
use receiver_ports::holders::HttpHolders;
use receiver_ports::http::Peer;
use receiver_ports::job::HttpJob;
use receiver_ports::room_moves::HttpFollowers;
use receiver_ports::voice::{HttpVoice, VoiceEngine};
use receiver_ports::warmer::HttpWarmer;
use receiver_ports::web::{HttpWeb, identity_key};
use sea_orm::DatabaseConnection;
use serde::Deserialize;

use crate::data_root::DataRoot;
use crate::federation::Federation;
use crate::platform_mode::PlatformMode;
use crate::receiver::{Deployment, Receiver, Units};
use crate::roads::Roads;
use crate::room_moves::elsewhere::Stores;
use crate::store::pool;
use crate::verbs::reload::Places;

/// The namespace the receiver's objects stand in at the web unit, and the one its key is made for.
pub const NAMESPACE: &str = "receiver";

/// The consumer the receiver registers with the cache warmer, unless the configuration names another.
const CONSUMER: &str = "receiver";

// How many connections the receiver holds on its database at most.
const SERVING_CONNECTIONS: u32 = 10;

/// The configuration file's own name.
pub const SETTINGS: &str = "settings.toml";

/// The variable naming the folder a release's configuration stands in.
pub const SETTINGS_FOLDER: &str = "BMO_RECEIVER_SETTINGS";

/// The folder under the data root the brain's documents stand in, unless the configuration names another root.
const BRAIN: &str = "brain";

/// The brain's own file under the data root, naming where it answers, which stands in where the configuration
/// names no `brain`, and the variables it names its address and token by.
const BRAIN_ENV: &str = "env/brain.env";
const BRAIN_ADDRESS: &str = "BRAIN_ADDRESS";
const BRAIN_TOKEN: &str = "BRAIN_TOKEN";

/// The configuration, key by key as the file writes it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
  pub listen: String,
  pub token: String,
  pub database: String,
  pub data_root: PathBuf,
  #[serde(default = "consumer_name")]
  pub consumer: String,
  pub owner: i64,
  pub agent: String,
  pub sender_name: String,
  #[serde(default)]
  pub infra_room: Option<i64>,
  /// The agents whose voice notes are heard with notification sounds, by their registered names
  /// (docs/voiced-notices.md, 「The sounds in a voice note」): none where the configuration names none.
  #[serde(default)]
  pub alert_agents: Vec<String>,
  /// No room is configured as the owner's (docs/boundary-api.md, 「Configuration」): his private room is found as
  /// anyone's is, so a file that still names `owner_room` loads, and the value is read by nothing.
  #[serde(default)]
  pub owner_room: Option<serde::de::IgnoredAny>,
  pub language: String,
  /// No room tone layer stands any more (docs/boundary-api.md, 「Configuration」): a file that still names `tones`
  /// loads, and the value is read by nothing.
  #[serde(default)]
  pub tones: Option<serde::de::IgnoredAny>,
  /// No limit on a file's size stands in the configuration (docs/boundary-api.md, 「Configuration」): a file that
  /// still names one loads, and the value is read by nothing.
  #[serde(default)]
  pub attachment_bytes: Option<serde::de::IgnoredAny>,
  #[serde(default)]
  pub brain_root: Option<PathBuf>,
  #[serde(default)]
  pub document_tree: Option<PathBuf>,
  #[serde(default)]
  pub deploy_roots: Option<PathBuf>,
  /// The tool host's control socket, where it stands apart from the one the environment or the runtime directory
  /// names.
  #[serde(default)]
  pub tool_host_socket: Option<PathBuf>,
  pub agency: Peer,
  pub gate: Peer,
  pub job: Peer,
  pub web: Peer,
  pub warmer: Peer,
  /// The voice engine, where the deployment speaks briefings.
  #[serde(default)]
  pub voice: Option<Peer>,
  /// The brain, where the deployment names it apart from the brain's own file under the data root.
  #[serde(default)]
  pub brain: Option<Peer>,
  #[serde(default)]
  pub roads: BTreeMap<String, Peer>,
  /// The console relay's own credential, apart from the receiver's token: the one token the routes that file a
  /// person's words take (docs/receiver.md, 「Who may call the receiver」). Without it no token reaches those
  /// routes.
  #[serde(default)]
  pub console: Option<Console>,
  /// The units the receiver calls under its own key as the bearer in place of the token the file gives them, each
  /// by the name it stands under in this file: `agency`, `gate`, `job`, `brain`, `warmer`, `voice`, or
  /// `roads.<key>` for a chat service's road. A unit not named is called under its token as before.
  #[serde(default)]
  pub keyed: Vec<String>,
  /// Where other servers reach this one for a federated room; without it none is joined.
  #[serde(default)]
  pub federation: Option<crate::federation::Settings>,
}

/// The console relay's section of the configuration.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Console {
  /// The bearer the console relay sends.
  pub token: String,
}

/// The consumer's name where the configuration leaves it out.
fn consumer_name() -> String {
  CONSUMER.to_owned()
}

/// The configuration file this process reads: the one `--config` names, else `settings.toml` in the folder
/// `BMO_RECEIVER_SETTINGS` names, else in the folder above the binary's own — a release's root — else in this
/// directory.
pub fn path(explicit: Option<&Path>) -> PathBuf {
  if let Some(explicit) = explicit {
    return explicit.to_path_buf();
  }

  let named = std::env::var_os(SETTINGS_FOLDER).filter(|folder| !folder.is_empty()).map(PathBuf::from);
  let release = || std::env::current_exe().ok()?.parent()?.parent().map(Path::to_path_buf);

  named.or_else(release).unwrap_or_else(|| PathBuf::from(".")).join(SETTINGS)
}

impl Config {
  /// The configuration a file holds, or why it could not be read.
  pub fn read(path: &Path) -> Result<Self, String> {
    let text = std::fs::read_to_string(path).map_err(|why| format!("{}: {why}", path.display()))?;

    let config: Self = toml::from_str(&text).map_err(|why| format!("{}: {why}", path.display()))?;
    config
      .server_name()
      .map_err(|why| format!("{}: federation.address: {why}", path.display()))?;

    Ok(config)
  }

  /// The name this server goes by among others, where the configuration gives an address for it.
  pub fn server_name(&self) -> Result<Option<federation::ids::ServerName>, federation::Error> {
    match &self.federation {
      Some(settings) => settings.server_name(),
      None => Ok(None),
    }
  }

  /// The receiver's database, connected.
  pub async fn connect(&self) -> Result<DatabaseConnection, String> {
    pool::connect(&self.database, pool::pool(SERVING_CONNECTIONS))
      .await
      .map_err(|why| format!("the database: {why}"))
  }

  /// The deployment's names, with the words a room calls the configured agent by read off its registration.
  pub fn deployment(&self, call_names: Vec<String>) -> Deployment {
    Deployment {
      owner_id: self.owner,
      agent: self.agent.clone(),
      sender_name: self.sender_name.clone(),
      addresses: call_names,
      infra_room: self.infra_room,
      language: self.language.clone(),
    }
  }

  /// The key the receiver calls under: the file `env/identity/receiver.token` of the data root.
  pub fn key(&self) -> Result<String, String> {
    identity_key(&self.data_root, NAMESPACE)
  }

  /// The unit `name` names as this configuration has it, called under the receiver's key as the bearer where the
  /// configuration lists it as keyed and under its own token otherwise. A call under the key that the unit refuses
  /// with 401 or 403 is made once more under the token the file gives the unit, the one it took before it took
  /// keys. A key that cannot be read is no token: the call goes with no credential, and never under the token the
  /// file gives.
  pub fn reaching(&self, name: &str, peer: &Peer) -> Peer {
    if !self.keyed.iter().any(|keyed| keyed == name) {
      return peer.clone();
    }

    let Ok(key) = self.key() else {
      return Peer {
        base: peer.base.clone(),
        token: String::new(),
        old_token: None,
      };
    };

    Peer {
      base: peer.base.clone(),
      token: key,
      old_token: Some(peer.token.clone()).filter(|old| !old.trim().is_empty()),
    }
  }

  // The web unit as the calls that send no header of their own reach it: under the receiver's key as the bearer
  // with the token the old one, where the platform judges and the key stands.
  fn web_peer(&self) -> Peer {
    match self.platform_mode().judges().then(|| self.key()) {
      Some(Ok(key)) => Peer {
        base: self.web.base.clone(),
        token: key,
        old_token: Some(self.web.token.clone()).filter(|old| !old.trim().is_empty()),
      },
      _ => self.web.clone(),
    }
  }

  /// The web unit, which takes the receiver's token as its bearer and its key beside it, where the platform judges
  /// by the web unit's relation store and the key stands.
  fn web_unit(&self) -> HttpWeb {
    let web = HttpWeb::new(&self.web);

    match self.platform_mode().judges().then(|| self.key()) {
      Some(Ok(key)) => web.with_caller_key(&key),
      _ => web,
    }
  }

  /// The units a receiver reaches: the chat services through their roads, and each unit this configuration names.
  pub fn units(&self) -> Units {
    let roads: BTreeMap<String, Peer> = self
      .roads
      .iter()
      .map(|(road, peer)| (road.clone(), self.reaching(&format!("roads.{road}"), peer)))
      .collect();

    Units {
      roads: Roads::new(ChatServices::from_peers(&roads, &self.roots().spool())),
      agency: Arc::new(HttpAgency::new(&self.reaching("agency", &self.agency))),
      gate: Arc::new(HttpGate::new(&self.reaching("gate", &self.gate))),
      job: Arc::new(HttpJob::new(&self.reaching("job", &self.job))),
      web: Arc::new(self.web_unit()),
      warmer: Arc::new(HttpWarmer::new(&self.reaching("warmer", &self.warmer))),
      voice: self
        .voice
        .as_ref()
        .map(|peer| Arc::new(HttpVoice::new(&self.reaching("voice", peer))) as Arc<dyn VoiceEngine>),
      brain: self
        .brain()
        .map(|peer| Arc::new(HttpBrain::new(&self.reaching("brain", &peer))) as Arc<dyn BrainUnit>),
      hearing: self.tool_host().map(|(socket, token)| {
        Arc::new(HttpHearing::new(socket, token, self.data_root.clone(), self.key().ok()))
          as Arc<dyn Hearing>
      }),
      holders: Arc::new(HttpHolders::new(self.peers())),
      followers: Arc::new(HttpFollowers::new(self.followers())),
      elsewhere: Arc::new(Stores::new(self.database.clone(), self.data_root.clone())),
    }
  }

  // The units told of a room given another number (docs/boundary-api.md, 「A room given another number」), each by
  // the name this configuration has it under.
  fn followers(&self) -> Vec<(String, Peer)> {
    let named = [("agency", &self.agency), ("gate", &self.gate), ("job", &self.job)];

    // The brain first: the gate asks it what a room is, and keeps the answer.
    let brain = self.brain().map(|peer| ("brain".to_owned(), self.reaching("brain", &peer)));

    brain
      .into_iter()
      .chain(named.map(|(name, peer)| (name.to_owned(), self.reaching(name, peer))))
      .chain([("web".to_owned(), self.web_peer())])
      .collect()
  }

  /// Every unit this configuration names, in the order a declared holder's token is looked up in
  /// (docs/boundary-api.md, 「A declared holder」).
  pub fn peers(&self) -> Vec<Peer> {
    [("agency", &self.agency), ("gate", &self.gate), ("job", &self.job)]
      .into_iter()
      .map(|(name, peer)| self.reaching(name, peer))
      .chain([self.web_peer(), self.reaching("warmer", &self.warmer)])
      .chain(self.voice.as_ref().map(|peer| self.reaching("voice", peer)))
      .chain(self.brain().map(|peer| self.reaching("brain", &peer)))
      .chain(self.roads.iter().map(|(road, peer)| self.reaching(&format!("roads.{road}"), peer)))
      .collect()
  }

  /// Where the brain answers and the token it takes (docs/boundary-api.md, 「Configuration」): the `brain` the
  /// configuration names, else the address and token the brain's own `env/brain.env` under the data root gives;
  /// none where neither names an address.
  pub fn brain(&self) -> Option<Peer> {
    if let Some(peer) = &self.brain {
      return Some(peer.clone());
    }

    let text = std::fs::read_to_string(self.data_root.join(BRAIN_ENV)).ok()?;
    let value = |name: &str| {
      text
        .lines()
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == name)
        .map(|(_, value)| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    };

    Some(Peer {
      base: value(BRAIN_ADDRESS)?,
      token: value(BRAIN_TOKEN).unwrap_or_default(),
      old_token: None,
    })
  }

  /// How the receiver judges permissions: the platform mode kept under the data root (`crate::platform_mode`).
  pub fn platform_mode(&self) -> PlatformMode {
    PlatformMode::read(&self.data_root)
  }

  /// The data root the configuration names, with the stores under it.
  pub fn roots(&self) -> DataRoot {
    DataRoot::new(self.data_root.clone())
  }

  /// Where a document reload reads what it names: the tree the agents' shipped documents stand in, where the
  /// configuration names one, and the brain root, `brain` under the data root where it names none.
  pub fn places(&self) -> Places {
    Places {
      tree: self.document_tree.clone(),
      brain: self.brain_root.clone().unwrap_or_else(|| self.data_root.join(BRAIN)),
    }
  }

  /// The folder every unit's deploy root stands in (docs/boundary-api.md, 「The deployments」): the one the
  /// configuration names, else the account's `.local/share`; none where neither stands.
  pub fn deploy_roots(&self) -> Option<PathBuf> {
    self.deploy_roots.clone().or_else(|| {
      let home = std::env::var_os("HOME").filter(|home| !home.is_empty())?;

      Some(PathBuf::from(home).join(".local").join("share"))
    })
  }

  /// The tool host's control socket and the file its issuer token stands in (docs/boundary-api.md, 「The tool
  /// host」): the socket the configuration names, else `BMO_MCP_HOST_SOCKET`, else `bmo/mcp-host.sock` under the
  /// user's runtime directory; none where none of them is named.
  pub fn tool_host(&self) -> Option<(PathBuf, PathBuf)> {
    let named =
      |variable: &str| std::env::var_os(variable).filter(|value| !value.is_empty()).map(PathBuf::from);
    let socket = self
      .tool_host_socket
      .clone()
      .or_else(|| named("BMO_MCP_HOST_SOCKET"))
      .or_else(|| named("XDG_RUNTIME_DIR").map(|runtime| runtime.join("bmo").join("mcp-host.sock")))?;

    Some((socket, self.data_root.join("tool-host").join("issuer-token")))
  }

  /// A receiver on the database, for this configuration's deployment and units, with its database's place
  /// held for the reads that open a database by place rather than through the pool.
  pub fn receiver(&self, db: DatabaseConnection, call_names: Vec<String>) -> Receiver {
    let receiver = Receiver::new(db, self.roots(), self.deployment(call_names), self.units())
      .in_platform_mode(self.platform_mode())
      .sounding_alerts_for(self.alert_agents.clone());
    let place: Arc<str> = self.database.clone().into();

    receiver.hold_place(place);

    // The address was read once already, as the file was.
    match (self.server_name(), &self.federation) {
      (Ok(Some(name)), Some(settings)) => {
        let folder = self.roots().federation();

        receiver.in_federation(Federation::new(name, settings.private_peers, folder))
      }
      _ => receiver,
    }
  }
}
