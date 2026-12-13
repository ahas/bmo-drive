//! A call under a unit's own key (`docs/api.md`, 「Who calls」): the account service's word on the key, the person
//! it acts for and what the drive's own design (`relations.toml`) gives it, over a stand-in that answers
//! `POST /callers/check` from that design. The tokens are kept beside the keys, so the old way stands as it did.
//! A share link opens only by the relation written for it.

use std::path::{Path, PathBuf};

use bmo_drive::http::{Standing, router};
use bmo_drive::store::Store;
use reqwest::Method;
use serde_json::{Value, json};

use crate::standins::{Tuple, stand_nodes};
use crate::support::{
  CONSOLE_TOKEN, KEY_AGENCY, KEY_OTHER, KEY_PROJECT, KEY_TESTBED, KEY_UNKNOWN, KEY_WEB, Stood, TOKEN,
  scratch, settings, stand_accounts,
};

const OWNER: &str = "7";

struct Service {
  folder: PathBuf,
  address: String,
  accounts: Stood,
}

/// The service over an account service holding the drive's own declaration.
async fn served(name: &str) -> Service {
  let folder = scratch(name);
  let (accounts_address, accounts) = stand_accounts().await;
  let node = stand_nodes().await;

  crate::console::built(&folder);
  accounts.lock().unwrap().take_design();

  let settings = settings(&folder, &accounts_address, &node);
  let store = Store::open(&settings.store.path).await.expect("the store opens");
  let app = router(Standing::new(settings, store)).expect("the routes stand");
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, app).await });

  Service {
    folder,
    address,
    accounts,
  }
}

impl Service {
  /// A call with `bearer`, acting for `owner` where one is given: its status and its body.
  async fn ask(
    &self,
    method: Method,
    path: &str,
    bearer: &str,
    owner: Option<&str>,
    body: Option<Value>,
  ) -> (u16, Value) {
    let mut request = reqwest::Client::new()
      .request(method, format!("{}{path}", self.address))
      .bearer_auth(bearer);

    if let Some(owner) = owner {
      request = request.header("owner-key", owner);
    }
    if let Some(body) = body {
      request = request.json(&body);
    }

    let answer = request.send().await.expect("the service answers");
    let status = answer.status().as_u16();
    let bytes = answer.bytes().await.expect("the body reads");

    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
  }

  async fn status(&self, method: Method, path: &str, bearer: &str, owner: Option<&str>) -> u16 {
    self.ask(method, path, bearer, owner, None).await.0
  }

  /// Makes a folder of the owner's drive and a share link of it; the link's token.
  async fn shared(&self, expires_at: Option<i64>) -> String {
    let folder = json!({ "path": "shared" });
    let (status, made) = self
      .ask(Method::POST, "/places/drive/folders", KEY_WEB, Some(OWNER), Some(folder))
      .await;
    assert_eq!(status, 201, "{made}");

    let link = json!({ "placeName": "drive", "path": "shared", "expiresAt": expires_at });
    let (status, share) = self.ask(Method::POST, "/shares", KEY_WEB, Some(OWNER), Some(link)).await;
    assert_eq!(status, 201, "{share}");

    share["token"].as_str().expect("the link names its token").to_owned()
  }

  /// The relations the stand-in holds on links.
  fn link_relations(&self) -> Vec<Tuple> {
    let accounts = self.accounts.lock().unwrap();

    accounts
      .written
      .iter()
      .filter(|one| one.subject.starts_with("link:"))
      .cloned()
      .collect()
  }
}

#[tokio::test]
async fn the_console_and_the_tool_hosts_keys_act_for_the_person_they_name() {
  let service = served("acting").await;

  for key in [KEY_WEB, KEY_AGENCY] {
    let (status, owner) = service.ask(Method::GET, "/owner", key, Some(OWNER), None).await;
    assert_eq!(status, 200, "{key}: {owner}");
    assert_eq!(
      service.status(Method::GET, "/places/drive/entries", key, Some(OWNER)).await,
      200,
      "{key}"
    );
    let (status, made) = service
      .ask(Method::POST, "/places/drive/folders", key, Some(OWNER), Some(json!({ "path": key })))
      .await;
    assert_eq!(status, 201, "{key}: {made}");
  }

  // The token still opens the same road, naming the owner it likes.
  assert_eq!(service.status(Method::GET, "/owner", TOKEN, Some(OWNER)).await, 200);
  assert_eq!(service.status(Method::GET, "/owner", CONSOLE_TOKEN, Some(OWNER)).await, 200);
}

#[tokio::test]
async fn a_key_the_design_gives_nothing_reaches_no_route() {
  let service = served("nothing").await;

  for key in [KEY_OTHER, KEY_UNKNOWN] {
    for (path, owner) in [
      ("/owner", Some(OWNER)),
      ("/owner", None),
      ("/project-source/find", Some(OWNER)),
      ("/shares/some-token", None),
      ("/health", None),
    ] {
      assert_eq!(service.status(Method::GET, path, key, owner).await, 403, "{key} {path}");
    }
    assert_eq!(service.status(Method::GET, "/no-such-route", key, None).await, 401);
  }
}

