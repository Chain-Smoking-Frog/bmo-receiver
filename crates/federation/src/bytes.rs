//! Fixed-length byte values written as unpadded base64url.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::Error;

pub(crate) fn encode(bytes: &[u8]) -> String {
  URL_SAFE_NO_PAD.encode(bytes)
}

pub(crate) fn decode(text: &str, what: &'static str) -> Result<Vec<u8>, Error> {
  URL_SAFE_NO_PAD.decode(text).map_err(|_| Error::Malformed(what))
}

/// Bytes of any length that read and write as base64url text.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Bytes(pub Vec<u8>);

impl TryFrom<String> for Bytes {
  type Error = Error;

  fn try_from(text: String) -> Result<Self, Error> {
    decode(&text, "base64url text").map(Self)
  }
}

impl From<Bytes> for String {
  fn from(bytes: Bytes) -> String {
    encode(&bytes.0)
  }
}

/// A newtype over `$len` bytes that reads and writes as base64url text.
macro_rules! byte_text {
  ($(#[$doc:meta])* $name:ident, $len:literal, $what:literal) => {
    $(#[$doc])*
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
    #[serde(try_from = "String", into = "String")]
    pub struct $name(pub [u8; $len]);

    impl std::str::FromStr for $name {
      type Err = $crate::Error;

      fn from_str(text: &str) -> Result<Self, Self::Err> {
        let bytes = $crate::bytes::decode(text, $what)?;
        bytes.try_into().map(Self).map_err(|_| $crate::Error::Malformed($what))
      }
    }

    impl TryFrom<String> for $name {
      type Error = $crate::Error;

      fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
      }
    }

    impl std::fmt::Display for $name {
      fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&$crate::bytes::encode(&self.0))
      }
    }

    impl std::fmt::Debug for $name {
      fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{}({self})", stringify!($name))
      }
    }

    impl From<$name> for String {
      fn from(value: $name) -> String {
        value.to_string()
      }
    }
  };
}

pub(crate) use byte_text;
