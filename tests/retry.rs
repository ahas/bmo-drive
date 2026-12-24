//! The drive's own calls (`docs/api.md`, 「Calls this service makes」): under its key first, and under the token
//! it used before once where the callee refuses the key, over a stand-in that records who each call came as.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use bmo_drive::client::DriveClient;
use bmo_drive::clients::node::Node;
use bmo_drive::clients::receiver::Receiver;
use bmo_drive::clients::web::{Tuple, Web};
use serde_json::json;

use crate::support::{KEY_AGENCY, KEY_OWN, Stand, keep_key, scratch, settings};

const TOKEN: &str = "old-token";

/// Each call's path, its bearer and its `Caller-Key`.
type Seen = Arc<Mutex<Vec<(String, String, String)>>>;

/// A stand-in taking the token, and a key only where `takes_keys`.
async fn callee(takes_keys: bool) -> (String, Seen) {
  let seen = Seen::default();
  let record = Arc::clone(&seen);
  let router = Router::new().fallback(move |uri: Uri, headers: HeaderMap| {
    let record = Arc::clone(&record);

    async move { answered(&record, uri.path(), &headers, takes_keys) }
  });
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, router).await });

  (address, seen)
}

fn answered(seen: &Seen, path: &str, headers: &HeaderMap, takes_keys: bool) -> Response {
  let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default();
  let bearer = header("authorization").trim_start_matches("Bearer ").to_owned();
  let key = header("caller-key").to_owned();

  seen
    .lock()
    .expect("the record opens")
    .push((path.to_owned(), bearer.clone(), key.clone()));

  if !takes_keys && (bearer != TOKEN || !key.is_empty()) {
    return (StatusCode::UNAUTHORIZED, axum::Json(json!({ "code": "unauthorized", "error": "no" })))
      .into_response();
  }

  axum::Json(json!({
    "allowed": [true],
    "items": [],
    "more": false,
    "account": 7,
    "administrator": false,
    "ownerKey": "7",
    "thisMachine": false,
    "usedBytes": 0,
    "quotaBytes": 1,
  }))
  .into_response()
}

/// Every call one road makes to a callee: the bearers and keys it came as.
async fn roads(address: &str, name: &str) {
  let asked = Tuple::person("7", "viewer", "drive/space:7".to_owned()).expect("an account");
  let web = Web::new(address, TOKEN).with_key(Some(KEY_OWN.to_owned()));
  assert_eq!(web.checks(&[asked]).await.expect("the checks are answered"), [true]);

  let node = Node::new(address, TOKEN).with_key(Some(KEY_OWN.to_owned()));
  assert!(node.nodes().await.expect("the nodes are listed").is_empty());

  let folder = scratch(name);
  keep_key(&folder, KEY_OWN);
  std::fs::write(folder.join("data/env/identity/agency.token"), KEY_AGENCY).expect("the key is kept");
  let mut settings = settings(
    &folder,
    Stand {
      accounts: address,
      node: address,
      ..Default::default()
    },
  );
  settings.receiver.address = address.to_owned();
  settings.receiver.token = TOKEN.to_owned();
  let receiver = Receiver::of(&settings).expect("the receiver is named");
  assert_eq!(receiver.acting_for("u7", None).await.expect("the account is answered").account, 7);

  let drive = DriveClient::new(address, TOKEN).with_key(Some(KEY_AGENCY.to_owned())).with_owner("7");
  assert_eq!(drive.owner().await.expect("the owner is answered").owner_key, "7");
}

fn came(seen: &Seen) -> Vec<(String, String, String)> {
  seen.lock().expect("the record opens").clone()
}

fn call(path: &str, bearer: &str, key: &str) -> (String, String, String) {
  (path.to_owned(), bearer.to_owned(), key.to_owned())
}

#[tokio::test]
async fn a_callee_that_takes_the_key_is_asked_once() {
  let (address, seen) = callee(true).await;

  roads(&address, "retry-keyed").await;

  assert_eq!(
    came(&seen),
    [
      call("/relations/checks", TOKEN, KEY_OWN),
      call("/nodes", KEY_OWN, ""),
      call("/acting-account", KEY_AGENCY, ""),
      call("/owner", KEY_AGENCY, ""),
    ]
  );
}

#[tokio::test]
async fn a_callee_that_refuses_the_key_is_asked_again_under_the_token() {
  let (address, seen) = callee(false).await;

  roads(&address, "retry-old").await;

  assert_eq!(
    came(&seen),
    [
      call("/relations/checks", TOKEN, KEY_OWN),
      call("/relations/checks", TOKEN, ""),
      call("/nodes", KEY_OWN, ""),
      call("/nodes", TOKEN, ""),
      call("/acting-account", KEY_AGENCY, ""),
      call("/acting-account", TOKEN, ""),
      call("/owner", KEY_AGENCY, ""),
      call("/owner", TOKEN, ""),
    ]
  );
}
