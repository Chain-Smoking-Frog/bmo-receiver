//! `keyed` brought to hold every unit a deployment names, the rest of the file as it stood.

use std::fs;
use std::io::Write;
use std::path::Path;

use toml_edit::DocumentMut;

use crate::config::Config;

/// Writes `units` as the configuration's `keyed` where it has no such list, adds to a list that stands the units it
/// lacks, and answers whether it wrote.
pub fn fill(path: &Path, units: &[String]) -> Result<bool, String> {
  let failed = |why: String| format!("{}: {why}", path.display());
  let target = path.canonicalize().map_err(|why| failed(why.to_string()))?;
  let text = fs::read_to_string(&target).map_err(|why| failed(why.to_string()))?;
  let mut held: DocumentMut = text.parse().map_err(|why: toml_edit::TomlError| failed(why.to_string()))?;
  let whole = if let Some(item) = held.get_mut("keyed") {
    let list = item.as_array_mut().ok_or_else(|| failed("`keyed` is no list".to_owned()))?;
    let missing: Vec<&String> = units
      .iter()
      .filter(|unit| list.iter().all(|held| held.as_str() != Some(unit.as_str())))
      .collect();

    if missing.is_empty() {
      return Ok(false);
    }

    for unit in missing {
      list.push(unit.as_str());
    }

    held.to_string()
  } else {
    // A top-level key stands before the first table, and a JSON array of strings is a TOML one.
    let list = serde_json::to_string(units).map_err(|why| failed(why.to_string()))?;

    format!("keyed = {list}\n{text}")
  };

  toml::from_str::<Config>(&whole).map_err(|why| failed(why.to_string()))?;

  let folder = target.parent().ok_or_else(|| failed("no folder holds it".to_owned()))?;
  let mode = fs::metadata(&target).map_err(|why| failed(why.to_string()))?.permissions();
  let mut temporary = tempfile::NamedTempFile::new_in(folder).map_err(|why| failed(why.to_string()))?;

  temporary.write_all(whole.as_bytes()).map_err(|why| failed(why.to_string()))?;
  fs::set_permissions(temporary.path(), mode).map_err(|why| failed(why.to_string()))?;
  temporary.persist(&target).map_err(|why| failed(why.to_string()))?;

  Ok(true)
}
