//! Office files (docs/files.md, 「Office files」): a session on a file, the office engine's WOPI calls for it under
//! the session's token with no bearer, a save over the file as it was read, and each way a token opens nothing. The
//! service runs in this process on a loopback port.

use std::path::{Path, PathBuf};

use bmo_drive::client::{ClientFailure, DriveClient};
use bmo_drive::http::{Standing, router};
use bmo_drive::settings::Settings;
use bmo_drive::store::Store;
use bmo_drive::wire::{
  ContentQuery, FolderRequest, MemberShareRequest, OfficeOpening, OfficeSession, SharePermission,
  SharedOfficeOpening, WriteQuery,
};
use serde_json::Value;

use crate::standins::{accounts_settings, stand_relations};

const TOKEN: &str = "drive-token";
const OWNER: &str = "4";
const MEMBER: &str = "6";

/// A folder of its own for one test, on the disk the build stands on.
fn scratch(name: &str) -> PathBuf {
  let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("office-{}-{name}", std::process::id()));
  let _ = std::fs::remove_dir_all(&folder);
  std::fs::create_dir_all(&folder).expect("the scratch folder is made");

  folder
}

/// The service under `folder` answering on a loopback port its settings name as the engine's road; its address.
async fn serve(folder: &Path) -> String {
  let (relations, _) = stand_relations(&[]).await;
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));
  let accounts = accounts_settings(folder, &relations);
  let settings = format!(
    r#"
[server]
listen = "127.0.0.1:0"
token = "{TOKEN}"

[store]
path = "{store}"

[node]
address = "http://[::1]:9"

{accounts}
[share]
address = "https://console.invalid/files/share"

[office]
callback = "{address}"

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

  tokio::spawn(async move { axum::serve(listener, router).await });

  address
}

fn client(address: &str, owner: &str) -> DriveClient {
  DriveClient::new(address, TOKEN).with_owner(owner)
}

async fn written(owner: &DriveClient, path: &str, bytes: &[u8]) {
  owner
    .write_content("drive", path, &WriteQuery::default(), bytes.to_vec())
    .await
    .expect("the owner writes");
}

async fn kept(owner: &DriveClient, path: &str) -> Vec<u8> {
  let content = owner.content("drive", path, &ContentQuery::default(), None).await.expect("read");

  content.bytes().await.expect("the bytes arrive").to_vec()
}

/// A WOPI call as the engine makes it, no bearer and no owner: its status and its body.
async fn wopi(request: reqwest::RequestBuilder) -> (u16, Vec<u8>) {
  let answer = request.send().await.expect("the service answers");
  let status = answer.status().as_u16();

  (status, answer.bytes().await.expect("the body reads").to_vec())
}

fn facts_of(session: &OfficeSession) -> reqwest::RequestBuilder {
  reqwest::Client::new()
    .get(&session.source)
    .query(&[("access_token", &session.access_token)])
}

fn bytes_of(session: &OfficeSession) -> reqwest::RequestBuilder {
  reqwest::Client::new()
    .get(format!("{}/contents", session.source))
    .query(&[("access_token", &session.access_token)])
}

async fn facts(session: &OfficeSession) -> Value {
  let (status, body) = wopi(facts_of(session)).await;

  assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));

  serde_json::from_slice(&body).expect("the facts read")
}

