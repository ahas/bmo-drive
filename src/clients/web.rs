//! The account service, bmo-web (`docs/api.md`, 「The account service」): the platform's one relation store, asked
//! whether a person holds a relation on something this service keeps, and told who owns it and who it is shared
//! with. Every route is under the server's bearer token the settings name.

use std::time::Duration;

use reqwest::Method;
use serde::{Deserialize, Serialize};

/// The account service at the address the settings name, asked with the token the settings hold.
#[derive(Clone, Debug)]
pub struct Web {
  http: reqwest::Client,
  address: String,
  token: String,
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
}

impl Tuple {
  /// The person of owner `key` in `relation` to `object`, where the key is an account's id; a key that names
  /// no account is no subject the account service takes, and holds nothing.
  pub fn person(key: &str, relation: &'static str, object: String) -> Option<Self> {
    let id: i32 = key.parse().ok().filter(|id| *id > 0 && key.bytes().all(|byte| byte.is_ascii_digit()))?;

    Some(Self {
      subject: format!("user:{id}"),
      relation,
      object,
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
    }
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

    self
      .http
      .request(method, format!("{}{path}", self.address))
      .bearer_auth(token)
      .json(body)
      .send()
      .await
      .and_then(reqwest::Response::error_for_status)
      .map_err(unreachable)?
      .text()
      .await
      .map_err(unreachable)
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
