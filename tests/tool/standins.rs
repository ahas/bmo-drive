//! What the tool's tests stand on: the receiver and the drive service stood in, a data root naming them, a call
//! as the tool host hands it, and two people over the service's own routes.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use bmo_drive::client::DriveClient;
use bmo_drive::tool::{answer, full_name};
use bmo_drive::wire::{MemberShareRequest, SharePermission};
use receiver_client::ActingAccount;
use serde_json::{Value, json};

use crate::owners::served;
use crate::standins::serve_standin;
use crate::support::{TOKEN, client, scratch_path};

pub(super) const RECEIVER_TOKEN: &str = "receiver-test-token";

/// The two people of these tests, by the account their supervisors act as. The first is the account the drive
/// service answers as reaching this machine's node, in the scratch service as in the stand-in.
pub(super) const FIRST: &str = "60";

pub(super) const SECOND: &str = "61";

/// The entries that change nothing, which the host reaches by `call`; every other entry changes something
/// and is reached by `act`.
pub(super) const READING: [&str; 3] = ["drive_places", "drive_entries", "drive_read"];

/// The two entries that end something, which the host marks `destructive`.
pub(super) const ENDING: [&str; 2] = ["drive_delete", "drive_share"];

/// Every entry of the tool: each is held to the person rule, whatever it reads or changes.
pub(super) const ALL: [&str; 9] = [
  "drive_places",
  "drive_entries",
  "drive_read",
  "drive_write",
  "drive_folder",
  "drive_move",
  "drive_copy",
  "drive_delete",
  "drive_share",
];

/// The most bytes a stand-in reads of one call, past the largest file a test writes.
pub(super) const BODY_MOST: usize = 8 * 1024 * 1024;

/// The largest file one call writes, as the entry states it.
pub(super) const WRITE_MOST: u64 = 64 * 1024 * 1024;

/// The bytes a stand-in sends before it breaks a reading off, past what a socket carries at once.
pub(super) const PART_BYTES: usize = 2 * 1024 * 1024;

/// What stands in each person's drive: a text, a longer text, a text whose last character the bound cuts, an
/// empty file and a file that is no text.
pub(super) const PLAN: &str = "the plan for the week";

pub(super) const OTHER_PLAN: &str = "another person's plan, not the first's";

pub(super) const BOUND: u64 = 32 * 1024;

/// The bytes of the file that is no text: a picture's header, no UTF-8.
pub(super) const NOT_TEXT: &[u8] = b"\x89PNG\xFF\xFE\x00\x01";

/// The words of a file standing in the second person's own ground.
pub(super) const OWN: &str = "the second person's own words";

/// The ground's one sentence for a path outside the acting account's own ground.
pub(super) const OUTSIDE: &str = "the path is not one of the caller's own";

/// Three ASCII bytes and one character written in two, so a bound of four bytes cuts the character in half.
pub(super) const CUT: &[u8] = b"aaa\xC3\xA9";

/// What a path of this machine is open to for the account a call acts for: the whole machine where the drive
/// service answers that account as reaching this machine's node, and otherwise the folders of its own ground the
/// receiver answers.
#[derive(Clone, Copy)]
pub(super) enum Paths {
  /// The account `FIRST` reaches this machine's node, so every path of this machine stands open to it; every
  /// other account is answered its own ground.
  Open,
  /// An ordinary person's account, working within a home of its own: its own ground alone.
  Closed,
  /// The receiver answers no folders at all, which stands for an ordinary account reaching nothing of the
  /// machine.
  Unstated,
}

/// What the receiver answers as `personalRound`, where it answers it at all.
#[derive(Clone, Copy)]
pub(super) enum Turn {
  /// Every word of the turn is the acting person's own.
  Own,
  /// The turn holds another's words beside them.
  Mixed,
  /// The receiver says nothing of the turn, which stands for no turn of one person's.
  Unasked,
}

/// One call the stand-in service saw.
#[derive(Debug, Clone)]
pub(super) struct Reached {
  /// Its method, path and query as one line.
  pub(super) line: String,
  /// The owner key it carried.
  pub(super) owner: String,
  /// The bytes it carried, empty where it carried none.
  pub(super) body: Vec<u8>,
}

