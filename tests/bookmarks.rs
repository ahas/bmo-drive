//! Bookmarks (docs/files.md, 「Bookmarks」): a file and a folder kept once each, listed the newest first for
//! their owner alone, listed and removed with no reading of the entry, and what cannot be bookmarked
//! refused. The service runs in this process on a loopback port.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use bmo_drive::client::{ClientFailure, DriveClient};
use bmo_drive::http::{Standing, router};
use bmo_drive::settings::Settings;
use bmo_drive::store::Store;
use bmo_drive::wire::{
  Bookmark, BookmarkRequest, BookmarksQuery, FolderRequest, MemberShareRequest, ShareKind, SharePermission,
  WriteQuery,
};
use reqwest::StatusCode;

use crate::standins::{accounts_settings, stand_nodes, stand_relations};

const TOKEN: &str = "drive-token";
const OWNER: &str = "4";
const OTHER: &str = "6";

/// A folder of its own for one test, on the disk the build stands on.
fn scratch(name: &str) -> PathBuf {
  let folder =
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("bookmarks-{}-{name}", std::process::id()));
  let _ = std::fs::remove_dir_all(&folder);
  std::fs::create_dir_all(&folder).expect("the scratch folder is made");

  folder
}

/// The service, its store and its spaces under `folder`, answering on a loopback port; its address.
async fn serve(folder: &Path) -> String {
  let (relations, _) = stand_relations(&[]).await;
  let accounts = accounts_settings(folder, &relations);
  let nodes = stand_nodes().await;
  let settings = format!(
    r#"
[server]
listen = "127.0.0.1:0"
token = "{TOKEN}"

[store]
path = "{store}"

[node]
address = "{nodes}"

{accounts}
[storage]
kind = "local"
root = "{root}"
"#,
    store = folder.join("drive.db").display(),
    root = folder.join("spaces").display(),
  );
  std::fs::write(folder.join("settings.local.toml"), settings).expect("the settings are written");

  let settings = Settings::read(folder, Some(Default::default())).expect("the settings are read");
  let store = Store::open(&settings.store.path).await.expect("the store opens");
  let router = router(Standing::new(settings, store)).expect("the routes stand");
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, router).await });

  address
}

fn client(address: &str, owner: &str) -> DriveClient {
  DriveClient::new(address, TOKEN).with_owner(owner)
}

/// The status and the code a refused call answered.
fn status(failure: ClientFailure) -> (u16, String) {
  let code = failure.code().unwrap_or_default().to_owned();

  match failure {
    ClientFailure::Answered { status, .. } => (status, code),
    other => panic!("the service did not answer: {other}"),
  }
}

fn asked(place_name: &str, path: &str) -> BookmarkRequest {
  BookmarkRequest {
    place_name: place_name.into(),
    path: path.into(),
  }
}

/// The status and the bookmark of one asking, which the client does not tell apart.
async fn bookmarked(address: &str, path: &str) -> (StatusCode, Bookmark) {
  let answered = reqwest::Client::new()
    .post(format!("{address}/bookmarks"))
    .bearer_auth(TOKEN)
    .header("Owner-Key", OWNER)
    .json(&asked("drive", path))
    .send()
    .await
    .expect("the service answers");

  (answered.status(), answered.json().await.expect("a bookmark is answered"))
}

/// The paths the owner's bookmarks name, in the order listed.
async fn listed(owner: &DriveClient) -> Vec<String> {
  let page = owner.bookmarks(&BookmarksQuery::default()).await.expect("the bookmarks are listed");

  page.items.into_iter().map(|bookmark| bookmark.path).collect()
}

/// The owner's drive holding the folder `team` and the file `team/plan.txt`.
async fn stocked(owner: &DriveClient) {
  let team = FolderRequest {
    path: "team".into(),
    conflict: None,
  };

  owner.create_folder("drive", &team).await.expect("the owner makes a folder");
  owner
    .write_content("drive", "team/plan.txt", &WriteQuery::default(), b"the plan".to_vec())
    .await
    .expect("the owner writes");
}

