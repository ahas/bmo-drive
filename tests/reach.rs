//! Who reaches which machine (docs/api.md, 「Owners」, docs/files.md, 「Owners and the two branches」): the
//! nodes an owner holds `editor` on in the account service's relations are that owner's machines, this machine
//! stands among them by the entry the node list marks as itself, what the relations give any account is all it
//! reaches, and what cannot be read reaches nothing, whoever asks. The machines service and the account service are
//! stood in on loopback ports.

use std::path::Path;

use bmo_drive::client::ClientFailure;
use bmo_drive::wire::{EntriesQuery, MachineQuery, NodesQuery, PlaceKind, PlacesQuery, WriteQuery};

use crate::standins::{Tuple, stand_nodes, stand_relations};
use crate::support::{self, KEY_OWN, Stand, client, keep_key, scratch, settings, status};

/// The service, asked of the stand-ins `node` and `relations` name; `relations` empty names no account service.
async fn serve(folder: &Path, node: &str, relations: &str) -> String {
  let stand = Stand {
    node,
    accounts: relations,
    ..Default::default()
  };

  support::serve(settings(folder, stand)).await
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
  let folder = scratch("reach-here");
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
  let folder = scratch("reach-nodes");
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
  let folder = scratch("reach-stranger");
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

  {
    let folder = scratch("reach-shared");
    let address = deployment(&folder, &[on_node("1", "editor", "cards")]).await;
    let reader = client(&address, "1");

    let nodes = reader.nodes(&NodesQuery::default()).await.expect("the nodes are listed");

    assert_eq!(nodes.items.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["cards"]);

    // No relation gives this machine: no standing of the key's own adds it.
    assert_eq!(status(reader.machine(&MachineQuery::default()).await.unwrap_err()).0, 403);
    let places = reader.places(&PlacesQuery::default()).await.expect("the places are listed");

    assert_eq!(places.items.len(), 1, "the listing answers the drive alone");
  }

  {
    let folder = scratch("reach-opaque");
    let address = deployment(&folder, &[on_node("9", "editor", "here")]).await;
    let owner = client(&address, "not-an-account");

    let places = owner.places(&PlacesQuery::default()).await.expect("the drive is listed");

    assert_eq!(places.items[0].kind, PlaceKind::Drive, "the space is its own whatever the key reads as");
    assert_eq!(status(owner.machine(&MachineQuery::default()).await.unwrap_err()).0, 403);
  }
}

#[tokio::test]
async fn viewing_a_node_alone_reaches_none_of_its_places() {
  let folder = scratch("reach-viewer");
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
  let folder = scratch("reach-unreadable");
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
  let folder = scratch("reach-plain");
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
  let folder = scratch("reach-no-list");
  let (relations, _) = stand_relations(&[on_node("9", "editor", "here")]).await;
  let address = serve(&folder, "http://127.0.0.1:9", &relations).await;
  let owner = client(&address, "9");

  let places = owner.places(&PlacesQuery::default()).await.expect("the drive is listed");

  assert_eq!(places.items.len(), 1, "an unread list never guesses a machine in");
  assert!(!owner.owner().await.expect("the owner is read").this_machine);
  assert_eq!(status(owner.machine(&MachineQuery::default()).await.unwrap_err()).0, 502);
}

#[tokio::test]
async fn with_no_machines_slot_filled_the_own_drive_works_and_this_machine_is_refused() {
  let folder = scratch("reach-no-machines");
  let (relations, _) = stand_relations(&[on_node("9", "editor", "here")]).await;
  keep_key(&folder, KEY_OWN);
  let address = serve(&folder, Stand::default().node, &relations).await;
  let owner = client(&address, "9");

  owner
    .write_content("drive", "note.md", &WriteQuery::default(), b"kept".to_vec())
    .await
    .expect("the own drive is written");
  owner.entries("drive", &EntriesQuery::default()).await.expect("the own drive is walked");

  let places = owner.places(&PlacesQuery::default()).await.expect("the places are listed");
  assert!(places.items.iter().all(|place| place.kind == PlaceKind::Drive), "{:?}", places.items);
  let refused = owner.machine(&MachineQuery::default()).await.expect_err("this machine is closed");
  assert_eq!(status(refused).0, 403);
}
