//! Who reaches which machine (docs/api.md, 「Owners」, docs/files.md, 「Owners and the two branches」): the
//! nodes an owner holds `editor` on in the account service's relations are that owner's machines, this machine
//! stands among them by the entry the node list marks as itself, what the relations give any account is all it
//! reaches, and what cannot be read reaches nothing, whoever asks. The node service and the account service are
//! stood in on loopback ports.

use std::path::{Path, PathBuf};

use bmo_drive::client::{ClientFailure, DriveClient};
use bmo_drive::http::{Standing, router};
use bmo_drive::settings::Settings;
use bmo_drive::store::Store;
use bmo_drive::wire::{EntriesQuery, MachineQuery, NodesQuery, PlaceKind, PlacesQuery};

use crate::standins::{Tuple, accounts_settings, stand_nodes, stand_relations};

const TOKEN: &str = "drive-token";

/// A folder of its own for one test, on the disk the build stands on.
fn scratch(name: &str) -> PathBuf {
  let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("reach-{}-{name}", std::process::id()));
  let _ = std::fs::remove_dir_all(&folder);
  std::fs::create_dir_all(&folder).expect("the scratch folder is made");

  folder
}

/// The service, asked of the stand-ins `node` and `relations` name; `relations` empty names no account service.
async fn serve(folder: &Path, node: &str, relations: &str) -> String {
  let accounts = accounts_settings(folder, relations);
  let settings = format!(
    r#"
[server]
listen = "127.0.0.1:0"
token = "{TOKEN}"

[store]
path = "{store}"

[node]
address = "{node}"

{accounts}
[storage]
kind = "local"
root = "{root}"
backup = "A test's storage, kept nowhere."
"#,
    store = folder.join("drive.db").display(),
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

/// `account` in `relation` to the node `node`, as the account service holds it.
fn on_node(account: &str, relation: &str, node: &str) -> Tuple {
  Tuple::of(&format!("user:{account}"), relation, &format!("agency/node:{node}"))
}

/// One deployment: this machine, one person's PC and one shared card, the relations holding `written` alone.
async fn deployment(folder: &Path, written: &[Tuple]) -> String {
  let node = stand_nodes().await;
  let (relations, _) = stand_relations(written).await;

  serve(folder, &node, &relations).await
}

#[tokio::test]
async fn an_owner_walks_this_machine_whose_entry_the_list_marks_and_its_records_name() {
  let folder = scratch("here");
  let address = deployment(&folder, &[on_node("9", "editor", "here")]).await;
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
async fn an_owner_lists_and_asks_the_nodes_it_owns() {
  let folder = scratch("nodes");
  let address = deployment(&folder, &[on_node("7", "owner", "pc-7")]).await;
  let owner = client(&address, "7");

  let nodes = owner.nodes(&NodesQuery::default()).await.expect("the nodes are listed");

  assert_eq!(nodes.items.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["pc-7"]);

  // The node stands in the list yet answers no target here: the call passes its people's gate and fails
  // where the node is read, which is the relation letting it through.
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
  let address = deployment(&folder, &[on_node("7", "owner", "pc-7")]).await;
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
    refusal.who_may.is_some_and(|who| who.contains("editor on this machine's node")),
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
async fn an_account_reaches_what_its_relations_give_and_nothing_beside() {
  let folder = scratch("shared");
  let address = deployment(&folder, &[on_node("1", "editor", "cards")]).await;
  let reader = client(&address, "1");

  let nodes = reader.nodes(&NodesQuery::default()).await.expect("the nodes are listed");

  assert_eq!(nodes.items.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["cards"]);

  // No relation gives this machine: no standing of the key's own adds it.
  assert_eq!(status(reader.machine(&MachineQuery::default()).await.unwrap_err()).0, 403);
  let places = reader.places(&PlacesQuery::default()).await.expect("the places are listed");

  assert_eq!(places.items.len(), 1, "the listing answers the drive alone");
}

#[tokio::test]
async fn a_key_naming_no_account_reaches_nothing_of_its_own() {
  let folder = scratch("opaque");
  let address = deployment(&folder, &[on_node("9", "editor", "here")]).await;
  let owner = client(&address, "not-an-account");

  let places = owner.places(&PlacesQuery::default()).await.expect("the drive is listed");

  assert_eq!(places.items[0].kind, PlaceKind::Drive, "the space is its own whatever the key reads as");
  assert_eq!(status(owner.machine(&MachineQuery::default()).await.unwrap_err()).0, 403);
}

#[tokio::test]
async fn viewing_a_node_alone_reaches_none_of_its_places() {
  let folder = scratch("viewer");
  let address =
    deployment(&folder, &[on_node("9", "viewer", "here"), on_node("9", "viewer", "cards")]).await;
  let owner = client(&address, "9");

  let places = owner.places(&PlacesQuery::default()).await.expect("the drive is listed");

  assert_eq!(places.items.len(), 1, "walking a machine needs editor on its node");
  assert_eq!(status(owner.machine(&MachineQuery::default()).await.unwrap_err()).0, 403);
  assert!(owner.nodes(&NodesQuery::default()).await.expect("listed").items.is_empty());
}

#[tokio::test]
async fn relations_that_cannot_be_asked_list_the_drive_and_refuse_a_machine_asked() {
  let folder = scratch("unreadable");
  let node = stand_nodes().await;
  // An account service that is nowhere to be reached: the check fails at the port.
  let address = serve(&folder, &node, "http://[::1]:9").await;
  let owner = client(&address, "9");

  let places = owner.places(&PlacesQuery::default()).await.expect("the drive is listed");

  assert_eq!(places.items.len(), 1, "an unanswered check never guesses a machine in");

  let (asked, code) = status(owner.machine(&MachineQuery::default()).await.unwrap_err());

  assert_eq!(
    (asked, code.as_str()),
    (503, "access-unchecked"),
    "a machine asked says what could not be checked"
  );

  let asked = owner
    .places(&PlacesQuery {
      node_name: Some("cards".into()),
      ..Default::default()
    })
    .await;
  let (asked, code) = status(asked.unwrap_err());

  assert_eq!((asked, code.as_str()), (503, "access-unchecked"));
}

#[tokio::test]
async fn where_no_account_service_is_named_no_machine_is_reached() {
  let folder = scratch("plain");
  let node = stand_nodes().await;
  let address = serve(&folder, &node, "").await;

  for key in ["1", "9"] {
    let owner = client(&address, key);
    let places = owner.places(&PlacesQuery::default()).await.expect("the drive is listed");

    assert_eq!(places.items.len(), 1, "every key is left its drive alone");
    assert_eq!(status(owner.machine(&MachineQuery::default()).await.unwrap_err()).0, 503);
    assert_eq!(status(owner.nodes(&NodesQuery::default()).await.unwrap_err()).0, 503);
  }
}

#[tokio::test]
async fn where_the_node_list_cannot_be_read_no_machine_is_reached() {
  let folder = scratch("no-list");
  let (relations, _) = stand_relations(&[on_node("9", "editor", "here")]).await;
  let address = serve(&folder, "http://[::1]:9", &relations).await;
  let owner = client(&address, "9");

  let places = owner.places(&PlacesQuery::default()).await.expect("the drive is listed");

  assert_eq!(places.items.len(), 1, "an unread list never guesses a machine in");
  assert!(!owner.owner().await.expect("the owner is read").this_machine);
  assert_eq!(status(owner.machine(&MachineQuery::default()).await.unwrap_err()).0, 502);
}
