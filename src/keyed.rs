//! `keyed` written into a configuration that lists no unit, the rest of the file as it stood.

use std::fs;
use std::io::Write;
use std::path::Path;

use crate::config::Config;

/// Writes `units` as the configuration's `keyed` where it names none, and answers whether it wrote.
pub fn fill(path: &Path, units: &[String]) -> Result<bool, String> {
  let failed = |why: String| format!("{}: {why}", path.display());
  let target = path.canonicalize().map_err(|why| failed(why.to_string()))?;
  let text = fs::read_to_string(&target).map_err(|why| failed(why.to_string()))?;
  let held: toml::Table = toml::from_str(&text).map_err(|why| failed(why.to_string()))?;

  if held.contains_key("keyed") {
    return Ok(false);
  }

  // A top-level key stands before the first table, and a JSON array of strings is a TOML one.
  let list = serde_json::to_string(units).map_err(|why| failed(why.to_string()))?;
  let whole = format!("keyed = {list}\n{text}");

  toml::from_str::<Config>(&whole).map_err(|why| failed(why.to_string()))?;

  let folder = target.parent().ok_or_else(|| failed("no folder holds it".to_owned()))?;
  let mode = fs::metadata(&target).map_err(|why| failed(why.to_string()))?.permissions();
  let mut temporary = tempfile::NamedTempFile::new_in(folder).map_err(|why| failed(why.to_string()))?;

  temporary.write_all(whole.as_bytes()).map_err(|why| failed(why.to_string()))?;
  fs::set_permissions(temporary.path(), mode).map_err(|why| failed(why.to_string()))?;
  temporary.persist(&target).map_err(|why| failed(why.to_string()))?;

  Ok(true)
}
