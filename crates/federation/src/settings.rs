//! A room's settings and a change to them.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuccessionMode {
  #[default]
  Vote,
  JoinOrder,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
  pub title: String,
  pub supervisors_allowed: bool,
  pub supervisor_messages_per_10min: u32,
  pub supervisors_answer_each_other: bool,
  pub succession_wait_secs: u64,
  pub succession_mode: SuccessionMode,
  pub vote_early_close: bool,
  pub succession_period_secs: u64,
  pub history_visible: bool,
}

impl Default for Settings {
  fn default() -> Self {
    Self {
      title: String::new(),
      supervisors_allowed: true,
      supervisor_messages_per_10min: 5,
      supervisors_answer_each_other: false,
      succession_wait_secs: 7 * 24 * 60 * 60,
      succession_mode: SuccessionMode::Vote,
      vote_early_close: true,
      succession_period_secs: 3 * 24 * 60 * 60,
      history_visible: true,
    }
  }
}

/// The content of a settings event: the fields it changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SettingsChange {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub supervisors_allowed: Option<bool>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub supervisor_messages_per_10min: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub supervisors_answer_each_other: Option<bool>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub succession_wait_secs: Option<u64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub succession_mode: Option<SuccessionMode>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub vote_early_close: Option<bool>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub succession_period_secs: Option<u64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub history_visible: Option<bool>,
}

impl SettingsChange {
  /// Whether it changes a setting the owner alone may change.
  pub fn is_owners(&self) -> bool {
    self.succession_wait_secs.is_some()
      || self.succession_mode.is_some()
      || self.vote_early_close.is_some()
      || self.succession_period_secs.is_some()
      || self.history_visible.is_some()
  }

  pub(crate) fn apply(&self, settings: &mut Settings) {
    let change = self.clone();
    let Settings {
      title,
      supervisors_allowed,
      supervisor_messages_per_10min,
      supervisors_answer_each_other,
      succession_wait_secs,
      succession_mode,
      vote_early_close,
      succession_period_secs,
      history_visible,
    } = settings;
    set(title, change.title);
    set(supervisors_allowed, change.supervisors_allowed);
    set(supervisor_messages_per_10min, change.supervisor_messages_per_10min);
    set(supervisors_answer_each_other, change.supervisors_answer_each_other);
    set(succession_wait_secs, change.succession_wait_secs);
    set(succession_mode, change.succession_mode);
    set(vote_early_close, change.vote_early_close);
    set(succession_period_secs, change.succession_period_secs);
    set(history_visible, change.history_visible);
  }
}

fn set<T>(field: &mut T, change: Option<T>) {
  if let Some(value) = change {
    *field = value;
  }
}
