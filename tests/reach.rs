//! Who reaches which machine (docs/api.md, 「Owners」, docs/files.md, 「Owners and the two branches」): the
//! nodes agency's reach read names an owner are that owner's machines, this machine stands among them by the
//! entry the node list marks as itself, the administrator reaches the shared nodes besides its own, and what
//! cannot be read reaches nothing. Node and agency are stood in on loopback ports.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::{Path as PathParts, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;

use bmo_drive::client::{ClientFailure, DriveClient};
use bmo_drive::http::{Standing, router};
use bmo_drive::settings::Settings;
use bmo_drive::store::Store;
use bmo_drive::wire::{EntriesQuery, MachineQuery, NodesQuery, PlaceKind, PlacesQuery};

const TOKEN: &str = "drive-token";
const AGENCY_TOKEN: &str = "agency-token";
const ADMINISTRATOR: &str = "1";

/// A folder of its own for one test, on the disk the build stands on.
fn scratch(name: &str) -> PathBuf {
  let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("reach-{}-{name}", std::process::id()));
  let _ = std::fs::remove_dir_all(&folder);
  std::fs::create_dir_all(&folder).expect("the scratch folder is made");

  folder
}

/// The node list as the node service answers it: this machine's entry, one person's PC and one shared card.
async fn stand_nodes() -> String {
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
async fn stand_agency(reach: HashMap<String, Vec<String>>) -> String {
  let reach = Arc::new(reach);
  let asked = |headers: &HeaderMap| {
    headers
      .get(axum::http::header::AUTHORIZATION)
      .and_then(|one| one.to_str().ok())
      .unwrap_or_default()
      .to_owned()
  };
  let app = Router::new().route(
    "/nodes/reach",
    get(move |headers: HeaderMap, Query(asked_query): Query<HashMap<String, String>>| {
      let reach = reach.clone();
      let token = asked(&headers);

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

async fn serve_standin(app: Router) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, app).await });

  address
}

/// The service, asked of the stands-in `node` and `agency` name; `agency` empty leaves the read unconfigured.
async fn serve(folder: &Path, node: &str, agency: &str) -> String {
  std::fs::write(folder.join("agency.token"), format!("{AGENCY_TOKEN}\n"))
    .expect("the token file is written");
  let settings = format!(
    r#"
[server]
listen = "127.0.0.1:0"
token = "{TOKEN}"

[store]
path = "{store}"

[node]
address = "{node}"

[agency]
address = "{agency}"
token_file = "{token_file}"

[owners]
administrator = "{ADMINISTRATOR}"

[storage]
kind = "local"
root = "{root}"
backup = "A test's storage, kept nowhere."
"#,
    store = folder.join("drive.db").display(),
    token_file = folder.join("agency.token").display(),
    root = folder.join("spaces").display(),
  );
  std::fs::write(folder.join("settings.local.toml"), settings).expect("the settings are written");

  let settings = Settings::read(folder, Some(Default::default())).expect("the settings are read");
  let store = Store::open(&settings.store.path).await.expect("the store opens");
  let routes = router(Standing::new(settings, store)).expect("the routes stand");
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, routes).await });

  address
}

fn client(address: &str, owner: &str) -> DriveClient {
  DriveClient::new(address, TOKEN).with_owner(owner)
}

fn status(failure: ClientFailure) -> (u16, String) {
  let code = failure.code().unwrap_or_default().to_owned();

  match failure {
    ClientFailure::Answered { status, .. } => (status, code),
    other => panic!("the service did not answer: {other}"),
  }
}

fn reach(rows: &[(&str, &[&str])]) -> HashMap<String, Vec<String>> {
  rows
    .iter()
    .map(|(account, nodes)| (account.to_string(), nodes.iter().map(|one| one.to_string()).collect()))
    .collect()
}

/// One deployment: this machine, one person's PC and one shared card, reached as the table names.
async fn deployment(folder: &Path, rows: &[(&str, &[&str])]) -> String {
  let node = stand_nodes().await;
  let agency = stand_agency(reach(rows)).await;

  serve(folder, &node, &agency).await
}