/// What the stand-ins were asked, in the order they were asked.
#[derive(Debug, Default)]
pub(super) struct Asked {
  /// Each supervisor name the receiver was asked to act as, with the token it was asked with.
  pub(super) acting: Vec<(String, String)>,
  /// The room each of those calls named, none where it named none.
  pub(super) rooms: Vec<Option<String>>,
  /// Each call the stand-in service saw, but the reads of what an owner reaches.
  pub(super) service: Vec<Reached>,
  /// Each owner key whose reach the stand-in service was asked.
  pub(super) reach: Vec<String>,
}

pub(super) type Shared = Arc<Mutex<Asked>>;

pub(super) fn bearer(headers: &HeaderMap) -> String {
  headers
    .get("authorization")
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.strip_prefix("Bearer "))
    .unwrap_or_default()
    .to_owned()
}

pub(super) fn refused(status: StatusCode, body: Value) -> Response {
  (status, axum::Json(body)).into_response()
}

/// The refusal of what the caller may not do, in the shape the service answers it in: its sentence beside
/// `whoMay` and `next`.
pub(super) fn forbidden(what: &str) -> Response {
  refused(
    StatusCode::FORBIDDEN,
    json!({
      "code": "forbidden",
      "error": format!("{what} are reached only by the machine's own people"),
      "whoMay": "whoever holds editor on agency/node:pc in the account service's relations",
      "next": "Ask the node's owner to share what you need, or work in your own BMO drive, the place drive.",
    }),
  )
}

/// The receiver's acting-account route: the account each supervisor acts as, what it says of the turn that
/// supervisor is answering, and the folders of that account's own ground. The supervisors
/// standing for no account are refused as the receiver refuses them.
pub(super) async fn acting_account(
  State((asked, turn, paths, grounds)): State<(Shared, Turn, Paths, PathBuf)>,
  headers: HeaderMap,
  Query(query): Query<Vec<(String, String)>>,
) -> Response {
  if bearer(&headers) != RECEIVER_TOKEN {
    return refused(StatusCode::UNAUTHORIZED, json!({ "code": "unauthorized", "error": "no token" }));
  }
  let supervisor = query
    .iter()
    .find(|(name, _)| name == "supervisor")
    .map(|(_, value)| value.clone())
    .unwrap_or_default();

  let room = query.iter().find(|(name, _)| name == "room").map(|(_, value)| value.clone());

  {
    let mut held = asked.lock().expect("the record opens");

    held.acting.push((supervisor.clone(), bearer(&headers)));
    held.rooms.push(room);
  }

  let account: i64 = match supervisor.as_str() {
    "u60" | "u61" | "u62" => supervisor.trim_start_matches('u').parse().expect("a number"),
    // The platform's own BMO: registered, with no owner account of its own.
    "bmo" => {
      return refused(StatusCode::CONFLICT, json!({ "code": "no-owner-account", "error": "no owner" }));
    }
    // A supervisor agency files under an organisation unit instead of an account.
    "unit-12" => {
      return refused(StatusCode::CONFLICT, json!({ "code": "units-supervisor", "error": "a unit" }));
    }
    _ => {
      return refused(StatusCode::NOT_FOUND, json!({ "code": "unknown-supervisor", "error": "unknown" }));
    }
  };
  // Every account is answered the one folder of its own ground, as the receiver answers it.
  let answer = ActingAccount {
    supervisor: Some(supervisor.clone()),
    account,
    administrator: false,
    personal_round: match turn {
      Turn::Own => Some(true),
      Turn::Mixed => Some(false),
      Turn::Unasked => None,
    },
    folders: match paths {
      Paths::Unstated => None,
      _ => Some(vec![grounds.join(account.to_string()).to_string_lossy().into_owned()]),
    },
  };

  axum::Json(answer).into_response()
}

