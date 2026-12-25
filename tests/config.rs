//! The configuration as the binary reads it (docs/boundary-api.md, 「Configuration」): where the brain answers,
//! named in the file or else read off the brain's own env file under the data root; and the platform mode, read off
//! its own file there.

use std::path::Path;
use std::sync::{Arc, Mutex};

use bmo_receiver::config::Config;
use bmo_receiver::platform_mode::PlatformMode;
use bmo_receiver::service_start::Standing;
use receiver_ports::Peer;

use crate::integration::common::Scratch;

// A configuration whose data root is `data`, with `extra` after its units.
fn configured(data: &Path, extra: &str) -> Config {
  let quoted = |text: &str| serde_json::json!(text).to_string();
  let mut lines = vec![
    format!("listen = {}", quoted("[::1]:9")),
    format!("token = {}", quoted("t")),
    format!("database = {}", quoted("postgres://nowhere/receiver")),
    format!("data_root = {}", quoted(&data.to_string_lossy())),
    "owner = 42".to_owned(),
    format!("agent = {}", quoted("agent-a")),
    format!("sender_name = {}", quoted("Agent A")),
    format!("language = {}", quoted("en")),
  ];

  for peer in ["agency", "gate", "job", "web"] {
    lines.extend([format!("[{peer}]"), format!("base = {}", quoted("http://[::1]:9"))]);
  }

  lines.push(extra.to_owned());

  let folder = tempfile::tempdir().unwrap();
  let at = folder.path().join("settings.toml");

  std::fs::write(&at, lines.join("\n")).unwrap();

  Config::read(&at).unwrap()
}

#[test]
fn the_brain_is_the_one_the_file_names_else_the_one_its_env_file_names_else_none() {
  let data = tempfile::tempdir().unwrap();

  assert_eq!(configured(data.path(), "").brain(), None, "neither names it");

  std::fs::create_dir_all(data.path().join("env")).unwrap();
  std::fs::write(
    data.path().join("env/brain.env"),
    "BRAIN_ADDRESS=http://[::1]:7\nBRAIN_TOKEN=brain-token\n",
  )
  .unwrap();

  assert_eq!(
    configured(data.path(), "").brain(),
    Some(Peer {
      base: "http://[::1]:7".to_owned(),
      token: "brain-token".to_owned(),
      old_token: None,
    }),
    "the brain's own env file stands in"
  );
  assert_eq!(
    configured(data.path(), "[brain]\nbase = \"http://127.0.0.1:8\"\ntoken = \"named\"").brain(),
    Some(Peer {
      base: "http://127.0.0.1:8".to_owned(),
      token: "named".to_owned(),
      old_token: None,
    }),
    "the configuration's own stands over it"
  );

  std::fs::write(data.path().join("env/brain.env"), "BRAIN_TOKEN=brain-token\n").unwrap();

  assert_eq!(
    configured(data.path(), "").brain(),
    None,
    "an env file naming no address names no brain"
  );
}

#[test]
fn the_platform_mode_is_the_word_kept_under_the_data_root_and_console_mode_for_anything_else() {
  let data = tempfile::tempdir().unwrap();
  let config = configured(data.path(), "");
  let kept = data.path().join(bmo_receiver::platform_mode::FILE);

  assert_eq!(config.platform_mode(), PlatformMode::Console, "a missing file is console mode");

  std::fs::create_dir_all(kept.parent().unwrap()).unwrap();

  for (word, mode) in [
    ("standalone\n", PlatformMode::Standalone),
    (" console \n", PlatformMode::Console),
    ("", PlatformMode::Console),
    ("Standalone", PlatformMode::Console),
    ("open", PlatformMode::Console),
  ] {
    std::fs::write(&kept, word).unwrap();

    assert_eq!(config.platform_mode(), mode, "{word:?}");
  }
}

#[test]
fn a_unit_is_called_under_the_receivers_key_and_with_no_credential_where_the_key_cannot_be_read() {
  let data = tempfile::tempdir().unwrap();
  let identity = data.path().join("env/identity");

  std::fs::create_dir_all(&identity).unwrap();
  std::fs::write(identity.join("receiver.token"), "receivers-key\n").unwrap();

  let config = configured(data.path(), "[brain]\nbase = \"http://[::1]:7\"\ntoken = \"brain-token\"");
  let peer = |token: &str| Peer {
    base: "http://[::1]:7".to_owned(),
    token: token.to_owned(),
    old_token: None,
  };
  let keyed_over = |key: &str, old: Option<&str>| Peer {
    old_token: old.map(str::to_owned),
    ..peer(key)
  };

  assert_eq!(
    config.reaching(&peer("agency-token")),
    keyed_over("receivers-key", Some("agency-token")),
    "the key first, the unit's token held for the one retry"
  );
  assert_eq!(
    config.reaching(&peer("")),
    keyed_over("receivers-key", None),
    "a unit with no token has no old one to retry under"
  );
  assert!(
    config
      .peers()
      .iter()
      .any(|peer| peer.token == "receivers-key" && peer.old_token.is_some()),
    "the holders are reached as the units are"
  );

  std::fs::remove_file(identity.join("receiver.token")).unwrap();

  assert_eq!(
    config.reaching(&peer("agency-token")),
    peer(""),
    "a key that cannot be read leaves no credential, never the token"
  );
}

