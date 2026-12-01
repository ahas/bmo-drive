//! What the node service answers, as this service reads it (`docs/api.md`, 「The node service」): the node
//! list read page after page, each kind of connection read out of the one shape the node service answers
//! it in, and a refusal kept under the node service's own code. The node service is stood in on a
//! loopback port; every stand-in takes the bearer token, so a call that sent none would be refused.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::{Path as PathParts, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};

use bmo_drive::clients::node::{Node, NodeError, Target};

const TOKEN: &str = "node-token";

/// The bearer the stands-in take, or the answer a call without it gets.
const BEARER: &str = "Bearer node-token";

fn refused(status: StatusCode, code: &str, error: &str) -> (StatusCode, Json<Value>) {
  (status, Json(json!({ "code": code, "error": error })))
}

/// Whether the call came as itself.
fn took_token(headers: &HeaderMap) -> bool {
  headers.get(axum::http::header::AUTHORIZATION).and_then(|one| one.to_str().ok()) == Some(BEARER)
}

async fn stand_in(app: Router) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, app).await });

  address
}

/// The node list as the node service answers it: `items` and a `more` mark, the next page asked with the
/// last node's name as `after`. Two pages stand here, so a reading that stops at the first is caught.
fn listed(name: &str, this_machine: bool) -> Value {
  json!({
    "name": name,
    "label": name.to_uppercase(),
    "kind": "ssh",
    "ownership": "shared",
    "state": "connected",
    "thisMachine": this_machine
  })
}

#[tokio::test]
async fn the_node_list_is_read_page_after_page() {
  let cursors = Arc::new(Mutex::new(Vec::<String>::new()));
  let seen = cursors.clone();
  let app = Router::new().route(
    "/nodes",
    get(move |headers: HeaderMap, Query(asked): Query<HashMap<String, String>>| {
      let seen = seen.clone();

      async move {
        if !took_token(&headers) {
          return refused(StatusCode::UNAUTHORIZED, "unauthorized", "no token");
        }

        let after = asked.get("after").cloned().unwrap_or_default();
        seen.lock().expect("the cursors are kept").push(after.clone());

        let page = match after.as_str() {
          "" => json!({ "items": [listed("desk", false), listed("here", true)], "more": true }),
          "here" => json!({ "items": [listed("card", false)], "more": false }),
          other => {
            return refused(
              StatusCode::BAD_REQUEST,
              "bad-request",
              &format!("after names no listed node: {other}"),
            );
          }
        };

        (StatusCode::OK, Json(page))
      }
    }),
  );
  let node = Node::new(&stand_in(app).await, TOKEN);

  let nodes = node.nodes().await.expect("the whole list is read");

  assert_eq!(
    nodes.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(),
    ["desk", "here", "card"],
    "a list handed over in pages stands as one list"
  );
  assert_eq!(
    nodes
      .iter()
      .filter(|one| one.this_machine)
      .map(|one| one.name.as_str())
      .collect::<Vec<_>>(),
    ["here"],
    "the entry the list marks as this machine is known by it"
  );
  assert_eq!(
    *cursors.lock().expect("the cursors are kept"),
    [String::new(), "here".to_owned()],
    "the next page is asked with the last node read"
  );
}

/// One node of each kind, each answered the whole way the node service answers it, the other kind's
/// fields null.
async fn nodes_answering_targets() -> Node {
  let app = Router::new().route(
    "/nodes/{name}/target",
    get(|headers: HeaderMap, PathParts(name): PathParts<String>| async move {
      if !took_token(&headers) {
        return refused(StatusCode::UNAUTHORIZED, "unauthorized", "no token");
      }

      let target = match name.as_str() {
        "linux" => json!({
          "nodeName": "linux",
          "kind": "ssh",
          "role": null,
          "host": "node.example",
          "port": 2200,
          "user": "tester",
          "keyPath": "~/.ssh/id_test",
          "shell": "posix",
          "sshOptions": ["BatchMode=yes", "ConnectTimeout=10"],
          "sshArgs": ["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-i", "/home/tester/.ssh/id_test", "-p", "2200", "tester@node.example"],
          "hubId": null,
          "hubAddress": null,
          "hubTokenFile": null,
          "agentName": null
        }),
        "desk" => json!({
          "nodeName": "desk",
          "kind": "hub",
          "role": null,
          "host": null,
          "port": null,
          "user": null,
          "keyPath": null,
          "shell": "posix",
          "sshOptions": [],
          "sshArgs": [],
          "hubId": 1,
          "hubAddress": "http://hub.example",
          "hubTokenFile": "~/.config/hub/token.env",
          "agentName": "desk-1"
        }),
        // A row missing what its connection needs is refused rather than answered half.
        "half" => {
          return refused(StatusCode::UNPROCESSABLE_ENTITY, "incomplete", "the node holds no host");
        }
        other => return refused(StatusCode::NOT_FOUND, "not-found", &format!("no node {other}")),
      };

      (StatusCode::OK, Json(target))
    }),
  );

  Node::new(&stand_in(app).await, TOKEN)
}

#[tokio::test]
async fn each_kind_of_connection_is_read_by_its_kind() {
  let node = nodes_answering_targets().await;

  assert_eq!(
    node.target("linux").await.expect("an ssh login is read"),
    Target::Ssh {
      ssh_args: [
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=10",
        "-i",
        "/home/tester/.ssh/id_test",
        "-p",
        "2200",
        "tester@node.example",
      ]
      .map(String::from)
      .to_vec(),
      shell: Some("posix".to_owned()),
    },
    "the batch login is the connection's own arguments"
  );
  assert_eq!(
    node.target("desk").await.expect("a hub connection is read"),
    Target::Hub {
      hub_address: "http://hub.example".to_owned(),
      hub_token_file: "~/.config/hub/token.env".to_owned(),
      agent_name: "desk-1".to_owned(),
    },
    "a hub node is reached through the hub its connection names"
  );
}

#[tokio::test]
async fn a_refusal_is_kept_under_the_node_service_own_code() {
  let node = nodes_answering_targets().await;

  let Err(NodeError::Refused { code, message }) = node.target("half").await else {
    panic!("a node the service will not lay out is refused, not unreadable");
  };

  assert_eq!(code, "incomplete");
  assert!(message.contains("no host"), "the service's own sentence is kept with its code");
}