/// The drive service as the entries reach it: whose key a call carried, and what that owner holds. A refusal is
/// answered in the service's own shape, with `whoMay` and `next` beside a refusal of what the caller may not do.
pub(super) async fn places_and_files(
  State((asked, paths)): State<(Shared, Paths)>,
  request: Request,
) -> Response {
  let uri = request.uri().clone();
  let path = uri.path().to_owned();
  let method = request.method().to_string();
  let owner = header(&request, "owner-key");
  let query = uri.query().unwrap_or_default().to_owned();
  let line =
    format!("{method} {path}{}", if query.is_empty() { String::new() } else { format!("?{query}") });

  let sent = axum::body::to_bytes(request.into_body(), BODY_MOST)
    .await
    .map(|bytes| bytes.to_vec())
    .unwrap_or_default();

  // The first person alone reaches this machine's node where the machine is open, as the relations answer it.
  let here = owner == FIRST && matches!(paths, Paths::Open);

  if method == "GET" && path == "/owner" {
    asked.lock().expect("the record opens").reach.push(owner.clone());

    return axum::Json(json!({
      "ownerKey": owner,
      "thisMachine": here,
      "usedBytes": 0,
      "quotaBytes": 4_000_000,
    }))
    .into_response();
  }

  asked.lock().expect("the record opens").service.push(Reached {
    line,
    owner: owner.clone(),
    body: sent.clone(),
  });
  let asking = |name: &str| query.contains(&format!("{name}="));
  let named = format!("{path}?{query}");

  if named.contains("gone") {
    return refused(StatusCode::NOT_FOUND, json!({ "code": "not-found", "error": "nothing stands there" }));
  }
  if named.contains("clash") {
    return refused(
      StatusCode::CONFLICT,
      json!({ "code": "conflict", "error": "the name is taken", "names": ["a.txt", "b.txt"] }),
    );
  }
  if named.contains("folder") && path.ends_with("/content") {
    return refused(StatusCode::UNPROCESSABLE_ENTITY, json!({ "code": "is-folder", "error": "a folder" }));
  }
  if asking("nodeName") && !here {
    return forbidden("a node's places");
  }
  if path.starts_with("/places/volume") && !here {
    return forbidden("a machine place");
  }

  let body = if path.ends_with("/places") {
    let mut places = vec![place("drive", "drive", "drive", Some(4_000_000))];

    if here {
      places.push(place("volume:/data", "volume", "/data", Some(9_000_000)));
      places.push(closed_store());
    }

    let (places, more) = held_to(places, &query);

    json!({ "items": places, "more": more })
  } else if path.ends_with("/entries") {
    let (items, more) = held_to(
      vec![entry("notes", "folder", None), entry("notes/plan.md", "file", Some(PLAN.len() as u64))],
      &query,
    );

    json!({ "items": items, "more": more, "totalCount": 7 })
  } else if method == "GET" && path.ends_with("/content") {
    return content(&owner, &path, &query);
  } else if method == "PUT" && path.ends_with("/content") {
    // A written file answers the entry, its length the bytes the call carried.
    entry(&written(&path), "file", Some(sent.len() as u64))
  } else if method == "POST" && path.ends_with("/folders") {
    entry(&field(&sent, "path"), "folder", None)
  } else if method == "PATCH" {
    entry(&field(&sent, "path"), "file", Some(PLAN.len() as u64))
  } else if method == "POST" && path.ends_with("/copies") {
    json!({ "items": [entry("archive/plan.md", "file", Some(PLAN.len() as u64))], "more": false, "totalCount": 1 })
  } else if method == "POST" && path == "/shares" {
    link(&owner, &sent)
  } else if method == "DELETE" {
    return StatusCode::NO_CONTENT.into_response();
  } else {
    json!({ "items": [], "more": false, "totalCount": 0 })
  };

  axum::Json(body).into_response()
}