#[tokio::test]
async fn each_unit_reaches_its_own_class_of_routes_alone() {
  let service = served("classes").await;
  let find = "/project-source/find";

  assert_eq!(service.status(Method::GET, find, KEY_PROJECT, Some(OWNER)).await, 200);
  assert_eq!(service.status(Method::GET, find, KEY_WEB, Some(OWNER)).await, 403);
  // It acts for the person, who holds the screens, and holds no line on them of its own.
  assert_eq!(service.status(Method::GET, "/owner", KEY_PROJECT, Some(OWNER)).await, 403);

  assert_eq!(service.status(Method::GET, "/health", KEY_TESTBED, None).await, 200);
  assert_eq!(service.status(Method::GET, "/health", KEY_WEB, None).await, 403);
  assert_eq!(service.status(Method::GET, "/health", TOKEN, None).await, 200);
}

#[tokio::test]
async fn a_key_naming_no_person_is_never_the_platform() {
  let service = served("nobody").await;

  // The console's key holds the screens, and still needs the person the route is for.
  let (status, refused) = service.ask(Method::GET, "/owner", KEY_WEB, None, None).await;
  assert_eq!((status, refused["code"].as_str()), (403, Some("forbidden")), "{refused}");
  assert_eq!(service.status(Method::GET, "/owner", KEY_PROJECT, None).await, 403);
  // A key acts for an account alone.
  assert_eq!(service.status(Method::GET, "/owner", KEY_WEB, Some("someone")).await, 403);
}

#[tokio::test]
async fn a_key_is_refused_where_the_account_service_answers_no_check() {
  let service = served("unanswered").await;

  service.accounts.lock().unwrap().callers_fail = true;

  let (status, refused) = service.ask(Method::GET, "/owner", KEY_WEB, Some(OWNER), None).await;
  assert_eq!((status, refused["code"].as_str()), (503, Some("access-unchecked")), "{refused}");
  assert_eq!(service.status(Method::GET, "/owner", TOKEN, Some(OWNER)).await, 200);
}

#[tokio::test]
async fn the_consoles_key_reaches_the_face_and_no_other_units_does() {
  let service = served("face").await;

  assert_eq!(service.status(Method::GET, "/console-manifest", KEY_WEB, None).await, 200);
  assert_eq!(service.status(Method::GET, "/console-manifest", KEY_AGENCY, None).await, 401);
  assert_eq!(service.status(Method::GET, "/console-manifest", CONSOLE_TOKEN, None).await, 200);
  // The service's own token is refused without being asked about.
  service.accounts.lock().unwrap().seen.clear();
  assert_eq!(service.status(Method::GET, "/console-manifest", TOKEN, None).await, 401);
  assert!(service.accounts.lock().unwrap().seen.is_empty());
}

#[tokio::test]
async fn a_share_link_opens_by_the_relation_written_for_it() {
  let service = served("links").await;
  let end = 4_000_000_000_000;
  let token = service.shared(Some(end)).await;
  let read = format!("/shares/{token}");

  let written = service.link_relations();
  assert_eq!(written.len(), 1, "{written:?}");
  assert_eq!(written[0].relation, "viewer");
  assert_eq!(written[0].object, written[0].subject.replace("link:", "drive/link:"));
  assert_eq!(written[0].subject.len(), "link:".len() + 64);
  assert_eq!(service.accounts.lock().unwrap().ends.get(&written[0]), Some(&end));

  // The console's key reads it naming no person; the tool host's may not.
  assert_eq!(service.status(Method::GET, &read, KEY_WEB, None).await, 200);
  assert_eq!(service.status(Method::GET, &read, KEY_AGENCY, None).await, 403);

  // A relation taken away in the account service stays away.
  service.accounts.lock().unwrap().written.remove(&written[0]);
  assert_eq!(service.status(Method::GET, &read, TOKEN, None).await, 404);
  assert!(service.link_relations().is_empty());
}

#[tokio::test]
async fn a_link_made_before_relations_is_written_at_its_first_opening_and_taken_off_with_it() {
  let service = served("old-links").await;
  let token = service.shared(None).await;
  let read = format!("/shares/{token}");

  service.accounts.lock().unwrap().written.clear();
  unrelated(&service.folder).await;

  assert_eq!(service.status(Method::GET, &read, TOKEN, None).await, 200);
  assert_eq!(service.link_relations().len(), 1);

  assert_eq!(service.status(Method::DELETE, &read, KEY_WEB, Some(OWNER)).await, 204);
  assert!(service.link_relations().is_empty());
}

/// Every link of the store marked as one whose relation was never written.
async fn unrelated(folder: &Path) {
  let store = Store::open(&folder.join("drive.db")).await.expect("the store opens");

  sqlx::query("UPDATE file_shares SET related = 0")
    .execute(store.pool())
    .await
    .expect("the links are reset");
}
