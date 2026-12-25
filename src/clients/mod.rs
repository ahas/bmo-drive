//! The clients of the other services this one calls, one module to each, holding only the calls this
//! service makes (`docs/api.md`, 「Calls this service makes」).

pub mod machines;
pub mod receiver;
pub mod web;

use std::collections::BTreeSet;
use std::sync::Mutex;

use reqwest::{RequestBuilder, Response, StatusCode};

/// Whether a callee refused who asked: the answer after which the old way is tried once.
pub fn refused(status: StatusCode) -> bool {
  matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
}

/// Says once for each callee that it refused a unit's key.
pub fn said_retry(peer: &'static str) {
  static SAID: Mutex<BTreeSet<&str>> = Mutex::new(BTreeSet::new());

  if SAID.lock().is_ok_and(|mut said| said.insert(peer)) {
    eprintln!("bmo-drive: {peer} refused the unit's key; asked under the token");
  }
}

/// A request sent under `key` where one is held, and under `token` where none is or `peer` refuses the key.
pub async fn under_key(
  peer: &'static str,
  request: RequestBuilder,
  key: Option<&str>,
  token: &str,
) -> reqwest::Result<Response> {
  if let Some(key) = key
    && let Some(again) = request.try_clone()
  {
    let answer = request.bearer_auth(key).send().await?;

    if !refused(answer.status()) {
      return Ok(answer);
    }

    said_retry(peer);
    return again.bearer_auth(token).send().await;
  }

  request.bearer_auth(token).send().await
}
