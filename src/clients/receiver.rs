//! The receiver, as the hosted tool asks it: the account a supervisor acts as, which is the account agency
//! registers as that supervisor's owner and never another's, and whose words the turn it is answering holds
//! (the receiver's `docs/api.md`, 「Supervisors」). Nothing else in this repository reaches the receiver.

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::Value;

use crate::clients::under_key;
use crate::declared;
use crate::settings::Settings;

/// The unit's name in a sentence.
const NAME: &str = "the receiver";

/// Why the receiver gave the tool no account to act as.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReceiverError {
  /// The settings name no address or no token for it, or its token file does not read.
  #[error("{0}")]
  Unconfigured(String),
  /// It refused the supervisor: it knows no supervisor of that name, or agency registers that one under an
  /// organisation unit or under no owner account at all.
  #[error("{NAME} answered {status} {code}: {error}")]
  Refused {
    status: u16,
    code: String,
    error: String,
  },
  /// Nothing answered at its address, or not in the shape its document states.
  #[error("{NAME} did not answer: {0}")]
  Unreached(String),
}

/// What the receiver told of one supervisor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Acting {
  /// The account's id written out, which is the owner key it gives this service (`docs/api.md`, 「Owners」).
  pub account: String,
  /// Whether every word of the turn the supervisor is answering is that person's own. `None` where the
  /// receiver answered no such thing, which stands for false: nothing is personal until it is said.
  pub personal_turn: Option<bool>,
  /// The folders of that account's own ground, which a path a call names is opened within; none where the
  /// receiver names none.
  pub folders: Vec<PathBuf>,
}

/// The receiver's account for one supervisor, as it answers `GET /acting-account`; only what this reads.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Told {
  account: Value,
  personal_turn: Option<bool>,
  folders: Option<Vec<PathBuf>>,
}

/// The receiver at the address the settings name, with its token.
#[derive(Clone, Debug)]
pub struct Receiver {
  http: reqwest::Client,
  address: String,
  token: String,
  /// The tool host's key, the bearer tried before the token: the hosted tool alone asks the receiver.
  key: Option<String>,
}

impl Receiver {
  /// The receiver the deployment's settings name, asked over the road its address gives: its socket beside
  /// its port where one answers on this machine, its address everywhere else. Refused where the settings
  /// leave its address or its token out, since then no call can reach a person.
  pub fn of(settings: &Settings) -> Result<Self, ReceiverError> {
    let address = settings.receiver.address.trim_end_matches('/');
    let token = settings.receiver.token.trim();
    let unnamed = |what| ReceiverError::Unconfigured(format!("the settings name no {what} for {NAME}"));

    if address.is_empty() {
      return Err(unnamed("address"));
    }
    if token.is_empty() {
      return Err(unnamed("token"));
    }

    Ok(Self {
      http: bmo_app_transport::apply(reqwest::Client::builder(), address)
        .build()
        .unwrap_or_default(),
      address: address.to_owned(),
      token: token.to_owned(),
      key: declared::unit_key(settings, "agency").ok(),
    })
  }

  /// What `supervisor` is to act as: its own owner account, never another's, beside the reading of the turn
  /// that supervisor is answering. Refused where the receiver knows no supervisor of that name, or where
  /// agency registers it under an organisation unit or no owner account.
  pub async fn acting_for(&self, supervisor: &str) -> Result<Acting, ReceiverError> {
    let asked = self
      .http
      .get(format!("{}/acting-account", self.address))
      .query(&[("supervisor", supervisor)]);
    let unreachable = |why: String| ReceiverError::Unreached(why);
    let answer = under_key("the receiver", asked, self.key.as_deref(), &self.token)
      .await
      .map_err(|why| unreachable(why.to_string()))?;
    let status = answer.status();
    let read: Value = answer.json().await.map_err(|why| unreachable(why.to_string()))?;

    if !status.is_success() {
      let named = |key: &str| read.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();

      return Err(ReceiverError::Refused {
        status: status.as_u16(),
        code: named("code"),
        error: named("error"),
      });
    }

    let told: Told = serde_json::from_value(read).map_err(|why| unreachable(why.to_string()))?;
    let account = match &told.account {
      Value::Number(number) => number.to_string(),
      Value::String(text) if !text.is_empty() => text.to_owned(),
      _ => String::new(),
    };

    if account.is_empty() {
      return Err(unreachable(format!("no account was answered for supervisor {supervisor}")));
    }

    Ok(Acting {
      account,
      personal_turn: told.personal_turn,
      folders: told.folders.unwrap_or_default(),
    })
  }
}