/// A file's bytes as the route answers them: the head asked for in `head` where it is asked, the whole file's
/// length under `x-file-size`, and the type the name gives it.
pub(super) fn content(owner: &str, path: &str, query: &str) -> Response {
  // The entry's path stands as the one percent-encoded segment the route names, before `/content`.
  let named = path.trim_end_matches("/content").rsplit('/').next().unwrap_or_default();

  if named.contains("broken.bin") {
    let mut headers = HeaderMap::new();

    headers.insert(header::CONTENT_TYPE, header_value("application/octet-stream"));
    headers.insert("x-file-size", header_value(&(PART_BYTES + 1024).to_string()));

    // The first part is past what any socket holds at once, so the answer is on its way when the reading
    // ends: what the caller laid down is only ever a part of the file.
    let chunks: Vec<Result<axum::body::Bytes, std::io::Error>> = vec![
      Ok(axum::body::Bytes::from(vec![b'x'; PART_BYTES])),
      Err(std::io::Error::other("the reading broke off")),
    ];

    return (
      StatusCode::OK,
      headers,
      axum::body::Body::from_stream(futures_util::stream::iter(chunks)),
    )
      .into_response();
  }

  let bytes: Vec<u8> = if named.contains("long.txt") {
    vec![b'a'; (BOUND as usize) + 8_000]
  } else if named.contains("cut.txt") {
    CUT.to_vec()
  } else if named.contains("photo.png") {
    NOT_TEXT.to_vec()
  } else if named.contains("empty.txt") {
    Vec::new()
  } else {
    (if owner == FIRST { PLAN } else { OTHER_PLAN }).as_bytes().to_vec()
  };
  let whole = bytes.len() as u64;
  let head = query
    .split('&')
    .find_map(|pair| pair.strip_prefix("head="))
    .and_then(|named| named.parse::<u64>().ok())
    .unwrap_or(whole);
  let held: Vec<u8> = bytes.into_iter().take(head.min(whole) as usize).collect();
  let mut headers = HeaderMap::new();

  headers.insert(header::CONTENT_TYPE, "text/plain; charset=utf-8".parse().expect("the type reads"));
  headers.insert("x-file-size", header_value(&whole.to_string()));

  (StatusCode::OK, headers, held).into_response()
}

/// Where a writing call put its entry: the one segment the route names, before `/content`.
pub(super) fn written(path: &str) -> String {
  path.trim_end_matches("/content").rsplit('/').next().unwrap_or_default().to_owned()
}

/// The whole JSON body a stand-in call carried.
pub(super) fn json_body(body: &[u8]) -> Value {
  serde_json::from_slice(body).unwrap_or_else(|_| json!({}))
}

