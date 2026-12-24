//! Whose account a call of the hosted tool acts for, and what that account may reach (`docs/api.md`,
//! 「The hosted tool」). One road, taken before any entry touches a place: the session record's holder, never
//! an argument, asked of the receiver, which answers the holder's own owner account, whose words the turn it is
//! answering holds and the folders of its own ground; whether that account reaches this machine's node is the
//! drive service's own `GET /owner`, which asks the account service's relations. Nothing of a person is reached on a turn that is not their
//! own, and no supervisor's absence of an account falls back to another account.

use std::path::PathBuf;

use bmo_app_transport::Ground;

use crate::client::DriveClient;
use crate::clients::receiver::{Receiver, ReceiverError};
use crate::declared;
use crate::settings::Settings;

/// The person one call acts for, as the receiver stated them.
pub struct Person {
  /// The drive owner key of their account: the id the receiver answered, never another's.
  pub account: String,
  /// How far a path the call names reaches on the machine it runs on (`docs/api.md`, 「The hosted tool」): the
  /// whole machine for an account the drive service answers as reaching this machine's node, and for every other
  /// the folders of its own ground the receiver answered, nothing where it answered none.
  ///
  /// The tool's executable is started by the tool host and reads and writes with the host's own hands, which
  /// are those of the machine's owner user, while every account not reaching this machine's node works within
  /// an isolation home of its own (bmo-agency's `docs/account-isolation.md`). The service's answers alone set
  /// it: no argument names it.
  pub ground: Ground,
}

/// The person the session's holder `supervisor` acts for: the account agency registers as its owner, and never
/// another's. `room` is the room the call comes from, whose turns alone are judged, every turn where none is
/// told. Refused with the English sentence the caller reads, before anything of a place is touched.
pub async fn decide(settings: &Settings, supervisor: &str, room: Option<i64>) -> Result<Person, String> {
  if supervisor.trim().is_empty() {
    return Err("the session names no one holding it, so the call has no person to act for".to_owned());
  }

  let asked = |why| format!("the receiver could not be asked: {why}");
  let receiver = Receiver::of(settings).map_err(asked)?;
  let acting = receiver.acting_for(supervisor, room).await.map_err(|why| match why {
    ReceiverError::Refused { .. } => format!("{supervisor} has no account of its own to act as: {why}"),
    other => asked(other),
  })?;

  match acting.personal_round {
    Some(true) => {
      let owner = DriveClient::of_settings(settings)
        .with_key(declared::unit_key(settings, "agency").ok())
        .with_owner(acting.account.to_string())
        .owner()
        .await
        .map_err(|why| format!("the drive service could not say what {} reaches: {why}", acting.account))?;

      Ok(Person {
        ground: if owner.this_machine {
          Ground::WholeMachine
        } else {
          Ground::Own(acting.folders.unwrap_or_default().into_iter().map(PathBuf::from).collect())
        },
        account: acting.account.to_string(),
      })
    }
    Some(false) => Err(format!(
      "{supervisor} is answering a turn whose words are not all its own person's: a drive entry reads and \
       writes only for the person whose own words the turn answers"
    )),
    None => Err(format!(
      "the receiver said nothing of whose words {supervisor} is answering, so the turn cannot be judged: a \
       drive entry reads and writes only where every word of the turn is its own person's"
    )),
  }
}
