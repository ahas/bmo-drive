//! The drive as a project's source (docs/api.md, 「As a project's source」): the three reads answer the reader
//! `Owner-Key` names, over that reader's own space alone.

use crate::support::{Stand, TOKEN, scratch, serve, settings};
use bmo_drive::client::DriveClient;
use bmo_drive::wire::{FolderRequest, WriteQuery};
use serde_json::{Value, json};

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
  let folder = scratch("source-read");
  let address = serve(settings(&folder, Stand::default())).await;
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