#[tokio::test]
async fn an_owner_walks_this_machine_whose_entry_the_list_marks_and_its_records_name() {
  let folder = scratch("here");
  let address = deployment(&folder, &[("9", &["here"])]).await;
  let owner = client(&address, "9");

  let places = owner.places(&PlacesQuery::default()).await.expect("the places are listed");
  assert_eq!(places.items[0].kind, PlaceKind::Drive);
  let volume = places
    .items
    .iter()
    .find(|place| place.kind == PlaceKind::Volume)
    .map(|place| place.name.clone())
    .expect("this machine stands among the places");

  owner.machine(&MachineQuery::default()).await.expect("the machine is read");
  owner.entries(&volume, &EntriesQuery::default()).await.expect("the volume is walked");

  // The entry stands for this machine, so it is never listed a second time as a node.
  let nodes = owner.nodes(&NodesQuery::default()).await.expect("the nodes are listed");

  assert_eq!(nodes.items, vec![], "this machine stands for its own entry");
}

#[tokio::test]
async fn an_owner_lists_and_asks_the_nodes_its_records_name() {
  let folder = scratch("nodes");
  let address = deployment(&folder, &[("7", &["pc-7"])]).await;
  let owner = client(&address, "7");

  let nodes = owner.nodes(&NodesQuery::default()).await.expect("the nodes are listed");

  assert_eq!(nodes.items.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["pc-7"]);

  // The node stands in the list yet answers no target here: the call passes its people's gate and fails
  // where the node is read, which is the reach read letting it through.
  let asked = owner
    .places(&PlacesQuery {
      node_name: Some("pc-7".into()),
      ..Default::default()
    })
    .await;
  let (passed, code) = status(asked.unwrap_err());

  assert_eq!(
    (passed, code.as_str()),
    (502, "upstream-failed"),
    "the node's places are not refused to its owner"
  );
}

#[tokio::test]
async fn an_owner_reaches_no_other_machine() {
  let folder = scratch("stranger");
  let address = deployment(&folder, &[("7", &["pc-7"])]).await;
  let owner = client(&address, "3");

  let places = owner.places(&PlacesQuery::default()).await.expect("the drive is listed");

  assert_eq!(places.items.len(), 1, "only the owner's drive stands in the places");

  let ClientFailure::Answered {
    status: 403,
    answer: Some(refusal),
    ..
  } = owner.machine(&MachineQuery::default()).await.unwrap_err()
  else {
    panic!("a machine the owner holds no record on is refused 403");
  };
  assert_eq!(refusal.code, "forbidden");
  assert!(
    refusal
      .who_may
      .is_some_and(|who| who.contains("node record") && who.contains("administrator")),
    "the refusal names whose a machine is"
  );
  let asked = owner
    .places(&PlacesQuery {
      node_name: Some("cards".into()),
      ..Default::default()
    })
    .await;
  let (refused, code) = status(asked.unwrap_err());

  assert_eq!(
    (refused, code.as_str()),
    (403, "forbidden"),
    "another's node is refused, not unreadable"
  );

  let nodes = owner.nodes(&NodesQuery::default()).await.expect("the nodes are listed");

  assert_eq!(nodes.items, vec![], "the listing answers what the owner reaches");
}

#[tokio::test]
async fn the_administrator_reaches_the_shared_nodes_and_its_own_alone() {
  let folder = scratch("shared");
  let address = deployment(&folder, &[("1", &["cards"])]).await;
  let administrator = client(&address, ADMINISTRATOR);

  let nodes = administrator.nodes(&NodesQuery::default()).await.expect("the nodes are listed");

  assert_eq!(nodes.items.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["cards"]);

  // This machine belongs to someone else: the grant reaches the platform's shared nodes, not another's own.
  assert_eq!(status(administrator.machine(&MachineQuery::default()).await.unwrap_err()).0, 403);
  let places = administrator.places(&PlacesQuery::default()).await.expect("the places are listed");

  assert_eq!(places.items.len(), 1, "the listing answers the drive alone");
}