#[tokio::test]
async fn an_entry_is_bookmarked_once_and_listed_the_newest_first() {
  let folder = scratch("kept");
  let address = serve(&folder).await;
  let owner = client(&address, OWNER);
  stocked(&owner).await;

  let (made, kept_folder) = bookmarked(&address, "team").await;
  assert_eq!(
    (made, kept_folder.name.as_str(), kept_folder.kind),
    (StatusCode::CREATED, "team", ShareKind::Folder)
  );
  let (made, file) = bookmarked(&address, "team/plan.txt").await;
  assert_eq!(
    (made, file.name.as_str(), file.kind),
    (StatusCode::CREATED, "plan.txt", ShareKind::File)
  );
  assert_eq!(bookmarked(&address, "team").await, (StatusCode::OK, kept_folder.clone()));

  let top = owner.create_bookmark(&asked("drive", "")).await.expect("the place's top is bookmarked");
  assert_eq!((top.name.as_str(), top.kind), ("drive", ShareKind::Folder));

  assert_eq!(listed(&owner).await, ["", "team/plan.txt", "team"]);

  let first = owner
    .bookmarks(&BookmarksQuery {
      after: None,
      limit: Some(2),
    })
    .await
    .expect("a page is listed");
  assert_eq!((first.items.len(), first.more), (2, true));
  let rest = owner
    .bookmarks(&BookmarksQuery {
      after: Some(file.id),
      limit: Some(2),
    })
    .await
    .expect("the next page is listed");
  assert_eq!((rest.items, rest.more), (vec![kept_folder], false));
}

#[tokio::test]
async fn what_is_no_file_or_folder_of_the_owners_places_is_not_bookmarked() {
  let folder = scratch("refused");
  let address = serve(&folder).await;
  let (owner, other) = (client(&address, OWNER), client(&address, OTHER));
  stocked(&owner).await;
  symlink("nowhere", folder.join("spaces").join(OWNER).join("dangling"))
    .expect("a link to nothing is made");

  let refused = |path: &'static str| {
    let owner = &owner;

    async move { status(owner.create_bookmark(&asked("drive", path)).await.unwrap_err()) }
  };
  assert_eq!(refused("missing.txt").await, (404, "not-found".into()));
  assert_eq!(refused("dangling").await, (422, "not-bookmarkable".into()));
  assert_eq!(refused("../4").await, (422, "outside-place".into()));

  let shares = owner
    .create_member_shares(&MemberShareRequest {
      place_name: "drive".into(),
      path: "team".into(),
      users: vec![OTHER.into()],
      permission: SharePermission::Read,
    })
    .await
    .expect("the owner shares the folder");
  let shared = format!("shared:{}", shares.items[0].id);
  // A shared place is none of the member's own, so it is refused as a machine the member does not reach.
  let refused = other.create_bookmark(&asked(&shared, "plan.txt")).await.unwrap_err();
  assert_eq!(status(refused), (403, "forbidden".into()));

  assert!(listed(&owner).await.is_empty());
  assert!(listed(&other).await.is_empty());
}

#[tokio::test]
async fn a_bookmark_is_its_owners_alone_and_outlives_its_entry() {
  let folder = scratch("owned");
  let address = serve(&folder).await;
  let (owner, other) = (client(&address, OWNER), client(&address, OTHER));
  stocked(&owner).await;

  let bookmark = owner
    .create_bookmark(&asked("drive", "team/plan.txt"))
    .await
    .expect("the owner bookmarks the file");

  assert!(listed(&other).await.is_empty());
  assert_eq!(status(other.delete_bookmark(bookmark.id).await.unwrap_err()), (404, "not-found".into()));

  owner.delete_entry("drive", "team").await.expect("the owner deletes the folder");
  assert_eq!(listed(&owner).await, ["team/plan.txt"]);

  owner.delete_bookmark(bookmark.id).await.expect("the owner takes the bookmark away");
  assert!(listed(&owner).await.is_empty());
  assert_eq!(status(owner.delete_bookmark(bookmark.id).await.unwrap_err()), (404, "not-found".into()));
}
