//! Keys a release no longer reads, taken out of the configuration before the release reads it, the file as it
//! stood kept beside it for the release before this one.

use std::fs;
use std::io::Write;
use std::path::Path;

use toml_edit::DocumentMut;

use crate::config::Config;

/// What the file as it stood before a drop is kept under, beside the file.
pub const KEPT: &str = "toml.before-drop";

/// Writes the configuration again without `keys`, the rest as it stood, and answers which it held.
pub fn drop_settings(path: &Path, keys: &[String]) -> Result<Vec<String>, String> {
  let failed = |why: String| format!("{}: {why}", path.display());
  let target = path.canonicalize().map_err(|why| failed(why.to_string()))?;
  let text = fs::read_to_string(&target).map_err(|why| failed(why.to_string()))?;
  let mut held: DocumentMut = text.parse().map_err(|why: toml_edit::TomlError| failed(why.to_string()))?;
  let dropped: Vec<String> = keys.iter().filter(|key| held.remove(key).is_some()).cloned().collect();

  if dropped.is_empty() {
    return Ok(dropped);
  }

  let whole = held.to_string();

  toml::from_str::<Config>(&whole).map_err(|why| failed(why.to_string()))?;

  let folder = target.parent().ok_or_else(|| failed("no folder holds it".to_owned()))?;
  let mode = fs::metadata(&target).map_err(|why| failed(why.to_string()))?.permissions();
  let mut temporary = tempfile::NamedTempFile::new_in(folder).map_err(|why| failed(why.to_string()))?;

  temporary.write_all(whole.as_bytes()).map_err(|why| failed(why.to_string()))?;
  fs::set_permissions(temporary.path(), mode).map_err(|why| failed(why.to_string()))?;
  fs::copy(&target, target.with_extension(KEPT)).map_err(|why| failed(why.to_string()))?;
  temporary.persist(&target).map_err(|why| failed(why.to_string()))?;

  Ok(dropped)
}