async fn save(session: &OfficeSession, read_at: Option<&str>, bytes: &[u8]) -> (u16, Value) {
  let mut request = reqwest::Client::new()
    .post(format!("{}/contents", session.source))
    .query(&[("access_token", &session.access_token)])
    .body(bytes.to_vec());

  if let Some(read_at) = read_at {
    request = request.header("X-COOL-WOPI-Timestamp", read_at);
  }

  let (status, body) = wopi(request).await;

  (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn the_engine_reads_and_saves_a_file_under_its_sessions_token_alone() {
  let folder = scratch("save");
  let address = serve(&folder).await;
  let owner = client(&address, OWNER);

  written(&owner, "plan.docx", b"the plan").await;
  written(&owner, "other.docx", b"another").await;

  let opening = OfficeOpening {
    name: Some("tester".into()),
  };
  let session = owner.open_office("drive", "plan.docx", &opening).await.expect("a session opens");
  let other = owner
    .open_office("drive", "other.docx", &OfficeOpening::default())
    .await
    .expect("a session opens");

  assert!(session.editable);
  assert!(session.source.starts_with(&format!("{address}/wopi/files/")), "{}", session.source);

  let told = facts(&session).await;
  let read_at = told["LastModifiedTime"].as_str().expect("the moment is told").to_owned();

  assert_eq!(told["BaseFileName"], "plan.docx");
  assert_eq!(told["Size"], 8);
  assert_eq!((&told["OwnerId"], &told["UserId"]), (&Value::from(OWNER), &Value::from(OWNER)));
  assert_eq!(told["UserFriendlyName"], "tester");
  assert_eq!(told["UserCanWrite"], true);
  assert_eq!(told["UserCanNotWriteRelative"], true);
  assert_eq!(told["PostMessageOrigin"], "https://console.invalid");
  assert_eq!(wopi(bytes_of(&session)).await, (200, b"the plan".to_vec()));

  // Another file's token, a wrong one and none open nothing.
  for token in [other.access_token.as_str(), "wrong", ""] {
    let foreign = OfficeSession {
      access_token: token.to_owned(),
      ..session.clone()
    };

    assert_eq!(wopi(facts_of(&foreign)).await.0, 401, "{token}");
    assert_eq!(wopi(bytes_of(&foreign)).await.0, 401, "{token}");
    assert_eq!(save(&foreign, Some(&read_at), b"taken").await.0, 401, "{token}");
  }

  // A save with no moment changes nothing.
  assert_eq!(
    save(&session, None, b"blind").await,
    (409, serde_json::json!({ "COOLStatusCode": 1010 }))
  );

  let (status, saved) = save(&session, Some(&read_at), b"the new plan").await;

  assert_eq!(status, 200, "{saved}");
  assert_eq!(kept(&owner, "plan.docx").await, b"the new plan");
  assert_eq!(facts(&session).await["LastModifiedTime"], saved["LastModifiedTime"]);

  // The moment before that save is the file's no longer.
  assert_eq!(
    save(&session, Some(&read_at), b"late").await,
    (409, serde_json::json!({ "COOLStatusCode": 1010 }))
  );
  assert_eq!(kept(&owner, "plan.docx").await, b"the new plan");

  // A file gone from its path is not made again.
  owner.delete_entry("drive", "plan.docx").await.expect("deleted");

  let moment = saved["LastModifiedTime"].as_str();

  assert_eq!(wopi(facts_of(&session)).await.0, 404);
  assert_eq!(save(&session, moment, b"back").await.0, 404);
  assert!(owner.entry("drive", "plan.docx").await.is_err());
}

#[tokio::test]
async fn a_members_session_shows_the_shared_file_alone_until_the_share_ends() {
  let folder = scratch("shared");
  let address = serve(&folder).await;
  let (owner, member) = (client(&address, OWNER), client(&address, MEMBER));

  written(&owner, "plan.docx", b"the plan").await;

  let shares = owner
    .create_member_shares(&MemberShareRequest {
      place_name: "drive".into(),
      path: "plan.docx".into(),
      users: vec![MEMBER.into()],
      permission: SharePermission::Read,
    })
    .await
    .expect("the owner shares the file");
  let share = shares.items.first().expect("one share is made").id;
  let session = member
    .open_shared_office(share, &SharedOfficeOpening::default())
    .await
    .expect("the member opens the file");
  let own = owner
    .open_office("drive", "plan.docx", &OfficeOpening::default())
    .await
    .expect("a session opens");

  assert!(!session.editable);
  // The owner and the member open one document in the engine.
  assert_eq!(session.source, own.source);

  let told = facts(&session).await;

  assert_eq!((&told["OwnerId"], &told["UserId"]), (&Value::from(OWNER), &Value::from(MEMBER)));
  assert_eq!(told["UserCanWrite"], false);
  assert_eq!(wopi(bytes_of(&session)).await, (200, b"the plan".to_vec()));
  assert_eq!(save(&session, told["LastModifiedTime"].as_str(), b"theirs").await.0, 403);
  assert_eq!(kept(&owner, "plan.docx").await, b"the plan");

  let refused = member.open_office("drive", "plan.docx", &OfficeOpening::default()).await;

  assert!(matches!(refused, Err(ClientFailure::Answered { status: 404, .. })), "{refused:?}");

  owner.delete_member_share(share).await.expect("the owner takes the member off");

  assert_eq!(wopi(facts_of(&session)).await.0, 404);
  assert_eq!(wopi(bytes_of(&session)).await.0, 404);
  assert_eq!(wopi(facts_of(&own)).await.0, 200);
}

#[tokio::test]
async fn a_file_under_a_shared_folder_opens_from_the_folder() {
  let folder = scratch("folder");
  let address = serve(&folder).await;
  let (owner, member) = (client(&address, OWNER), client(&address, MEMBER));
  let team = FolderRequest {
    path: "team".into(),
    conflict: None,
  };

  owner.create_folder("drive", &team).await.expect("the folder is made");
  written(&owner, "team/sheet.xlsx", b"the sheet").await;

  let shares = owner
    .create_member_shares(&MemberShareRequest {
      place_name: "drive".into(),
      path: "team".into(),
      users: vec![MEMBER.into()],
      permission: SharePermission::Read,
    })
    .await
    .expect("the owner shares the folder");
  let share = shares.items.first().expect("one share is made").id;
  let opening = |path: &str| SharedOfficeOpening {
    path: path.into(),
    name: None,
  };
  let session = member
    .open_shared_office(share, &opening("sheet.xlsx"))
    .await
    .expect("the member opens the file");
  let own = owner
    .open_office("drive", "team/sheet.xlsx", &OfficeOpening::default())
    .await
    .expect("a session opens");

  assert_eq!(session.source, own.source);
  assert_eq!(facts(&session).await["BaseFileName"], "sheet.xlsx");
  assert_eq!(wopi(bytes_of(&session)).await, (200, b"the sheet".to_vec()));

  // Neither the folder itself nor a path out of it is a file to open.
  for path in ["", "../team/sheet.xlsx"] {
    let refused = member.open_shared_office(share, &opening(path)).await;

    assert!(
      matches!(refused, Err(ClientFailure::Answered { status: 422, .. })),
      "{path}: {refused:?}"
    );
  }
}
