//! The units the service calls, stood in on loopback ports for the tests that need them: the account service's
//! relation store and the node service's list.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use axum::extract::Path as PathParts;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

pub(crate) const WEB_TOKEN: &str = "web-token";

pub(crate) async fn serve_standin(app: Router) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, app).await });

  address
}

fn bearer(headers: &HeaderMap) -> String {
  headers
    .get(axum::http::header::AUTHORIZATION)
    .and_then(|one| one.to_str().ok())
    .unwrap_or_default()
    .to_owned()
}

/// The node list as the node service answers it: this machine's entry, one person's PC and one shared card.
pub(crate) async fn stand_nodes() -> String {
  let app = Router::new().route(
    "/nodes",
    get(|| async {
      Json(json!({
        "items": [
          { "name": "here", "label": "Here", "kind": "ssh", "ownership": "shared", "state": "connected", "thisMachine": true },
          { "name": "pc-7", "label": "PC 7", "kind": "hub", "ownership": "personal", "state": "connected", "thisMachine": false },
          { "name": "cards", "label": "Cards", "kind": "ssh", "ownership": "shared", "state": "connected", "thisMachine": false }
        ],
        "more": false
      }))
    }),
  );
  // No node of this list can be walked here: its target is nowhere to be had.
  let app = app.route(
    "/nodes/{name}/target",
    get(|PathParts(name): PathParts<String>| async move {
      (
        StatusCode::NOT_FOUND,
        Json(json!({ "code": "not-found", "error": format!("{name} answers nothing here") })),
      )
    }),
  );

  serve_standin(app).await
}

/// One relation as the account service takes it.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Tuple {
  pub subject: String,
  pub relation: String,
  pub object: String,
}

/// The relations the stand-in holds, shared with the test that stood it up.
pub(crate) type Held = Arc<Mutex<BTreeSet<Tuple>>>;

impl Tuple {
  /// `subject` in `relation` to `object`.
  pub(crate) fn of(subject: &str, relation: &str, object: &str) -> Self {
    Self {
      subject: subject.to_owned(),
      relation: relation.to_owned(),
      object: object.to_owned(),
    }
  }
}

/// Whether `asked` holds by the relations written alone (the account service's `docs/accounts.md`, 「Relations」):
/// a relation written holds; owning and governing are also editing and viewing, and editing is also viewing; and
/// `member` stands alone. No subject holds anything it was not written.
pub(crate) fn holds(held: &BTreeSet<Tuple>, asked: &Tuple) -> bool {
  let written = |relation: &str| {
    held.contains(&Tuple {
      subject: asked.subject.clone(),
      relation: relation.to_owned(),
      object: asked.object.clone(),
    })
  };

  match asked.relation.as_str() {
    "owner" => written("owner"),
    "admin" => written("admin"),
    "editor" => written("editor") || written("owner") || written("admin"),
    "viewer" => written("viewer") || written("editor") || written("owner") || written("admin"),
    "member" => written("member"),
    _ => false,
  }
}

/// The account service's relation routes over a store holding `written` alone; its address and what it holds.
pub(crate) async fn stand_relations(written: &[Tuple]) -> (String, Held) {
  let held: Held = Arc::new(Mutex::new(written.iter().cloned().collect()));
  let refused = || (StatusCode::UNAUTHORIZED, Json(json!({ "code": "unauthorized", "error": "no token" })));

  let checks = {
    let held = held.clone();

    move |headers: HeaderMap, Json(body): Json<Value>| {
      let held = held.clone();

      async move {
        if bearer(&headers) != format!("Bearer {WEB_TOKEN}") {
          return refused();
        }

        let asked: Vec<Tuple> = serde_json::from_value(body["checks"].clone()).expect("checks read");
        let held = held.lock().expect("the relations are read");
        let allowed: Vec<bool> = asked.iter().map(|one| holds(&held, one)).collect();

        (StatusCode::OK, Json(json!({ "allowed": allowed })))
      }
    }
  };
  let write = {
    let held = held.clone();

    move |headers: HeaderMap, Json(tuple): Json<Tuple>| {
      let held = held.clone();

      async move {
        if bearer(&headers) != format!("Bearer {WEB_TOKEN}") {
          return StatusCode::UNAUTHORIZED;
        }

        held.lock().expect("the relations are written").insert(tuple);
        StatusCode::NO_CONTENT
      }
    }
  };
  let remove = {
    let held = held.clone();

    move |headers: HeaderMap, Json(tuple): Json<Tuple>| {
      let held = held.clone();

      async move {
        if bearer(&headers) != format!("Bearer {WEB_TOKEN}") {
          return StatusCode::UNAUTHORIZED;
        }

        held.lock().expect("the relations are written").remove(&tuple);
        StatusCode::NO_CONTENT
      }
    }
  };
  let app = Router::new()
    .route("/relations/checks", post(checks))
    .route("/relations", put(write).delete(remove));

  (serve_standin(app).await, held)
}

/// The settings lines naming the account service at `address` with its token.
pub(crate) fn accounts_settings(_folder: &std::path::Path, address: &str) -> String {
  format!("[accounts]\naddress = \"{address}\"\ntoken = \"{WEB_TOKEN}\"\n")
}
