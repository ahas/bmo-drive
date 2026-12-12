//! The account service, bmo-web (`docs/api.md`, 「The account service」): the platform's one relation store, asked
//! whether a person holds a relation on something this service keeps, and told who owns it and who it is shared
//! with. Every route is under the server's bearer token the settings name, beside the drive's own key as
//! `Caller-Key`.

use std::time::Duration;

use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::clients::{refused, said_retry};

/// The account service at the address the settings name, asked with the token the settings hold.
#[derive(Clone, Debug)]
pub struct Web {
  http: reqwest::Client,
  address: String,
  token: String,
  /// The drive's own key, sent as `Caller-Key`.
  key: Option<String>,
}

/// How long one ask may take before it counts as unanswered, so a stalled account service refuses rather than
/// holds a request.
const ASK_TIMEOUT: Duration = Duration::from_secs(5);

/// Why a relation was neither answered nor written.
#[derive(Debug, thiserror::Error)]
pub enum RelationError {
  /// The settings name no account service.
  #[error("no account service is named in the settings, accounts.address")]
  Unnamed,
  /// It did not answer, or not as its document says.
  #[error("the account service did not answer: {0}")]
  Unreachable(String),
}

/// One relation: who, in which relation, to what.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Tuple {
  pub subject: String,
  pub relation: &'static str,
  pub object: String,
  /// When the relation ends, in epoch milliseconds; none for one with no end.
  #[serde(rename = "expiresAt", skip_serializing_if = "Option::is_none")]
  pub expires_at: Option<i64>,
}

/// The subject an owner key names, where it is an account's id; any other key names no person.
pub fn account_subject(key: &str) -> Option<String> {
  let id: i32 = key.parse().ok().filter(|id| *id > 0 && key.bytes().all(|byte| byte.is_ascii_digit()))?;

  Some(format!("user:{id}"))
}

impl Tuple {
  /// The person of owner `key` in `relation` to `object`, where the key is an account's id; a key that names
  /// no account is no subject the account service takes, and holds nothing.
  pub fn person(key: &str, relation: &'static str, object: String) -> Option<Self> {
    Some(Self {
      subject: account_subject(key)?,
      relation,
      object,
      expires_at: None,
    })
  }
}

impl Web {
  pub fn new(address: &str, token: &str) -> Self {
    let address = address.trim_end_matches('/').to_owned();

    Self {
      http: bmo_app_transport::apply(reqwest::Client::builder().timeout(ASK_TIMEOUT), &address)
        .build()
        .unwrap_or_default(),
      address,
      token: token.trim().to_owned(),
      key: None,
    }
  }

  /// The same, naming its own unit by `key`.
  pub fn with_key(mut self, key: Option<String>) -> Self {
    self.key = key;
    self
  }

  /// The server's token, where the settings name an account service at all.
  fn token(&self) -> Result<&str, RelationError> {
    if self.address.is_empty() {
      return Err(RelationError::Unnamed);
    }

    if self.token.is_empty() {
      return Err(RelationError::Unreachable("the settings hold no accounts.token".to_owned()));
    }

    Ok(&self.token)
  }

  /// One call to `path` with `body`, its answer's body where it was a success.
  async fn send(&self, method: Method, path: &str, body: &impl Serialize) -> Result<String, RelationError> {
    let token = self.token()?;
    let unreachable = |why: reqwest::Error| RelationError::Unreachable(why.to_string());

    let url = format!("{}{path}", self.address);
    let asked = || self.http.request(method.clone(), &url).bearer_auth(token).json(body);
    let named = match &self.key {
      Some(key) => asked().header("caller-key", key),
      None => asked(),
    };
    let mut answer = named.send().await.map_err(unreachable)?;

    // A release of the account service that does not know the key takes the token alone.
    if self.key.is_some() && refused(answer.status()) {
      said_retry("the account service");
      answer = asked().send().await.map_err(unreachable)?;
    }

    answer.error_for_status().map_err(unreachable)?.text().await.map_err(unreachable)
  }

  /// Whether each relation holds, in the order asked: `POST /relations/checks`.
  pub async fn checks(&self, asked: &[Tuple]) -> Result<Vec<bool>, RelationError> {
    #[derive(Serialize)]
    struct Checks<'a> {
      checks: &'a [Tuple],
    }

    #[derive(Deserialize)]
    struct Allowed {
      allowed: Vec<bool>,
    }

    if asked.is_empty() {
      return Ok(Vec::new());
    }

    let text = self.send(Method::POST, "/relations/checks", &Checks { checks: asked }).await?;
    let answer: Allowed =
      serde_json::from_str(&text).map_err(|why| RelationError::Unreachable(why.to_string()))?;

    if answer.allowed.len() != asked.len() {
      return Err(RelationError::Unreachable(
        "it answered a different number of checks than were asked".to_owned(),
      ));
    }

    Ok(answer.allowed)
  }

  /// Whether the unit `key` belongs to holds `relation` on `object`, and for `acting_for`, a person `user:<id>`,
  /// also whether it acts for them and they hold it: `POST /callers/check`. A key it does not know holds nothing.
  pub async fn caller_holds(
    &self,
    key: &str,
    relation: &str,
    object: &str,
    acting_for: Option<&str>,
  ) -> Result<bool, RelationError> {
    #[derive(Serialize)]
    struct Asked<'a> {
      key: &'a str,
      relation: &'a str,
      object: &'a str,
      #[serde(rename = "for", skip_serializing_if = "Option::is_none")]
      acting_for: Option<&'a str>,
    }

    #[derive(Deserialize)]
    struct Verdict {
      holds: bool,
    }

    let asked = Asked {
      key,
      relation,
      object,
      acting_for,
    };
    let text = self.send(Method::POST, "/callers/check", &asked).await?;

    serde_json::from_str::<Verdict>(&text)
      .map(|verdict| verdict.holds)
      .map_err(|why| RelationError::Unreachable(why.to_string()))
  }

  /// Whether it answers the token at all: `POST /relations/checks` asking nothing, which names no one.
  pub async fn answers(&self) -> Result<(), RelationError> {
    self
      .send(Method::POST, "/relations/checks", &serde_json::json!({ "checks": [] }))
      .await
      .map(drop)
  }

  /// Writes one relation; one that stands already changes nothing: `PUT /relations`.
  pub async fn write(&self, tuple: &Tuple) -> Result<(), RelationError> {
    self.send(Method::PUT, "/relations", tuple).await.map(drop)
  }

  /// Removes one relation; one that does not stand changes nothing: `DELETE /relations`.
  pub async fn remove(&self, tuple: &Tuple) -> Result<(), RelationError> {
    self.send(Method::DELETE, "/relations", tuple).await.map(drop)
  }
}
