//! The units the service calls, stood in on loopback ports for the tests that need them: the account service's
//! relation store, agency's reach read and the node service's list.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use axum::extract::{Path as PathParts, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

pub(crate) const AGENCY_TOKEN: &str = "agency-token";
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

/// Agency's reach read, answering `nodes` for the accounts the table names and nothing for the rest; a key
/// it will not read as an account is answered as the real route answers it.
pub(crate) async fn stand_agency(reach: HashMap<String, Vec<String>>) -> String {
  let reach = Arc::new(reach);
  let app = Router::new().route(
    "/nodes/reach",
    get(move |headers: HeaderMap, Query(asked_query): Query<HashMap<String, String>>| {
      let reach = reach.clone();
      let token = bearer(&headers);

      async move {
        if token != format!("Bearer {AGENCY_TOKEN}") {
          return (StatusCode::UNAUTHORIZED, Json(json!({ "code": "unauthorized", "error": "no token" })));
        }

        let account = asked_query.get("account").cloned().unwrap_or_default();

        if account.parse::<i64>().ok().filter(|id| *id > 0).is_none() {
          return (
            StatusCode::BAD_REQUEST,
            Json(
              json!({ "code": "bad-request", "error": "account must be a positive decimal account id" }),
            ),
          );
        }

        (
          StatusCode::OK,
          Json(json!({ "account": account, "nodes": reach.get(&account).cloned().unwrap_or_default() })),
        )
      }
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

/// Whether `asked` holds by the account service's rules (its `docs/accounts.md`, 「Relations」): a relation
/// written holds; owning and governing are also editing and viewing, and editing is also viewing; `member` stands
/// alone; and every platform administrator governs every object, though owns none.
fn holds(held: &BTreeSet<Tuple>, administrators: &[String], asked: &Tuple) -> bool {
  let written = |relation: &str| {
    held.contains(&Tuple {
      subject: asked.subject.clone(),
      relation: relation.to_owned(),
      object: asked.object.clone(),
    })
  };
  let governs = administrators.contains(&asked.subject);

  match asked.relation.as_str() {
    "owner" => written("owner"),
    "admin" => written("admin") || governs,
    "editor" => written("editor") || written("owner") || written("admin") || governs,
    "viewer" => written("viewer") || written("editor") || written("owner") || written("admin") || governs,
    "member" => written("member"),
    _ => false,
  }
}

/// The account service's relation routes over an empty store, `administrators` (each `user:<id>`) holding `admin`
/// on the platform; its address and what it holds.
pub(crate) async fn stand_relations(administrators: &[&str]) -> (String, Held) {
  let held: Held = Arc::default();
  let administrators: Arc<Vec<String>> =
    Arc::new(administrators.iter().map(|one| one.to_string()).collect());
  let refused = || (StatusCode::UNAUTHORIZED, Json(json!({ "code": "unauthorized", "error": "no token" })));

  let checks = {
    let (held, administrators) = (held.clone(), administrators.clone());

    move |headers: HeaderMap, Json(body): Json<Value>| {
      let (held, administrators) = (held.clone(), administrators.clone());

      async move {
        if bearer(&headers) != format!("Bearer {WEB_TOKEN}") {
          return refused();
        }

        let asked: Vec<Tuple> = serde_json::from_value(body["checks"].clone()).expect("checks read");
        let held = held.lock().expect("the relations are read");
        let allowed: Vec<bool> = asked.iter().map(|one| holds(&held, &administrators, one)).collect();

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

/// The settings lines naming the account service at `address`, its token written into `folder`.
pub(crate) fn accounts_settings(folder: &std::path::Path, address: &str) -> String {
  let token_file = folder.join("web.token");

  std::fs::write(&token_file, format!("{WEB_TOKEN}\n")).expect("the token file is written");

  format!("[accounts]\naddress = \"{address}\"\ntoken_file = \"{}\"\n", token_file.display())
}

/// The settings lines naming agency at `address`, its token written into `folder`.
pub(crate) fn agency_settings(folder: &std::path::Path, address: &str) -> String {
  let token_file = folder.join("agency.token");

  std::fs::write(&token_file, format!("{AGENCY_TOKEN}\n")).expect("the token file is written");

  format!("[agency]\naddress = \"{address}\"\ntoken_file = \"{}\"\n", token_file.display())
}
