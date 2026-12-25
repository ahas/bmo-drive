//! The road drive's calls to another unit travel: the unit's socket beside its port where one answers
//! on this machine, its address everywhere else (`docs/api.md`, 「Calls this service makes」).
//!
//! The node client is the repository's client of a unit's address, so the road is checked from its side:
//! a stand-in machines service answers the route with the road it was reached by.

use axum::Json;
use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;
use bmo_drive::clients::machines::{Node, NodeError};
use serde_json::json;

/// A stand-in machines service, answering each route the node client calls with the road it was reached
/// by: a refusal of one node's connection, and a node list read whole.
fn stand_in(road: &'static str) -> Router {
  let said = Json(json!({ "code": "road", "error": road }));
  let listed = Json(json!({
    "items": [{ "name": road, "label": road, "thisMachine": false }],
    "more": false,
  }));
  Router::new()
    .route(
      "/nodes/{name}/target",
      get(move || async move { (StatusCode::NOT_FOUND, said.clone()) }),
    )
    .route("/nodes", get(move || async move { listed.clone() }))
}

/// The road the stand-in named, in its refusal of a node's connection and again in the name it listed.
async fn roads_a_call_took(base: &str) -> (String, String) {
  let node = Node::new(base, "node-token");
  let refused = match node.target("node").await {
    Err(NodeError::Refused { message, .. }) => message,
    other => panic!("the stand-in answered the ask otherwise: {other:?}"),
  };
  let listed = node
    .nodes()
    .await
    .expect("the stand-in listed its nodes")
    .into_iter()
    .next()
    .expect("the stand-in named one node")
    .name;
  (refused, listed)
}

#[tokio::test]
async fn a_call_to_a_unit_with_a_socket_beside_its_port_is_answered_on_that_socket() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let sockets = bmo_app_transport::beside(&listener);
  let held = sockets.into_iter().next().expect("the socket beside the port");
  // The road is answered by the listener and the path kept by its standing: the test serves on the
  // one and clears the other once its own assertions have run.
  let (on_socket, standing) = held.into_parts();
  let over_address = tokio::spawn(async move { axum::serve(listener, stand_in("address")).await });
  let over_socket = tokio::spawn(async move { axum::serve(on_socket, stand_in("socket")).await });

  let (refused, listed) = roads_a_call_took(&base).await;

  assert_eq!(refused, "socket", "a refused ask reached the unit by its socket");
  assert_eq!(listed, "socket", "a read call reached the unit by its socket");
  over_address.abort();
  over_socket.abort();
  drop(standing);
}

#[tokio::test]
async fn a_call_to_a_unit_with_no_socket_beside_its_port_is_answered_on_its_address() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  if let Some(standing) = bmo_app_transport::path_for(&base) {
    let _ = std::fs::remove_file(standing);
  }
  let over_address = tokio::spawn(async move { axum::serve(listener, stand_in("address")).await });

  let (refused, listed) = roads_a_call_took(&base).await;

  assert_eq!(refused, "address", "with no socket the address carries the ask");
  assert_eq!(listed, "address", "with no socket the address carries a read");
  over_address.abort();
}