/// One text field of a body the stand-in was sent.
pub(super) fn field(body: &[u8], name: &str) -> String {
  json_body(body).get(name).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// A share link as `POST /shares` answers it, under the settings' own share address.
pub(super) fn link(owner: &str, body: &[u8]) -> Value {
  let asked = json_body(body);
  let path = asked["path"].as_str().unwrap_or_default();

  json!({
    "token": format!("t-{owner}"),
    "placeName": asked["placeName"],
    "path": path,
    "name": path.rsplit('/').next().unwrap_or_default(),
    "kind": "file",
    "url": format!("http://localhost:3000/files/share/t-{owner}"),
    "actorName": asked["actorName"],
    "createdAt": 1_795_134_600_000_i64,
    "expiresAt": asked["expiresAt"],
  })
}

pub(super) fn header_value(value: &str) -> axum::http::HeaderValue {
  value.parse().expect("the value reads")
}

pub(super) fn header(request: &Request, name: &str) -> String {
  request
    .headers()
    .get(name)
    .and_then(|value| value.to_str().ok())
    .unwrap_or_default()
    .to_owned()
}

/// One place, as the route answers it: `kind` and the fields a person reads.
pub(super) fn place(name: &str, kind: &str, label: &str, free: Option<u64>) -> Value {
  json!({
    "name": name, "kind": kind, "label": label, "freeBytes": free,
    "nodeName": null, "driveKey": null, "mount": null, "reason": null, "reasonCode": null,
  })
}

/// A place that cannot be opened now, which a line says outright.
pub(super) fn closed_store() -> Value {
  json!({
    "name": "garage", "kind": "store", "label": "Garage", "freeBytes": null,
    "nodeName": null, "driveKey": null, "mount": null,
    "reason": "Garage's configuration file could not be read", "reasonCode": "garage-config-unreadable",
  })
}

/// One entry of a folder, as the route answers it: the folder carries a link, so a line says where it leads.
pub(super) fn entry(path: &str, kind: &str, bytes: Option<u64>) -> Value {
  json!({
    "placeName": "drive", "path": path, "name": path.rsplit('/').next().unwrap_or_default(),
    "kind": kind, "byteCount": bytes, "changedAt": 1_795_134_600_000_i64,
    "linkTarget": (kind == "folder").then_some("../linked"),
  })
}

/// A page cut to the `limit` asked for, and whether more stands behind the cut.
pub(super) fn held_to<T>(items: Vec<T>, query: &str) -> (Vec<T>, bool) {
  let most = query
    .split('&')
    .find_map(|pair| pair.strip_prefix("limit="))
    .and_then(|named| named.parse::<usize>().ok());

  match most {
    Some(most) if items.len() > most => (items.into_iter().take(most).collect(), true),
    _ => (items, false),
  }
}

pub(super) fn receiver_of(asked: Shared, turn: Turn, paths: Paths, grounds: PathBuf) -> Router {
  Router::new()
    .route("/acting-account", get(acting_account))
    .with_state((asked, turn, paths, grounds))
}

pub(super) fn service_of(asked: Shared, paths: Paths) -> Router {
  Router::new().route("/{*rest}", any(places_and_files)).with_state((asked, paths))
}

/// The two stand-ins on ports of their own, beside a data root whose settings name both: the receiver answering
/// as `turn` says of the turn and as `paths` of what a path of this machine is open to, and a drive service
/// answering what each owner holds.
pub(super) async fn stand_ins_as(name: &str, turn: Turn, paths: Paths) -> (Shared, PathBuf) {
  let asked = Arc::new(Mutex::new(Asked::default()));
  let receiver =
    serve_standin(receiver_of(Arc::clone(&asked), turn, paths, grounds_of(&stands(name)))).await;
  let drive = serve_standin(service_of(Arc::clone(&asked), paths)).await;

  (asked, data_root(name, &receiver, &drive))
}

/// The same, with the acting account an ordinary person's, reaching its own ground alone.
pub(super) async fn stand_ins(name: &str, turn: Turn) -> (Shared, PathBuf) {
  stand_ins_as(name, turn, Paths::Closed).await
}

/// A data root whose `env/drive.toml` names the drive service's address and the receiver's, as the deployment's
/// own file stands them.
pub(super) fn data_root(name: &str, receiver: &str, drive: &str) -> PathBuf {
  let root = scratch(name);

  std::fs::create_dir_all(root.join("env")).expect("the env folder is made");
  std::fs::write(
    root.join("env/drive.toml"),
    format!(
      "[server]\nlisten = \"{}\"\ntoken = \"{TOKEN}\"\n\
       [receiver]\naddress = \"{receiver}\"\ntoken = \"{RECEIVER_TOKEN}\"\n",
      drive.trim_start_matches("http://")
    ),
  )
  .expect("the settings are written");

  root
}

/// A folder of its own for one test, with a `machine` folder holding one file, for the entry that writes a
/// drive file down and the one refusing a path it may not reach.
pub(super) fn scratch(name: &str) -> PathBuf {
  let folder = stands(name);
  let _ = std::fs::remove_dir_all(&folder);
  std::fs::create_dir_all(folder.join("machine")).expect("the scratch folder is made");
  std::fs::write(folder.join("machine").join("standing.bin"), b"what stands here")
    .expect("the file of the machine is written");
  std::fs::create_dir_all(grounds_of(&folder).join(SECOND)).expect("the second person's ground is made");
  std::fs::write(own_file(&folder), OWN).expect("a file of the second person's ground is written");

  folder
}

/// The folder each person's own ground stands under in a scratch folder, one folder named by the account.
pub(super) fn grounds_of(scratch: &Path) -> PathBuf {
  scratch.join("grounds")
}

/// A file of the second person's own ground.
pub(super) fn own_file(scratch: &Path) -> PathBuf {
  grounds_of(scratch).join(SECOND).join("own.md")
}

/// The path `drive_read` is called with, on the machine the call runs on.
pub(super) fn machine_path(root: &Path) -> PathBuf {
  root.join("machine").join("standing.bin")
}

/// A call as the tool host hands it: the entry, the session's holder, and the deployment the record names.
pub(super) fn call(root: &Path, entry: &str, holder: &str, arguments: Value) -> String {
  json!({
    "protocol": 1,
    "kind": "call",
    "entry": full_name(entry),
    "arguments": arguments,
    "session": {
      "holderName": holder, "namespaces": ["bmo"], "capabilities": ["room.tools"], "grants": [],
      "variables": { "BMO_DATA_DIR": root.to_string_lossy() }, "createdAt": 1,
    },
  })
  .to_string()
}

pub(super) fn refusal_text(result: &Value) -> String {
  assert_eq!(result["isError"], json!(true), "a refusal: {result}");

  result["content"][0]["text"].as_str().expect("the refusal says why").to_owned()
}

pub(super) fn lines(result: &Value) -> String {
  assert_eq!(result["isError"], json!(false), "an answer: {result}");

  result["content"][0]["text"].as_str().expect("the answer reads").to_owned()
}

pub(super) fn held_object(result: &Value) -> Value {
  assert_eq!(result["isError"], json!(false), "an answer: {result}");

  result["structuredContent"].clone()
}

/// One entry's answer, refused in the sentence naming which entry refused.
pub(super) async fn asked(root: &Path, entry: &str, holder: &str, arguments: Value) -> Value {
  let result = answer(&call(root, entry, holder, arguments)).await;

  assert_eq!(result["isError"], json!(false), "{entry}: {result}");

  result
}

pub(super) fn record(asked: &Shared) -> Asked {
  let held = asked.lock().expect("the record opens");

  Asked {
    acting: held.acting.clone(),
    rooms: held.rooms.clone(),
    service: held.service.clone(),
    reach: held.reach.clone(),
  }
}

/// Every entry of the tool with the arguments that reach one route each.
pub(super) fn entry_calls(root: &Path) -> Vec<(&'static str, Value)> {
  vec![
    ("drive_places", json!({ "limit": 10 })),
    (
      "drive_entries",
      json!({ "placeName": "drive", "path": "notes", "after": 2, "limit": 5 }),
    ),
    ("drive_read", json!({ "placeName": "drive", "entryPath": "notes/plan.md" })),
    (
      "drive_write",
      json!({ "placeName": "drive", "entryPath": "notes/plan.md", "readFrom": machine_path(root), "conflict": "refuse" }),
    ),
    ("drive_folder", json!({ "placeName": "drive", "path": "notes", "conflict": "rename" })),
    (
      "drive_move",
      json!({ "placeName": "drive", "entryPath": "notes/plan.md", "path": "notes/week.md", "conflict": "replace" }),
    ),
    (
      "drive_copy",
      json!({ "placeName": "drive", "paths": ["notes/plan.md"], "to": "archive", "toPlaceName": "garage", "conflict": "skip" }),
    ),
    ("drive_delete", json!({ "placeName": "drive", "entryPath": "notes/week.md" })),
    (
      "drive_share",
      json!({ "placeName": "drive", "path": "notes/plan.md", "expiresAt": 1_796_000_000_000_i64, "actorName": "tester" }),
    ),
  ]
}

/// Names in order, since the registry answers the entries in no order an author may rely on.
pub(super) fn sorted(names: impl IntoIterator<Item = impl Into<String>>) -> Vec<String> {
  let mut names: Vec<String> = names.into_iter().map(Into::into).collect();

  names.sort();
  names
}

/// The scratch service, its store and its spaces, with `FIRST` reaching this machine's node: the data root the
/// tool reads, beside it.
pub(super) async fn scratch_service(name: &str) -> (PathBuf, DriveClient, DriveClient) {
  let folder = scratch(name);

  std::fs::create_dir_all(folder.join("service")).expect("the service's folder is made");

  let address = served(&folder.join("service"), FIRST).await;
  let root = data_root(
    &format!("{name}-root"),
    &serve_standin(receiver_of(
      Arc::new(Mutex::new(Asked::default())),
      Turn::Own,
      Paths::Open,
      grounds_of(&folder),
    ))
    .await,
    &address,
  );

  (root, client(&address, FIRST), client(&address, SECOND))
}

/// What one owner's drive holds, in its order.
pub(super) async fn paths(client: &DriveClient) -> Vec<String> {
  let page = client
    .entries("drive", &bmo_drive::wire::EntriesQuery::default())
    .await
    .expect("the folder lists");

  page.items.iter().map(|entry| entry.path.clone()).collect()
}

/// Shares one entry of the first's drive with the second, answering the share's number.
pub(super) async fn shared_with_second(first: &DriveClient, path: &str) -> i64 {
  first
    .create_member_shares(&MemberShareRequest {
      place_name: "drive".to_owned(),
      path: path.to_owned(),
      users: vec![SECOND.to_owned()],
      permission: SharePermission::Read,
    })
    .await
    .expect("the first shares an entry with the second")
    .items[0]
    .id
}

/// Where a test's scratch folder stands, made or not.
pub(super) fn stands(name: &str) -> PathBuf {
  scratch_path(&format!("tool-{name}"))
}
