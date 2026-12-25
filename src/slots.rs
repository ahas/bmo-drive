//! The services filling the slots the drive uses (bmo-app-sdk's `docs/slots.md`), found by the slot's name in the
//! account service's list of attachments.

use bmo_app_service::attach::{Account, Attachment, Slots};

/// The slot of the machines and what runs on them.
pub const MACHINES: &str = "agency/machines";
/// The slot of the office page.
pub const OFFICE: &str = "common/office";

/// The fillers of the slots, the list they are read off kept as long as `Slots` keeps it.
#[derive(Debug)]
pub struct Filled {
  slots: Option<Slots>,
}

impl Filled {
  /// The list read at the account service at `address` under its `token` and the drive's `key`; without a key no
  /// list is read.
  pub fn new(address: &str, token: &str, key: Option<&str>) -> Self {
    Self {
      slots: key.map(|key| Slots::new(Account::new(address, token, key))),
    }
  }

  /// The service filling `slot`; none where nothing does.
  pub async fn first(&self, slot: &str) -> Result<Option<Attachment>, String> {
    let slots = self.slots.as_ref().ok_or("the drive holds no key of its own to read it under")?;

    slots
      .first(slot)
      .await
      .map_err(|why| format!("who fills {slot} could not be read: {why}"))
  }
}