#[tokio::test]
async fn the_start_reads_the_agency_under_the_receivers_key() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let identity = data.path().join("env/identity");

  std::fs::create_dir_all(&identity).unwrap();
  std::fs::write(identity.join("receiver.token"), "receivers-key\n").unwrap();

  let heard = Arc::<Mutex<Vec<(String, String)>>>::default();
  let seen = heard.clone();
  let agency = axum::Router::new().fallback(move |request: axum::extract::Request| {
    let bearer = request
      .headers()
      .get("authorization")
      .and_then(|value| value.to_str().ok())
      .unwrap_or_default()
      .to_owned();

    seen.lock().unwrap().push((request.uri().path().to_owned(), bearer));
    std::future::ready(axum::http::StatusCode::NOT_FOUND)
  });
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, agency).await });

  let mut config = configured(data.path(), "");

  config.agency = Peer {
    base,
    token: "agency-token".to_owned(),
    old_token: None,
  };

  // The stand-in answers nothing the start can go on with; what it was asked under is what is read.
  let _ = Standing::stood(&config, scratch.db().clone()).await;

  let heard = heard.lock().unwrap().clone();

  assert_eq!(
    heard.first(),
    Some(&("/supervisors".to_owned(), "Bearer receivers-key".to_owned())),
    "the call names the agent is called by are read off: {heard:?}"
  );
}

/// The command of the declared deploy step `retired-settings`.
fn retiring_step() -> String {
  let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("testbed.toml")).unwrap();
  let declaration: toml::Table = toml::from_str(&text).unwrap();
  let steps = declaration["deploy"]["step"].as_array().unwrap();
  let step = steps.iter().find(|step| step["id"].as_str() == Some("retired-settings")).unwrap();

  step["command"].as_str().unwrap().to_owned()
}

#[test]
fn a_deployment_takes_the_retired_keys_out_once_and_keeps_the_file_as_it_stood() {
  let folder = tempfile::tempdir().unwrap();
  let release = folder.path().join("release");
  let held = folder.path().join("receiver.toml");
  let mut lines: Vec<String> = [
    "listen = \"[::1]:9\"",
    "token = \"t\"",
    "database = \"postgres://nowhere/receiver\"",
    "data_root = \"/nowhere\"",
    "owner = 42",
    "agent = \"agent-a\"",
    "sender_name = \"Agent A\"",
    "language = \"en\"",
  ]
  .map(str::to_owned)
  .to_vec();

  for peer in ["agency", "gate", "job", "web"] {
    lines.extend([format!("[{peer}]"), "base = \"http://[::1]:9\"".to_owned()]);
  }

  let kept = lines.join("\n") + "\n[roads]\n";
  let before = format!(
    "keyed = [\"agency\"]\n{}\n[warmer]\nbase = \"http://[::1]:9\"\n[voice]\nbase = \"http://[::1]:9\"\n[roads]\n",
    lines.join("\n")
  );

  std::fs::create_dir_all(release.join("bin")).unwrap();
  std::fs::write(&held, &before).unwrap();
  std::os::unix::fs::symlink(&held, release.join("settings.toml")).unwrap();
  std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_bmo-receiver"), release.join("bin/bmo-receiver")).unwrap();

  for _ in 0..2 {
    let ran = std::process::Command::new("sh")
      .args(["-c", &retiring_step()])
      .current_dir(&release)
      .output()
      .unwrap();

    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
  }

  assert!(release.join("settings.toml").is_symlink(), "the link stays a link");
  assert_eq!(std::fs::read_to_string(&held).unwrap(), kept);
  assert_eq!(
    std::fs::read_to_string(held.with_extension(bmo_receiver::retired::KEPT)).unwrap(),
    before,
    "the release before this one reads the file as it stood"
  );
}

#[tokio::test]
async fn the_agents_the_file_names_for_the_sounds_are_heard_with_them_and_none_where_it_names_none() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let plain = configured(data.path(), "");
  let named = Config {
    alert_agents: vec!["agent-a".to_owned()],
    ..plain.clone()
  };
  let heard =
    |config: &Config, agent: &str| config.receiver(scratch.db().clone(), vec![]).sounds_alerts_for(agent);

  assert!(!heard(&plain, "agent-a"));
  assert!(heard(&named, "agent-a"));
  assert!(!heard(&named, "agent-b"));
}

#[test]
fn the_federation_address_names_the_server_and_an_empty_one_turns_it_off() {
  let data = tempfile::tempdir().unwrap();
  let named = |address: &str| {
    let table = format!("[federation]\naddress = \"{address}\"");

    configured(data.path(), &table).server_name().unwrap().map(|name| name.to_string())
  };

  assert_eq!(configured(data.path(), "").server_name(), Ok(None));
  assert_eq!(named(""), None);
  assert_eq!(named("https://console.example/bmo/").as_deref(), Some("console.example/bmo"));
  assert_eq!(named("http://console.example:8080/").as_deref(), Some("console.example:8080"));
}
