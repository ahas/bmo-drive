//! The agency service (`docs/api.md`, 「Owners」): the nodes an owner reaches, read from agency's node
//! records on its control port. The port answers plain JSON; a failure is a non-2xx status with `code` and
//! `error`.

use std::path::PathBuf;

use reqwest::Method;
use serde::Deserialize;

/// Agency's control port at the address the settings name, asked with the token the settings' file holds.
#[derive(Clone, Debug)]
pub struct Agency {
  http: reqwest::Client,
  address: String,
  token_file: PathBuf,
}

/// Why the reach read gave no answer.
#[derive(Debug, thiserror::Error)]
pub enum ReachError {
  /// It did not answer, or not as its document says.
  #[error("agency did not answer: {0}")]
  Unreachable(String),
  /// The key is no account agency will read; such an owner reaches no node.
  #[error("agency answered no account for the key")]
  NoAccount,
  /// Agency answers no reach read at all: it stands before the route landed.
  #[error("agency answers no reach read")]
  NoRoute,
  /// It refused or failed for another reason.
  #[error("agency refused ({code}): {error}")]
  Refused { code: String, error: String },
}

#[derive(Deserialize)]
struct Reach {
  nodes: Vec<String>,
}

impl Agency {
  pub fn new(address: &str, token_file: PathBuf) -> Self {
    Self {
      http: reqwest::Client::new(),
      address: address.trim_end_matches('/').to_owned(),
      token_file,
    }
  }

  /// The control token, read again for each ask so a rotated file is taken up without a restart.
  fn token(&self) -> Result<String, ReachError> {
    std::fs::read_to_string(&self.token_file)
      .map(|token| token.trim().to_owned())
      .map_err(|why| ReachError::Unreachable(format!("{}: {why}", self.token_file.display())))
  }

  /// Whether the settings name an agency to ask at all. Where they name none, no record is read and
  /// machines stand as the administrator's alone.
  pub fn asked(&self) -> bool {
    !self.address.is_empty()
  }

  /// The node names `account` reaches: `GET /nodes/reach?account=`. An owner key agency will not read as an
  /// account reaches nothing, which is said apart so the caller can fail closed without an upstream fault.
  pub async fn reached(&self, account: &str) -> Result<Vec<String>, ReachError> {
    let answer = self
      .http
      .request(Method::GET, format!("{}/nodes/reach", self.address))
      .query(&[("account", account)])
      .bearer_auth(self.token()?)
      .send()
      .await
      .map_err(|why| ReachError::Unreachable(why.to_string()))?;
    let status = answer.status();

    // A service that holds no such route, or none that reads the key as an account, answers without a JSON
    // body of its own, so both are read off the status before any body is.
    if status == reqwest::StatusCode::BAD_REQUEST {
      return Err(ReachError::NoAccount);
    }

    if status == reqwest::StatusCode::NOT_FOUND {
      return Err(ReachError::NoRoute);
    }

    let body: serde_json::Value =
      answer.json().await.map_err(|why| ReachError::Unreachable(why.to_string()))?;

    if !status.is_success() {
      let code = body.get("code").and_then(serde_json::Value::as_str).unwrap_or("failed");
      let error = body.get("error").and_then(serde_json::Value::as_str).unwrap_or_default();

      return Err(ReachError::Refused {
        code: code.to_owned(),
        error: error.to_owned(),
      });
    }

    let read: Reach =
      serde_json::from_value(body).map_err(|why| ReachError::Unreachable(why.to_string()))?;

    Ok(read.nodes)
  }
}
