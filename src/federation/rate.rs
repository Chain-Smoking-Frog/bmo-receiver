//! How often each other server, and the fetching of their keys, may be asked in a minute.

use std::collections::BTreeMap;
use std::sync::Mutex;

const MINUTE_MS: i64 = 60_000;

#[derive(Default)]
pub struct Rates {
  // Each name's minute and how many it took in it.
  taken: Mutex<BTreeMap<String, (i64, u32)>>,
}

impl Rates {
  /// Takes one of `name`'s `most` for the minute `now` is in, where one is left.
  pub fn take(&self, name: &str, most: u32, now: i64) -> bool {
    let minute = now.div_euclid(MINUTE_MS);
    let mut taken = self.taken.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    taken.retain(|_, (at, _)| *at == minute);
    let (_, count) = taken.entry(name.to_owned()).or_insert((minute, 0));
    if *count >= most {
      return false;
    }
    *count += 1;

    true
  }
}
