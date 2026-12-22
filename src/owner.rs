//! The owner a request acts for (`docs/api.md`, 「Owners」): the opaque key the caller hands in `Owner-Key`,
//! taken as given and compared exactly. What the key reaches beside its own space is the account service's
//! relations' answer (`access`, `files::reach`), never a standing of the key's own.

use crate::http::Refused;

/// The header naming the owner a request acts for.
pub const OWNER_KEY: &str = "owner-key";

// The longest key the service takes, in characters.
pub(crate) const KEY_MOST: usize = 200;

/// One owner, by its key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
  pub key: String,
}

impl Owner {
  /// The owner of `key`.
  pub fn of_key(key: impl Into<String>) -> Self {
    Self { key: key.into() }
  }

  /// The owner of a key, refused where there is none or it is longer than 200 characters.
  pub fn keyed(key: Option<&str>) -> Result<Self, Refused> {
    match key {
      Some(key) if !key.is_empty() && key.chars().count() <= KEY_MOST => Ok(Self::of_key(key)),
      Some(key) if !key.is_empty() => {
        Err(Refused::bad_request("the owner key is longer than 200 characters"))
      }
      _ => Err(
        Refused::forbidden("the route needs an owner key, Owner-Key")
          .who_may("a call naming the owner it acts for in Owner-Key")
          .next("Call through the console, which sets Owner-Key, or name the owner key in Owner-Key."),
      ),
    }
  }
}