#[tokio::test]
async fn a_key_agency_will_not_read_reaches_nothing_of_its_own() {
  let folder = scratch("opaque");
  let address = deployment(&folder, &[("9", &["here"])]).await;
  let owner = client(&address, "not-an-account");

  let places = owner.places(&PlacesQuery::default()).await.expect("the drive is listed");

  assert_eq!(places.items[0].kind, PlaceKind::Drive, "the space is its own whatever the key reads as");
  assert_eq!(status(owner.machine(&MachineQuery::default()).await.unwrap_err()).0, 403);
}

#[tokio::test]
async fn a_reach_that_cannot_be_read_lists_the_drive_and_refuses_a_machine_asked() {
  let folder = scratch("unreadable");
  let node = stand_nodes().await;
  // An agency that is nowhere to be reached: the read fails at the port.
  let address = serve(&folder, &node, "http://[::1]:9").await;
  let owner = client(&address, "9");

  let places = owner.places(&PlacesQuery::default()).await.expect("the drive is listed");

  assert_eq!(places.items.len(), 1, "an unreadable reach never guesses a machine in");

  let (asked, code) = status(owner.machine(&MachineQuery::default()).await.unwrap_err());

  assert_eq!(
    (asked, code.as_str()),
    (502, "upstream-failed"),
    "a machine asked says what could not be read"
  );

  let asked = owner
    .places(&PlacesQuery {
      node_name: Some("cards".into()),
      ..Default::default()
    })
    .await;
  let (asked, code) = status(asked.unwrap_err());

  assert_eq!((asked, code.as_str()), (502, "upstream-failed"));
}

#[tokio::test]
async fn where_agency_answers_no_reach_read_machines_stand_as_the_administrators() {
  let folder = scratch("no-route");
  // The node stand-in holds no reach read: agency pointed at it answers 404, as one before the route lands.
  let node = stand_nodes().await;
  let address = serve(&folder, &node, &node).await;
  let (administrator, owner) = (client(&address, ADMINISTRATOR), client(&address, "9"));

  let places = administrator.places(&PlacesQuery::default()).await.expect("the places are listed");

  assert!(
    places.items.iter().any(|place| place.kind == PlaceKind::Volume),
    "an agency that answers no reach read leaves the machines where they were, with the administrator"
  );
  administrator
    .machine(&MachineQuery::default())
    .await
    .expect("the administrator reads the machine");
  assert_eq!(status(owner.machine(&MachineQuery::default()).await.unwrap_err()).0, 403);

  let places = owner.places(&PlacesQuery::default()).await.expect("the drive is listed");

  assert_eq!(places.items.len(), 1, "the member is left their drive");
}

#[tokio::test]
async fn where_no_agency_is_named_machines_stand_as_the_administrators() {
  let folder = scratch("plain");
  let node = stand_nodes().await;
  let address = serve(&folder, &node, "").await;
  let (administrator, owner) = (client(&address, ADMINISTRATOR), client(&address, "9"));

  let places = administrator.places(&PlacesQuery::default()).await.expect("the places are listed");

  assert!(
    places.items.iter().any(|place| place.kind == PlaceKind::Volume),
    "a deployment with no records to read keeps its machines with its administrator"
  );
  administrator.machine(&MachineQuery::default()).await.expect("the machine is read");
  assert_eq!(status(owner.machine(&MachineQuery::default()).await.unwrap_err()).0, 403);

  let listed =
    |page: bmo_drive::wire::NodePage| page.items.into_iter().map(|one| one.name).collect::<Vec<_>>();

  assert_eq!(
    listed(administrator.nodes(&NodesQuery::default()).await.expect("the nodes are listed")),
    ["pc-7", "cards"],
    "every node of the list stands with the administrator, this machine's entry left to this machine"
  );
  assert!(
    listed(owner.nodes(&NodesQuery::default()).await.expect("the list is answered")).is_empty(),
    "another owner reaches no node"
  );
}
