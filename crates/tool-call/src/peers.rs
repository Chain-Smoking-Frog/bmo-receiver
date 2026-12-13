//! Where the units a tool answers through are found (docs/chat-mcp.md, 「Where each unit is found」): the
//! variables the tool's own environment names, else those the unit's `tool-env` verb wrote into its env file
//! under the record's data root, since the tool host hands a placed executable a clean environment.

use std::path::Path;

use receiver_ports::http::Peer;

/// The variable naming the port agency's server answers on.
pub const AGENCY_PORT_VARIABLE: &str = "AGENCY_CONTROL_PORT";

/// The variable naming the bearer token agency's server takes.
pub const AGENCY_TOKEN_VARIABLE: &str = "AGENCY_CONTROL_TOKEN";

/// The env file under the data root agency's server takes its own environment from.
pub const AGENCY_ENV_FILE: &str = "env/agency.env";

/// The port agency's server answers on where none is named (agency's docs/api.md, 「The control port」).
pub const AGENCY_PORT: u16 = 3220;

// One variable: this process's environment first, then the env file's.
fn variable(name: &str, file: &[(String, String)]) -> Option<String> {
  std::env::var(name)
    .ok()
    .or_else(|| file.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone()))
    .map(|value| value.trim().to_owned())
    .filter(|value| !value.is_empty())
}

// Every variable an env file under the data root names, none where there is no such file.
fn named(file: &Path) -> Vec<(String, String)> {
  dotenvy::from_path_iter(file)
    .map(|pairs| pairs.filter_map(Result::ok).collect())
    .unwrap_or_default()
}

/// The unit at an address, under the token it is called with; a unit naming no token is called with none.
fn at(base: &str, token: &str) -> Peer {
  Peer {
    base: base.trim_end_matches('/').to_owned(),
    token: token.to_owned(),
    old_token: None,
  }
}

/// Agency's server the record's call reaches, at the port its variable names or the one it answers on by default,
/// under the token its variable names; refused where no token is named or the port named is none.
pub fn agency(data_root: &Path) -> Result<Peer, String> {
  let path = data_root.join(AGENCY_ENV_FILE);
  let file = named(&path);
  let required = |name: &str| {
    variable(name, &file)
      .ok_or_else(|| format!("{name} is set neither in the environment nor in {}", path.display()))
  };
  let port: u16 = match variable(AGENCY_PORT_VARIABLE, &file) {
    Some(port) => port
      .parse()
      .map_err(|why| format!("{AGENCY_PORT_VARIABLE} `{port}` is not a port: {why}"))?,
    None => AGENCY_PORT,
  };

  Ok(at(&format!("http://127.0.0.1:{port}"), &required(AGENCY_TOKEN_VARIABLE)?))
}
