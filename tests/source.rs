//! The drive as a project's source (docs/api.md, 「As a project's source」): the three reads answer the reader
//! `Owner-Key` names, over that reader's own space alone.

use std::path::{Path, PathBuf};

use bmo_drive::client::DriveClient;
use bmo_drive::http::{Standing, router};
use bmo_drive::settings::Settings;
use bmo_drive::store::Store;
use bmo_drive::wire::{FolderRequest, WriteQuery};
use serde_json::{Value, json};

const TOKEN: &str = "drive-token";
const ADMINISTRATOR: &str = "qa-admin";

/// A folder of its own for one test, on the disk the build stands on.
fn scratch(name: &str) -> PathBuf {
  let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("source-{}-{name}", std::process::id()));
  let _ = std::fs::remove_dir_all(&folder);
  std::fs::create_dir_all(&folder).expect("the scratch folder is made");

  folder
}

/// The service, its store and its spaces under `folder`, answering on a loopback port; its address.
async fn serve(folder: &Path) -> String {
  let settings = format!(
    r#"
[server]
listen = "127.0.0.1:0"
token = "{TOKEN}"

[store]
path = "{store}"

[node]
address = "http://[::1]:9"

[owners]
administrator = "{ADMINISTRATOR}"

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
  let router = router(Standing::new(settings, store)).expect("the routes stand");
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, router).await });

  address
}

async fn asked(
  address: &str,
  method: reqwest::Method,
  path: &str,
  reader: &str,
  body: Option<Value>,
) -> (u16, Value) {
  let client = reqwest::Client::builder().no_proxy().build().expect("a client");
  let mut request = client
    .request(method, format!("{address}{path}"))
    .bearer_auth(TOKEN)
    .header("Owner-Key", reader);
  if let Some(body) = body {
    request = request.json(&body);
  }
  let response = request.send().await.expect("the service answers");
  let status = response.status().as_u16();
  (status, response.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn a_reader_finds_resolves_and_reads_files_of_their_own_space_alone() {
  let folder = scratch("source");
  let address = serve(&folder).await;
  let tester = DriveClient::new(&address, TOKEN).with_owner("tester");
  tester
    .create_folder(
      "drive",
      &FolderRequest {
        path: "plans".to_owned(),
        conflict: None,
      },
    )
    .await
    .expect("the folder is made");
  tester
    .write_content("drive", "plans/launch.md", &WriteQuery::default(), b"Ship it.".to_vec())
    .await
    .expect("the file is written");

  let (_, found) = asked(
    &address,
    reqwest::Method::GET,
    "/project-source/find?kind=file&q=plans/lau",
    "tester",
    None,
  )
  .await;
  let (_, resolved) = asked(
    &address,
    reqwest::Method::POST,
    "/project-source/resolve",
    "tester",
    Some(json!({ "refs": ["plans/launch.md", "plans/missing.md"] })),
  )
  .await;
  let (read, text) = asked(
    &address,
    reqwest::Method::GET,
    "/project-source/read?ref=plans/launch.md",
    "tester",
    None,
  )
  .await;
  let (_, others) = asked(
    &address,
    reqwest::Method::GET,
    "/project-source/find?kind=file&q=plans/",
    "someone",
    None,
  )
  .await;
  let (folder_read, refused) =
    asked(&address, reqwest::Method::GET, "/project-source/read?ref=plans", "tester", None).await;

  assert_eq!(found["items"][0]["ref"], "plans/launch.md");
  assert_eq!(resolved["items"][0]["state"], "ok");
  assert_eq!(resolved["items"][0]["title"], "launch.md");
  assert_eq!(resolved["items"][0]["path"], "/files?place=drive&path=plans");
  assert_eq!(resolved["items"][1]["state"], "gone");
  assert_eq!(read, 200);
  assert_eq!(text, json!({ "text": "Ship it.", "truncated": false }));
  assert!(others["items"].as_array().is_none_or(Vec::is_empty), "{others}");
  assert_eq!(folder_read, 422);
  assert_eq!(refused["code"], "no-text");
}
