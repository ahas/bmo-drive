//! The hosted tool's entries (`docs/api.md`, 「The hosted tool」), called as the tool host calls it.
//!
//! Whose account a call acts for is the standing rule under every one of them: the session record's holder,
//! asked of the receiver for its own account, for whose words the turn it is answering holds and for the folders of
//! its own ground, and of the drive service for whether that account reaches this machine's node. These tests hold every
//! entry to that one road, and to refusing before any call of the service is made where the turn is not that
//! person's own, where the receiver says nothing of the turn, and where the holder stands for no account; the two
//! roads taking a path of this machine are held to the acting account's own ground, with the same words for a
//! path outside it standing there and one standing nowhere. The stand-in service answers each owner what that owner holds, so an entry is
//! seen to carry only its own person's key, and the service's own routes over a scratch store hold two people
//! apart. No file of anyone outside the scratch folders is touched.
//!
//! The manifest, the schemas, the manual and the entries the executable answers are held to one another here
//! too, so an entry registered, declared or written down alone is a failing test.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use bmo_drive::client::DriveClient;
use bmo_drive::tool::{answer, entries, entry_faults, full_name, held};
use bmo_drive::wire::{FolderRequest, MemberShareRequest, SharePermission, WriteQuery};
use receiver_client::ActingAccount;
use serde_json::{Value, json};

use crate::owners::{TOKEN, served};

const RECEIVER_TOKEN: &str = "receiver-test-token";

/// The two people of these tests, by the account their supervisors act as. The first is the account the drive
/// service answers as reaching this machine's node, in the scratch service as in the stand-in.
const FIRST: &str = "60";
const SECOND: &str = "61";

/// The entries that change nothing, which the host reaches by `call`; every other entry changes something
/// and is reached by `act`.
const READING: [&str; 3] = ["drive_places", "drive_entries", "drive_read"];
/// The two entries that end something, which the host marks `destructive`.
const ENDING: [&str; 2] = ["drive_delete", "drive_share"];
/// Every entry of the tool: each is held to the person rule, whatever it reads or changes.
const ALL: [&str; 9] = [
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
const BODY_MOST: usize = 8 * 1024 * 1024;
/// The largest file one call writes, as the entry states it.
const WRITE_MOST: u64 = 64 * 1024 * 1024;
/// The bytes a stand-in sends before it breaks a reading off, past what a socket carries at once.
const PART_BYTES: usize = 2 * 1024 * 1024;

/// What stands in each person's drive: a text, a longer text, a text whose last character the bound cuts, an
/// empty file and a file that is no text.
const PLAN: &str = "the plan for the week";
const OTHER_PLAN: &str = "another person's plan, not the first's";
const BOUND: u64 = 32 * 1024;
/// The bytes of the file that is no text: a picture's header, no UTF-8.
const NOT_TEXT: &[u8] = b"\x89PNG\xFF\xFE\x00\x01";
/// The words of a file standing in the second person's own ground.
const OWN: &str = "the second person's own words";
/// The ground's one sentence for a path outside the acting account's own ground.
const OUTSIDE: &str = "the path is not one of the caller's own";
/// Three ASCII bytes and one character written in two, so a bound of four bytes cuts the character in half.
const CUT: &[u8] = b"aaa\xC3\xA9";

/// What a path of this machine is open to for the account a call acts for: the whole machine where the drive
/// service answers that account as reaching this machine's node, and otherwise the folders of its own ground the
/// receiver answers.
#[derive(Clone, Copy)]
enum Paths {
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
enum Turn {
  /// Every word of the turn is the acting person's own.
  Own,
  /// The turn holds another's words beside them.
  Mixed,
  /// The receiver says nothing of the turn, which stands for no turn of one person's.
  Unasked,
}

/// One call the stand-in service saw.
#[derive(Debug, Clone)]
struct Reached {
  /// Its method, path and query as one line.
  line: String,
  /// The owner key it carried.
  owner: String,
  /// The bytes it carried, empty where it carried none.
  body: Vec<u8>,
}

/// What the stand-ins were asked, in the order they were asked.
#[derive(Debug, Default)]
struct Asked {
  /// Each supervisor name the receiver was asked to act as, with the token it was asked with.
  acting: Vec<(String, String)>,
  /// Each call the stand-in service saw, but the reads of what an owner reaches.
  service: Vec<Reached>,
  /// Each owner key whose reach the stand-in service was asked.
  reach: Vec<String>,
}

type Shared = Arc<Mutex<Asked>>;

fn bearer(headers: &HeaderMap) -> String {
  headers
    .get("authorization")
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.strip_prefix("Bearer "))
    .unwrap_or_default()
    .to_owned()
}

fn refused(status: StatusCode, body: Value) -> Response {
  (status, axum::Json(body)).into_response()
}

/// The refusal of what the caller may not do, in the shape the service answers it in: its sentence beside
/// `whoMay` and `next`.
fn forbidden(what: &str) -> Response {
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
async fn acting_account(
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

  asked
    .lock()
    .expect("the record opens")
    .acting
    .push((supervisor.clone(), bearer(&headers)));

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
async fn places_and_files(State((asked, paths)): State<(Shared, Paths)>, request: Request) -> Response {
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
fn content(owner: &str, path: &str, query: &str) -> Response {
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
fn written(path: &str) -> String {
  path.trim_end_matches("/content").rsplit('/').next().unwrap_or_default().to_owned()
}

/// The whole JSON body a stand-in call carried.
fn json_body(body: &[u8]) -> Value {
  serde_json::from_slice(body).unwrap_or_else(|_| json!({}))
}

/// One text field of a body the stand-in was sent.
fn field(body: &[u8], name: &str) -> String {
  json_body(body).get(name).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// A share link as `POST /shares` answers it, under the settings' own share address.
fn link(owner: &str, body: &[u8]) -> Value {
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

fn header_value(value: &str) -> axum::http::HeaderValue {
  value.parse().expect("the value reads")
}

fn header(request: &Request, name: &str) -> String {
  request
    .headers()
    .get(name)
    .and_then(|value| value.to_str().ok())
    .unwrap_or_default()
    .to_owned()
}

/// One place, as the route answers it: `kind` and the fields a person reads.
fn place(name: &str, kind: &str, label: &str, free: Option<u64>) -> Value {
  json!({
    "name": name, "kind": kind, "label": label, "freeBytes": free,
    "nodeName": null, "driveKey": null, "mount": null, "reason": null, "reasonCode": null,
  })
}

/// A place that cannot be opened now, which a line says outright.
fn closed_store() -> Value {
  json!({
    "name": "garage", "kind": "store", "label": "Garage", "freeBytes": null,
    "nodeName": null, "driveKey": null, "mount": null,
    "reason": "Garage's configuration file could not be read", "reasonCode": "garage-config-unreadable",
  })
}

/// One entry of a folder, as the route answers it: the folder carries a link, so a line says where it leads.
fn entry(path: &str, kind: &str, bytes: Option<u64>) -> Value {
  json!({
    "placeName": "drive", "path": path, "name": path.rsplit('/').next().unwrap_or_default(),
    "kind": kind, "byteCount": bytes, "changedAt": 1_795_134_600_000_i64,
    "linkTarget": (kind == "folder").then_some("../linked"),
  })
}

/// A page cut to the `limit` asked for, and whether more stands behind the cut.
fn held_to<T>(items: Vec<T>, query: &str) -> (Vec<T>, bool) {
  let most = query
    .split('&')
    .find_map(|pair| pair.strip_prefix("limit="))
    .and_then(|named| named.parse::<usize>().ok());

  match most {
    Some(most) if items.len() > most => (items.into_iter().take(most).collect(), true),
    _ => (items, false),
  }
}

async fn on_port(router: Router) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port reads"));

  tokio::spawn(async move { axum::serve(listener, router).await });

  address
}

fn receiver_of(asked: Shared, turn: Turn, paths: Paths, grounds: PathBuf) -> Router {
  Router::new()
    .route("/acting-account", get(acting_account))
    .with_state((asked, turn, paths, grounds))
}

fn service_of(asked: Shared, paths: Paths) -> Router {
  Router::new().route("/{*rest}", any(places_and_files)).with_state((asked, paths))
}

/// The two stand-ins on ports of their own, beside a data root whose settings name both: the receiver answering
/// as `turn` says of the turn and as `paths` of what a path of this machine is open to, and a drive service
/// answering what each owner holds.
async fn stand_ins_as(name: &str, turn: Turn, paths: Paths) -> (Shared, PathBuf) {
  let asked = Arc::new(Mutex::new(Asked::default()));
  let receiver =
    on_port(receiver_of(Arc::clone(&asked), turn, paths, grounds_of(&scratch_path(name)))).await;
  let drive = on_port(service_of(Arc::clone(&asked), paths)).await;

  (asked, data_root(name, &receiver, &drive))
}

/// The same, with the acting account an ordinary person's, reaching its own ground alone.
async fn stand_ins(name: &str, turn: Turn) -> (Shared, PathBuf) {
  stand_ins_as(name, turn, Paths::Closed).await
}

/// A data root whose `env/drive.toml` names the drive service's address and the receiver's, as the deployment's
/// own file stands them.
fn data_root(name: &str, receiver: &str, drive: &str) -> PathBuf {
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
fn scratch(name: &str) -> PathBuf {
  let folder = scratch_path(name);
  let _ = std::fs::remove_dir_all(&folder);
  std::fs::create_dir_all(folder.join("machine")).expect("the scratch folder is made");
  std::fs::write(folder.join("machine").join("standing.bin"), b"what stands here")
    .expect("the file of the machine is written");
  std::fs::create_dir_all(grounds_of(&folder).join(SECOND)).expect("the second person's ground is made");
  std::fs::write(own_file(&folder), OWN).expect("a file of the second person's ground is written");

  folder
}

/// Where a test's scratch folder stands, made or not.
fn scratch_path(name: &str) -> PathBuf {
  Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("tool-{}-{name}", std::process::id()))
}

/// The folder each person's own ground stands under in a scratch folder, one folder named by the account.
fn grounds_of(scratch: &Path) -> PathBuf {
  scratch.join("grounds")
}

/// A file of the second person's own ground.
fn own_file(scratch: &Path) -> PathBuf {
  grounds_of(scratch).join(SECOND).join("own.md")
}

/// The path `drive_read` is called with, on the machine the call runs on.
fn machine_path(root: &Path) -> PathBuf {
  root.join("machine").join("standing.bin")
}

/// A call as the tool host hands it: the entry, the session's holder, and the deployment the record names.
fn call(root: &Path, entry: &str, holder: &str, arguments: Value) -> String {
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

fn refusal_text(result: &Value) -> String {
  assert_eq!(result["isError"], json!(true), "a refusal: {result}");

  result["content"][0]["text"].as_str().expect("the refusal says why").to_owned()
}

fn lines(result: &Value) -> String {
  assert_eq!(result["isError"], json!(false), "an answer: {result}");

  result["content"][0]["text"].as_str().expect("the answer reads").to_owned()
}

fn held_object(result: &Value) -> Value {
  assert_eq!(result["isError"], json!(false), "an answer: {result}");

  result["structuredContent"].clone()
}

/// One entry's answer, refused in the sentence naming which entry refused.
async fn asked(root: &Path, entry: &str, holder: &str, arguments: Value) -> Value {
  let result = answer(&call(root, entry, holder, arguments)).await;

  assert_eq!(result["isError"], json!(false), "{entry}: {result}");

  result
}

fn record(asked: &Shared) -> Asked {
  let held = asked.lock().expect("the record opens");

  Asked {
    acting: held.acting.clone(),
    service: held.service.clone(),
    reach: held.reach.clone(),
  }
}

/// Every entry of the tool with the arguments that reach one route each.
fn entry_calls(root: &Path) -> Vec<(&'static str, Value)> {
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
fn sorted(names: impl IntoIterator<Item = impl Into<String>>) -> Vec<String> {
  let mut names: Vec<String> = names.into_iter().map(Into::into).collect();

  names.sort();
  names
}

// ------------------------------------------------------------------------------- whose account a call acts for

#[tokio::test]
async fn every_entry_asks_the_receiver_first_and_the_service_as_that_person_alone() {
  // The first person reaches this machine, so the one entry reading a file of this machine is seen to read it.
  let (asked, root) = stand_ins_as("road", Turn::Own, Paths::Open).await;
  let calls = entry_calls(&root);

  assert_eq!(
    sorted(calls.iter().map(|(name, _)| *name)),
    sorted(ALL),
    "every entry of this stage is walked here"
  );

  for (name, arguments) in &calls {
    let result = answer(&call(&root, name, "u60", arguments.clone())).await;

    assert_eq!(result["isError"], json!(false), "{name}: {result}");
  }

  let seen = record(&asked);

  assert_eq!(
    seen.acting,
    vec![("u60".to_owned(), RECEIVER_TOKEN.to_owned()); calls.len()],
    "each call asks the receiver, under its own token, whose account it acts for, and only that one"
  );
  // The places' first page also asks what other owners share with the person, as the files screen does.
  let routes = [
    "GET /places",
    "GET /shared",
    "GET /places/drive/entries",
    "GET /places/drive/entries/notes%2Fplan.md/content",
    "PUT /places/drive/entries/notes%2Fplan.md/content",
    "POST /places/drive/folders",
    "PATCH /places/drive/entries/notes%2Fplan.md",
    "POST /places/drive/copies",
    "DELETE /places/drive/entries/notes%2Fweek.md",
    "POST /shares",
  ];

  assert_eq!(
    seen.service.iter().map(|call| call.owner.as_str()).collect::<Vec<_>>(),
    vec![FIRST; routes.len()],
    "every call of the service carries the acting account's key"
  );
  assert_eq!(
    seen.reach,
    vec![FIRST.to_owned(); calls.len()],
    "each call asks the service what the acting account reaches, for that account alone"
  );
  assert!(
    seen.service.len() == routes.len()
      && seen.service.iter().zip(routes).all(|(call, route)| call.line.starts_with(route)),
    "each entry calls its own routes alone, by their own methods: {:?}",
    seen.service.iter().map(|call| call.line.clone()).collect::<Vec<_>>()
  );
}

#[tokio::test]
async fn a_turn_whose_words_are_not_all_one_persons_is_refused_before_anything_is_touched() {
  let (asked, root) = stand_ins("mixed", Turn::Mixed).await;

  for (name, arguments) in entry_calls(&root) {
    let why = refusal_text(&answer(&call(&root, name, "u60", arguments)).await);

    assert!(
      why.contains("is answering a turn whose words are not all its own person's"),
      "{name}: {why}"
    );
  }

  let seen = record(&asked);

  assert_eq!(seen.acting.len(), ALL.len(), "each call asked the receiver");
  assert!(seen.service.is_empty(), "nothing of a place was read: {:?}", seen.service);
}

#[tokio::test]
async fn a_receiver_that_says_nothing_of_the_turn_acts_for_no_one() {
  let (asked, root) = stand_ins("unasked", Turn::Unasked).await;

  for (name, arguments) in entry_calls(&root) {
    let why = refusal_text(&answer(&call(&root, name, "u60", arguments)).await);

    assert!(why.contains("the receiver said nothing of whose words"), "{name}: {why}");
  }

  assert!(record(&asked).service.is_empty(), "an unstated turn reads nothing");
}

#[tokio::test]
async fn a_supervisor_standing_for_no_account_of_its_own_is_refused() {
  let (asked, root) = stand_ins("no-account", Turn::Own).await;

  // The three refusals the receiver gives: no such supervisor, one under an organisation unit, and the
  // platform's own BMO, registered with no owner account.
  for holder in ["nobody", "unit-12", "bmo"] {
    let why = refusal_text(&answer(&call(&root, "drive_places", holder, json!({}))).await);

    assert!(why.contains("has no account of its own to act as"), "{holder}: {why}");
  }

  assert_eq!(record(&asked).acting.len(), 3, "each holder was asked of once");
  assert!(record(&asked).service.is_empty(), "no account, no call");
}

#[tokio::test]
async fn a_session_naming_no_holder_is_refused_without_asking_anyone() {
  let (asked, root) = stand_ins("no-holder", Turn::Own).await;

  for (name, arguments) in entry_calls(&root) {
    let why = refusal_text(&answer(&call(&root, name, "", arguments)).await);

    assert!(
      why.contains("the session names no one holding it"),
      "{name}: {why} is the sentence for a record naming no holder"
    );
  }

  let seen = record(&asked);

  assert!(seen.acting.is_empty(), "a record naming no holder asks nobody");
  assert!(seen.service.is_empty(), "and reaches nothing");
}

#[tokio::test]
async fn an_argument_naming_an_owner_or_a_standing_is_refused_and_reaches_nothing() {
  let (asked, root) = stand_ins("arguments", Turn::Own).await;

  for (name, arguments) in entry_calls(&root) {
    for injected in [
      json!({ "ownerKey": "1" }),
      json!({ "owner": "1" }),
      json!({ "administrator": true }),
      json!({ "account": FIRST }),
    ] {
      let mut asked_with = arguments.clone();

      asked_with
        .as_object_mut()
        .expect("the arguments are an object")
        .extend(injected.as_object().expect("the injection is an object").clone());

      let why = refusal_text(&answer(&call(&root, name, "u60", asked_with)).await);

      assert!(why.starts_with("The arguments are not the tool's"), "{name}: {why}");
    }
  }

  assert!(record(&asked).service.is_empty(), "a name the entry does not offer reaches nothing");
}

// ------------------------------------------------------------------------------------------ what an answer holds

#[tokio::test]
async fn the_places_are_read_as_the_person_holds_them() {
  let (_asked, root) = stand_ins_as("places", Turn::Own, Paths::Open).await;

  // The account reaching this machine's node sees this machine's places beside its drive.
  let places = held_object(&answer(&call(&root, "drive_places", "u60", json!({}))).await);
  let named = places["items"]
    .as_array()
    .expect("a page of places")
    .iter()
    .map(|place| place["name"].as_str().expect("a place names itself").to_owned())
    .collect::<Vec<_>>();

  assert_eq!(named, ["drive", "volume:/data", "garage"], "the places stand in their one order");
  assert_eq!(places["items"][2]["reasonCode"], json!("garage-config-unreadable"));

  let read = lines(&answer(&call(&root, "drive_places", "u60", json!({}))).await);

  assert!(read.contains("drive  drive  drive  4000000 bytes free"), "a place as a line: {read}");
  assert!(read.contains("cannot be opened now: Garage"), "why a place cannot be opened: {read}");

  let paged = lines(&answer(&call(&root, "drive_places", "u60", json!({ "after": 3, "limit": 1 }))).await);

  assert!(
    paged.contains("ask again with after set to 4 for the next places"),
    "the cursor a page names is the count to ask again with: {paged}"
  );

  // An ordinary person reaches their own drive alone, and the machine's places answer them the route's 403.
  let mine = held_object(&answer(&call(&root, "drive_places", "u61", json!({}))).await);

  assert_eq!(mine["items"].as_array().expect("a page").len(), 1, "one place is theirs");
  assert_eq!(mine["items"][0]["name"], json!("drive"));

  let why = refusal_text(&answer(&call(&root, "drive_places", "u61", json!({ "nodeName": "pc" }))).await);

  assert!(why.contains("the drive service answered 403 forbidden"), "{why}");
  assert!(why.contains("holds editor on agency/node:pc"), "who may is said: {why}");
  assert!(why.contains("Next: Ask the node's owner"), "what next is said: {why}");
}

#[tokio::test]
async fn a_folder_lists_its_entries_with_the_paths_that_open_them() {
  let (asked, root) = stand_ins("entries", Turn::Own).await;
  let result = answer(
    &call(&root, "drive_entries", "u60", json!({ "placeName": "drive", "path": "notes", "sort": "changedAt", "order": "desc", "folders": true, "fresh": true })),
  )
  .await;
  let read = lines(&result);
  let page = held_object(&result);

  assert!(read.starts_with("2 of 7 entries of drive notes"), "the head line: {read}");
  assert!(read.contains("notes  folder  link to ../linked"), "where a link leads: {read}");
  assert!(
    read.contains("notes/plan.md  file  21 bytes"),
    "an entry named by the path that opens it: {read}"
  );
  assert_eq!(page["totalCount"], json!(7), "the folder's whole count stands beside the page");
  assert_eq!(page["items"][1]["path"], json!("notes/plan.md"));

  let asked_with = &record(&asked).service[0].line;

  for naming in ["path=notes", "sort=changedAt", "order=desc", "folders=true", "fresh=true"] {
    assert!(asked_with.contains(naming), "the route is asked as the call named it: {asked_with}");
  }

  let paged = lines(
    &answer(&call(
      &root,
      "drive_entries",
      "u60",
      json!({ "placeName": "drive", "after": 2, "limit": 1 }),
    ))
    .await,
  );

  assert!(
    paged.contains("ask again with after set to 3 for the next entries"),
    "the page's cursor is a count of what was read: {paged}"
  );

  // The place's top is the path left out, and says so in its own line.
  let top = lines(&answer(&call(&root, "drive_entries", "u60", json!({ "placeName": "drive" }))).await);

  assert!(top.starts_with("2 of 7 entries of drive (top)"), "the place's top: {top}");
}

#[tokio::test]
async fn a_small_text_file_is_answered_as_its_text() {
  let (_asked, root) = stand_ins("text", Turn::Own).await;
  let result = answer(&call(
    &root,
    "drive_read",
    "u60",
    json!({ "placeName": "drive", "entryPath": "notes/plan.md" }),
  ))
  .await;
  let read = lines(&result);
  let file = held_object(&result);

  assert!(
    read.contains(&format!("drive:notes/plan.md  {} bytes", PLAN.len())),
    "the head line: {read}"
  );
  assert!(read.ends_with(PLAN), "the text stands in the reading too: {read}");
  assert_eq!(file["text"], json!(PLAN));
  assert_eq!(file["truncated"], json!(false));
  assert_eq!(file["byteCount"], json!(PLAN.len()));
  assert_eq!(file["name"], json!("plan.md"), "the path's last name");
  assert_eq!(file["savedTo"], Value::Null, "nothing was written of this machine");
  assert_eq!(file["savedBytes"], Value::Null);

  // An empty file is text holding nothing, not a failure.
  let empty = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "empty.txt" }),
    ))
    .await,
  );

  assert_eq!(empty["text"], json!(""), "an empty file answers its empty text");
  assert_eq!(empty["truncated"], json!(false));
}

#[tokio::test]
async fn a_longer_text_is_answered_to_the_bound_and_says_so() {
  let (_asked, root) = stand_ins("long", Turn::Own).await;
  let whole = BOUND + 8_000;
  let result = answer(&call(
    &root,
    "drive_read",
    "u60",
    json!({ "placeName": "drive", "entryPath": "long.txt" }),
  ))
  .await;
  let read = lines(&result);
  let file = held_object(&result);
  let text = file["text"].as_str().expect("the answer holds text");

  assert_eq!(text.chars().count() as u64, BOUND, "one answer carries the bound alone");
  assert_eq!(file["truncated"], json!(true), "and says the file runs past it");
  assert_eq!(file["byteCount"], json!(whole), "the whole file's length stands beside it");
  assert!(
    read.contains(&format!("{whole} bytes, its first {BOUND} bytes")),
    "the line says what it holds: {read}"
  );
  assert!(
    read.contains("the text is cut short here; its whole stands in the answer"),
    "the reading is no second source: {read}"
  );

  // `head` asks for fewer bytes; more than one answer carries is refused with the bound named.
  let some = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "long.txt", "head": 12 }),
    ))
    .await,
  );

  assert_eq!(some["text"], json!("aaaaaaaaaaaa"), "the head the call asked for");
  assert_eq!(some["truncated"], json!(true));

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "long.txt", "head": whole }),
    ))
    .await,
  );

  assert!(why.contains(&format!("at most {BOUND} bytes")), "{why}");
  assert!(why.contains("saveTo"), "the road past the bound is named: {why}");
}

#[tokio::test]
async fn a_text_cut_at_the_bound_loses_only_the_unfinished_character() {
  let (_asked, root) = stand_ins("cut", Turn::Own).await;
  let file = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "cut.txt", "head": 4 }),
    ))
    .await,
  );

  assert_eq!(file["text"], json!("aaa"), "the cut bytes stand whole before it");
  assert_eq!(file["truncated"], json!(true), "and the file is longer still");

  // Read whole, the same file is text to its end.
  let whole = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "cut.txt" }),
    ))
    .await,
  );

  assert_eq!(whole["text"], json!("aaaé"), "the character the bound would cut stands here");
  assert_eq!(whole["truncated"], json!(false));
}

#[tokio::test]
async fn a_file_that_is_no_text_names_the_road_it_can_take() {
  // The account reaching this machine's node: the road out is a path of this machine, and the entry names it.
  let (_asked, open) = stand_ins_as("binary-admin", Turn::Own, Paths::Open).await;
  let why = refusal_text(
    &answer(&call(
      &open,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "photo.png" }),
    ))
    .await,
  );

  assert!(why.contains("is not text"), "{why}");
  assert!(why.contains(&format!("{} bytes", NOT_TEXT.len())), "its length is said: {why}");
  assert!(why.contains("name saveTo to write it down on this machine"), "the road is named: {why}");

  // Every other person takes the same road, into their own ground.
  let (_asked, closed) = stand_ins("binary-person", Turn::Own).await;
  let why = refusal_text(
    &answer(&call(
      &closed,
      "drive_read",
      "u61",
      json!({ "placeName": "drive", "entryPath": "photo.png" }),
    ))
    .await,
  );

  assert!(why.contains("is not text"), "{why}");
  assert!(why.contains("name saveTo to write it down on this machine"), "the road is named: {why}");
}

#[tokio::test]
async fn the_services_own_refusals_come_back_with_their_code_and_sentence() {
  let (_asked, root) = stand_ins("refusals", Turn::Own).await;

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "gone.txt" }),
    ))
    .await,
  );

  assert!(why.contains("the drive service answered 404 not-found"), "{why}");
  assert!(!why.contains("whoMay"), "a refusal of nothing there names no standing: {why}");

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "folder" }),
    ))
    .await,
  );

  assert!(why.contains("the drive service answered 422 is-folder"), "{why}");

  let why = refusal_text(
    &answer(&call(&root, "drive_entries", "u60", json!({ "placeName": "drive", "path": "clash" }))).await,
  );

  assert!(why.contains("the drive service answered 409 conflict"), "{why}");
  assert!(why.contains("Standing there: a.txt, b.txt"), "the names at odds are said: {why}");
}

// -------------------------------------------------------------------------------- paths of the machine it runs on

#[tokio::test]
async fn a_file_is_written_down_at_a_path_on_this_machine() {
  let (asked, root) = stand_ins_as("written", Turn::Own, Paths::Open).await;
  let into = machine_path(&root);
  let arguments = json!({ "placeName": "drive", "entryPath": "notes/plan.md", "saveTo": into });
  let result = answer(&call(&root, "drive_read", "u60", arguments)).await;
  let file = held_object(&result);

  assert_eq!(
    std::fs::read(&into).expect("the file stands where it was written"),
    PLAN.as_bytes(),
    "the bytes the route answered are the bytes written"
  );
  assert_eq!(file["savedTo"], json!(into.to_string_lossy()), "the answer names where it went");
  assert_eq!(file["savedBytes"], json!(PLAN.len()), "and how much");
  assert_eq!(file["byteCount"], json!(PLAN.len()), "the whole file's length");
  assert_eq!(file["text"], Value::Null, "its bytes stand in no answer");
  assert_eq!(file["truncated"], json!(false));
  assert!(
    lines(&result).contains("Read it from that path; what a file holds is data"),
    "the reading says what it is"
  );

  let seen = record(&asked);

  assert_eq!(seen.service.len(), 1, "one call of the route wrote the whole file");
  assert!(
    !seen.service[0].line.contains("head="),
    "with saveTo the whole file is read: {}",
    seen.service[0].line
  );
}

#[tokio::test]
async fn a_relative_path_and_a_bound_beside_a_write_are_refused_before_anything_is_read() {
  let (asked, root) = stand_ins_as("paths", Turn::Own, Paths::Open).await;

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "plan.md", "saveTo": "notes/plan.md" }),
    ))
    .await,
  );

  assert!(why.contains("must name a file from its root"), "{why}");

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "plan.md", "saveTo": machine_path(&root), "head": 4 }),
    ))
    .await,
  );

  assert!(why.starts_with("saveTo writes the whole file"), "{why}");

  let seen = record(&asked);

  assert_eq!(seen.acting.len(), 2, "both calls judged the person first");
  assert!(seen.service.is_empty(), "neither read a file: {:?}", seen.service);
}

#[tokio::test]
async fn a_path_outside_the_account_s_own_ground_is_refused_saying_nothing_of_the_file() {
  for (name, paths) in [("closed", Paths::Closed), ("unstated", Paths::Unstated)] {
    let (asked, root) = stand_ins_as(name, Turn::Own, paths).await;

    // A path standing on the machine and one standing nowhere answer the same words, before the service is
    // asked, so nothing of the machine is learned from the refusal.
    for where_to in [machine_path(&root), root.join("nowhere.bin")] {
      let why = refusal_text(
        &answer(&call(
          &root,
          "drive_read",
          "u61",
          json!({ "placeName": "drive", "entryPath": "plan.md", "saveTo": where_to }),
        ))
        .await,
      );

      assert_eq!(why, format!("{} could not be written: {OUTSIDE}", where_to.display()), "{name}");
    }

    assert_eq!(
      std::fs::read(machine_path(&root)).expect("the file of the machine stands"),
      b"what stands here",
      "{name}: nothing outside the ground is written"
    );

    // The person's own reading, which needs no path, still stands open to them.
    let text = held_object(
      &answer(&call(
        &root,
        "drive_read",
        "u61",
        json!({ "placeName": "drive", "entryPath": "plan.md" }),
      ))
      .await,
    );

    assert_eq!(text["text"], json!(OTHER_PLAN), "{name}: an ordinary person reads their own file");

    let seen = record(&asked);

    assert_eq!(seen.service.len(), 1, "{name}: the refused calls sent nothing: {:?}", seen.service);
    assert_eq!(seen.acting.len(), 3, "{name}: each call asked the receiver");
  }
}

#[tokio::test]
async fn an_ordinary_person_writes_a_file_down_within_their_own_ground_and_no_link_leads_out() {
  let (asked, root) = stand_ins("own-ground", Turn::Own).await;
  let ground = grounds_of(&root).join(SECOND);
  let into = ground.join("plan.md");
  let file = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u61",
      json!({ "placeName": "drive", "entryPath": "plan.md", "saveTo": into }),
    ))
    .await,
  );

  assert_eq!(
    std::fs::read(&into).expect("the file stands in the person's own ground"),
    OTHER_PLAN.as_bytes()
  );
  assert_eq!(file["savedTo"], json!(into.to_string_lossy()), "the answer names where it went");
  assert!(
    std::fs::read_dir(&ground).expect("the ground reads").all(|entry| !entry
      .expect("an entry reads")
      .file_name()
      .to_string_lossy()
      .ends_with(".bmo-part")),
    "no part is left behind"
  );

  // A link laid in the ground toward a folder outside it leads nowhere: nothing is written where it points.
  std::os::unix::fs::symlink(root.join("machine"), ground.join("away")).expect("a link out is laid");

  let through = ground.join("away").join("standing.bin");
  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u61",
      json!({ "placeName": "drive", "entryPath": "plan.md", "saveTo": through }),
    ))
    .await,
  );

  assert_eq!(why, format!("{} could not be written: {OUTSIDE}", through.display()));
  assert_eq!(
    std::fs::read(machine_path(&root)).expect("the file of the machine stands"),
    b"what stands here",
    "what the link points at is untouched"
  );

  let seen = record(&asked);

  assert_eq!(seen.service.len(), 1, "the refused call sent nothing: {:?}", seen.service);
}

// --------------------------------------------------------------------- two people, over the service's own routes

/// The scratch service, its store and its spaces, with `FIRST` reaching this machine's node: the data root the
/// tool reads, beside it.
async fn scratch_service(name: &str) -> (PathBuf, DriveClient, DriveClient) {
  let folder = scratch(name);

  std::fs::create_dir_all(folder.join("service")).expect("the service's folder is made");

  let address = served(&folder.join("service"), FIRST).await;
  let root = data_root(
    &format!("{name}-root"),
    &on_port(receiver_of(
      Arc::new(Mutex::new(Asked::default())),
      Turn::Own,
      Paths::Open,
      grounds_of(&folder),
    ))
    .await,
    &address,
  );

  (root, client_at(&address, FIRST), client_at(&address, SECOND))
}

fn client_at(address: &str, owner: &str) -> DriveClient {
  DriveClient::new(address, TOKEN).with_owner(owner)
}

/// What one owner's drive holds, in its order.
async fn paths(client: &DriveClient) -> Vec<String> {
  let page = client
    .entries("drive", &bmo_drive::wire::EntriesQuery::default())
    .await
    .expect("the folder lists");

  page.items.iter().map(|entry| entry.path.clone()).collect()
}

/// Shares one entry of the first's drive with the second, answering the share's number.
async fn shared_with_second(first: &DriveClient, path: &str) -> i64 {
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

#[tokio::test]
async fn what_another_person_shares_is_listed_and_read_as_the_files_screen_shows_it() {
  let (root, first, _second) = scratch_service("shared").await;

  first
    .create_folder(
      "drive",
      &FolderRequest {
        path: "deck".to_owned(),
        conflict: None,
      },
    )
    .await
    .expect("the first makes a folder");
  first
    .write_content("drive", "deck/slides.pptx", &WriteQuery::default(), PLAN.as_bytes().to_vec())
    .await
    .expect("the first writes inside it");
  first
    .write_content("drive", "sheet.xlsx", &WriteQuery::default(), OTHER_PLAN.as_bytes().to_vec())
    .await
    .expect("the first writes a file");

  let folder = shared_with_second(&first, "deck").await;
  let file = shared_with_second(&first, "sheet.xlsx").await;

  // The second's places name each shared entry by the place name the other entries open it by.
  let places = answer(&call(&root, "drive_places", "u61", json!({}))).await;
  let listed = held_object(&places);

  assert_eq!(
    listed["shared"]
      .as_array()
      .expect("what is shared")
      .iter()
      .map(|shared| shared["id"].clone())
      .collect::<Vec<_>>(),
    [json!(file), json!(folder)],
    "both shares stand beside the person's own places, the newest first as the route answers them: {listed}"
  );

  let read = lines(&places);

  assert!(
    read.contains(&format!("shared:{folder}  shared folder  deck  shared by owner {FIRST}")),
    "a shared folder as a line: {read}"
  );
  assert!(
    read.contains(&format!("shared:{file}  shared file  sheet.xlsx")),
    "a shared file as a line: {read}"
  );

  // A shared folder lists and reads under its own place name; a shared file reads at the empty path.
  let entries = lines(
    &answer(&call(&root, "drive_entries", "u61", json!({ "placeName": format!("shared:{folder}") }))).await,
  );

  assert!(entries.contains("slides.pptx  file"), "the shared folder's entries: {entries}");

  let inside = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u61",
      json!({ "placeName": format!("shared:{folder}"), "entryPath": "slides.pptx" }),
    ))
    .await,
  );

  assert_eq!(inside["text"], json!(PLAN), "a file inside the shared folder: {inside}");

  let whole = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u61",
      json!({ "placeName": format!("shared:{file}"), "entryPath": "" }),
    ))
    .await,
  );

  assert_eq!(whole["text"], json!(OTHER_PLAN), "the shared file itself: {whole}");
}

#[tokio::test]
async fn two_people_of_one_scratch_service_are_answered_their_own_spaces_alone() {
  let (root, first, second) = scratch_service("people").await;

  first
    .write_content("drive", "plan.md", &WriteQuery::default(), PLAN.as_bytes().to_vec())
    .await
    .expect("the first writes their own file");
  first
    .create_folder(
      "drive",
      &FolderRequest {
        path: "notes".to_owned(),
        conflict: None,
      },
    )
    .await
    .expect("the first makes a folder");
  first
    .write_content("drive", "notes/only-mine.md", &WriteQuery::default(), b"mine".to_vec())
    .await
    .expect("the first writes inside it");
  second
    .write_content("drive", "plan.md", &WriteQuery::default(), OTHER_PLAN.as_bytes().to_vec())
    .await
    .expect("the second writes a file of the same name");

  assert_eq!(paths(&first).await, ["notes", "plan.md"], "what the first holds");
  assert_eq!(paths(&second).await, ["plan.md"], "what the second holds");

  // The same path read by each answers that one's own file, and nothing of the other's.
  let mine = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "plan.md" }),
    ))
    .await,
  );

  assert_eq!(mine["text"], json!(PLAN), "the first reads their own");

  let theirs = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u61",
      json!({ "placeName": "drive", "entryPath": "plan.md" }),
    ))
    .await,
  );

  assert_eq!(theirs["text"], json!(OTHER_PLAN), "the second reads their own, at the same path");

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u61",
      json!({ "placeName": "drive", "entryPath": "notes/only-mine.md" }),
    ))
    .await,
  );

  assert!(
    why.contains("the drive service answered 404 not-found"),
    "a name standing in another owner's space is answered as it does not stand: {why}"
  );

  // A person whose drive holds nothing is answered an empty folder, not a failure.
  let nothing = answer(&call(&root, "drive_entries", "u62", json!({ "placeName": "drive" }))).await;

  assert!(
    lines(&nothing).starts_with("0 of 0 entries of drive (top)"),
    "an empty space is answered empty, not refused: {}",
    lines(&nothing)
  );
  assert_eq!(held_object(&nothing)["items"], json!([]), "and the object says so too");

  // A folder of the machine branch answers an ordinary person the route's own refusal.
  let why = refusal_text(
    &answer(&call(&root, "drive_entries", "u61", json!({ "placeName": "volume:/data" }))).await,
  );

  assert!(why.contains("the drive service answered 403 forbidden"), "{why}");

  // And the account reaching this machine's node has this machine's places beside its drive.
  let places = held_object(&answer(&call(&root, "drive_places", "u60", json!({}))).await);
  let kinds = places["items"]
    .as_array()
    .expect("a page")
    .iter()
    .map(|place| place["kind"].as_str().expect("a place names its kind").to_owned())
    .collect::<Vec<_>>();

  assert_eq!(kinds.first().map(String::as_str), Some("drive"), "their own drive stands first");
  assert!(
    kinds.iter().skip(1).all(|kind| kind == "volume" || kind == "store"),
    "beside this machine's places: {kinds:?}"
  );
  assert_eq!(
    held_object(&answer(&call(&root, "drive_places", "u61", json!({}))).await)["items"]
      .as_array()
      .expect("a page")
      .len(),
    1,
    "and an ordinary person holds one place alone"
  );
}

#[tokio::test]
async fn a_real_file_is_written_down_and_a_real_text_is_answered() {
  let (root, first, _second) = scratch_service("read").await;

  first
    .write_content("drive", "photo.png", &WriteQuery::default(), NOT_TEXT.to_vec())
    .await
    .expect("a file that is no text is written");
  first
    .write_content("drive", "plan.md", &WriteQuery::default(), PLAN.as_bytes().to_vec())
    .await
    .expect("a text is written");

  let into = machine_path(&root);
  let file = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "photo.png", "saveTo": into }),
    ))
    .await,
  );

  assert_eq!(
    std::fs::read(&into).expect("the file stands"),
    NOT_TEXT,
    "byte for byte, the bytes the route answered"
  );
  assert_eq!(file["savedBytes"], json!(NOT_TEXT.len()));
  assert_eq!(file["truncated"], json!(false));

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "photo.png" }),
    ))
    .await,
  );

  assert!(why.contains("is not text"), "{why}");

  // The text of a file that stands in the real space is answered here, whole.
  let text = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "plan.md" }),
    ))
    .await,
  );

  assert_eq!(text["text"], json!(PLAN), "the bytes the service keeps, as its text");
  assert_eq!(text["byteCount"], json!(PLAN.len()));
  assert_eq!(text["truncated"], json!(false));
}

// -------------------------------------------------------------------------------------- what a change carries

#[tokio::test]
async fn each_writing_entry_carries_only_what_the_call_named() {
  let (asked, root) = stand_ins_as("changes", Turn::Own, Paths::Open).await;
  let calls = [
    (
      "drive_write",
      json!({ "placeName": "drive", "entryPath": "notes/plan.md", "readFrom": machine_path(&root) }),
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
  ];

  for (name, arguments) in calls {
    let result = answer(&call(&root, name, "u60", arguments)).await;

    assert_eq!(result["isError"], json!(false), "{name}: {result}");
  }

  let seen = record(&asked);
  let lines = seen.service.iter().map(|call| call.line.clone()).collect::<Vec<_>>().join("\n");

  assert!(
    lines.contains("PUT /places/drive/entries/notes%2Fplan.md/content"),
    "a file goes by PUT to its content: {lines}"
  );
  assert!(lines.contains("POST /places/drive/folders"), "a folder is posted: {lines}");
  assert!(
    lines.contains("PATCH /places/drive/entries/notes%2Fplan.md"),
    "a move is a patch of the entry: {lines}"
  );
  assert!(lines.contains("POST /places/drive/copies"), "a copy is posted: {lines}");
  assert!(
    lines.contains("DELETE /places/drive/entries/notes%2Fweek.md"),
    "a deletion names the entry: {lines}"
  );
  assert!(lines.contains("POST /shares"), "a link is posted: {lines}");

  let bodies = seen
    .service
    .iter()
    .map(|call| String::from_utf8_lossy(&call.body).into_owned())
    .collect::<Vec<_>>();

  assert_eq!(bodies[0], "what stands here", "a written file carries its bytes, and nothing else");
  assert_eq!(json_body(bodies[1].as_bytes()), json!({ "path": "notes", "conflict": "rename" }));
  assert_eq!(
    json_body(bodies[2].as_bytes()),
    json!({ "path": "notes/week.md", "conflict": "replace" }),
    "a move names where the entry goes"
  );
  assert_eq!(
    json_body(bodies[3].as_bytes()),
    json!({ "paths": ["notes/plan.md"], "to": "archive", "toPlaceName": "garage", "conflict": "skip" }),
    "a copy names its entries, its folder and its place"
  );
  assert_eq!(bodies[4], "", "a deletion carries no body");
  assert_eq!(
    json_body(bodies[5].as_bytes()),
    json!({ "placeName": "drive", "path": "notes/plan.md", "expiresAt": 1_796_000_000_000_i64, "actorName": "tester" })
  );

  // A change answers where the thing now stands, and never what it holds.
  let written = &seen.service[0];

  assert_eq!(written.owner, FIRST, "the change was made as the person's own key");
  assert!(
    !bodies.iter().any(|body| body.contains(OTHER_PLAN)),
    "no file's words were read out of another person's space"
  );
}

#[tokio::test]
async fn a_change_answers_where_the_entry_now_stands() {
  let (_asked, root) = stand_ins_as("answers", Turn::Own, Paths::Open).await;

  let folder = held_object(
    &answer(&call(&root, "drive_folder", "u60", json!({ "placeName": "drive", "path": "notes" }))).await,
  );

  assert_eq!(folder["path"], json!("notes"), "the folder as the route answered it");
  assert_eq!(folder["kind"], json!("folder"));
  assert_eq!(folder["byteCount"], Value::Null, "a folder holds no length");

  let moved = lines(
    &answer(&call(
      &root,
      "drive_move",
      "u60",
      json!({ "placeName": "drive", "entryPath": "notes/plan.md", "path": "notes/week.md" }),
    ))
    .await,
  );

  assert!(
    moved.starts_with("moved: notes/week.md  file  21 bytes"),
    "where it stands now: {moved}"
  );

  let copied = lines(
    &answer(&call(
      &root,
      "drive_copy",
      "u60",
      json!({ "placeName": "drive", "paths": ["notes/week.md"], "to": "archive" }),
    ))
    .await,
  );

  assert!(copied.starts_with("1 of 1 entries copied into drive archive"), "what arrived: {copied}");

  let deleted = lines(
    &answer(&call(
      &root,
      "drive_delete",
      "u60",
      json!({ "placeName": "drive", "entryPath": "notes/week.md" }),
    ))
    .await,
  );

  assert!(
    deleted.starts_with("drive:notes/week.md is deleted."),
    "the lines say what is gone: {deleted}"
  );
  assert!(deleted.contains("no undo"), "and that nothing can be taken back: {deleted}");
  assert_eq!(
    held_object(
      &answer(&call(
        &root,
        "drive_delete",
        "u60",
        json!({ "placeName": "drive", "entryPath": "notes/week.md" })
      ))
      .await,
    ),
    Value::Null,
    "the route answers no object, so the entry answers none"
  );

  let shared = held_object(
    &answer(&call(
      &root,
      "drive_share",
      "u60",
      json!({ "placeName": "drive", "path": "notes/plan.md" }),
    ))
    .await,
  );

  assert_eq!(shared["path"], json!("notes/plan.md"), "the link as the route answered it");
  assert_eq!(shared["url"], json!("http://localhost:3000/files/share/t-60"));
  assert_eq!(shared["expiresAt"], Value::Null, "a link with no end says so by holding nothing");
  let told = lines(
    &answer(&call(
      &root,
      "drive_share",
      "u60",
      json!({ "placeName": "drive", "path": "notes/plan.md" }),
    ))
    .await,
  );

  assert!(
    told.contains("Anyone holding that address opens it without signing in"),
    "whom it opens to is said: {told}"
  );
}

#[tokio::test]
async fn a_file_is_written_from_a_path_on_this_machine() {
  let (asked, root) = stand_ins_as("write-here", Turn::Own, Paths::Open).await;
  let file = held_object(
    &answer(&call(&root, "drive_write", "u60", json!({ "placeName": "drive", "entryPath": "notes/plan.md", "readFrom": machine_path(&root), "conflict": "rename" }))).await,
  );

  assert_eq!(file["byteCount"], json!(16), "the route answered the length of the bytes it took");
  assert!(
    file["path"].as_str().expect("an entry names its path").contains("plan.md"),
    "the entry the route answered: {}",
    file["path"]
  );

  let seen = record(&asked);

  assert_eq!(seen.service[0].body, b"what stands here", "the bytes of the file, as they stood");
  assert!(
    seen.service[0].line.contains("conflict=rename"),
    "the settling the call asked for: {}",
    seen.service[0].line
  );
}

#[tokio::test]
async fn a_write_refuses_a_relative_path_a_folder_and_a_file_past_one_call() {
  let (asked, root) = stand_ins_as("write-refusals", Turn::Own, Paths::Open).await;

  std::fs::create_dir_all(root.join("machine").join("afolder")).expect("a folder stands to be named");

  let big = root.join("machine").join("big.bin");

  std::fs::File::create(&big)
    .expect("a large file is made")
    .set_len(WRITE_MOST + 1)
    .expect("and holds its length");

  for (where_from, says) in [
    ("machine/standing.bin", "must name a file from its root"),
    ("nowhere.bin", "must name a file from its root"),
  ] {
    let why = refusal_text(
      &answer(&call(
        &root,
        "drive_write",
        "u60",
        json!({ "placeName": "drive", "entryPath": "a.md", "readFrom": where_from }),
      ))
      .await,
    );

    assert!(why.contains(says), "{where_from}: {why}");
  }

  let absent = root.join("nowhere.bin");
  let folder = root.join("machine").join("afolder");

  for (where_from, says) in [
    (absent.clone(), "there is no file to write at"),
    (folder.clone(), "is not a file that can be written"),
    (big.clone(), "past what one call writes"),
  ] {
    let why = refusal_text(
      &answer(&call(
        &root,
        "drive_write",
        "u60",
        json!({ "placeName": "drive", "entryPath": "a.md", "readFrom": where_from }),
      ))
      .await,
    );

    assert!(why.contains(says), "{says}: {why}");
  }

  let seen = record(&asked);

  assert_eq!(seen.acting.len(), 5, "each call judged the person first");
  assert!(seen.service.is_empty(), "no refusal sent a change: {:?}", seen.service);
}

#[tokio::test]
async fn a_write_reads_its_file_within_the_account_s_own_ground_alone() {
  for (name, paths) in [("write-closed", Paths::Closed), ("write-unstated", Paths::Unstated)] {
    let (asked, root) = stand_ins_as(name, Turn::Own, paths).await;

    // A file standing on the machine and one standing nowhere answer the same words, and nothing is sent.
    for read_from in [machine_path(&root), root.join("nowhere.bin")] {
      let why = refusal_text(
        &answer(&call(
          &root,
          "drive_write",
          "u61",
          json!({ "placeName": "drive", "entryPath": "a.md", "readFrom": read_from }),
        ))
        .await,
      );

      assert_eq!(why, format!("{} could not be read: {OUTSIDE}", read_from.display()), "{name}");
    }

    let seen = record(&asked);

    assert_eq!(seen.acting.len(), 2, "{name}: each call asked the receiver");
    assert!(seen.service.is_empty(), "{name}: a refused path sent nothing: {:?}", seen.service);
  }

  // A file of the person's own ground goes into their place, carried as their own.
  let (asked, root) = stand_ins("write-own", Turn::Own).await;
  let file = held_object(
    &answer(&call(
      &root,
      "drive_write",
      "u61",
      json!({ "placeName": "drive", "entryPath": "own.md", "readFrom": own_file(&root) }),
    ))
    .await,
  );

  assert!(file["path"].as_str().expect("an entry names its path").contains("own.md"), "{file}");

  let seen = record(&asked);

  assert_eq!(seen.service.len(), 1, "one call of the route wrote the file");
  assert_eq!(seen.service[0].body, OWN.as_bytes(), "the bytes of the person's own file");
  assert_eq!(seen.service[0].owner, SECOND, "carried as that person's own");
}

#[tokio::test]
async fn a_download_that_broke_off_leaves_the_standing_file_alone() {
  let (_asked, root) = stand_ins_as("broken", Turn::Own, Paths::Open).await;
  let into = machine_path(&root);

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "broken.bin", "saveTo": into }),
    ))
    .await,
  );

  assert!(why.contains("could not be written"), "{why}");
  assert_eq!(
    std::fs::read(&into).expect("the file still stands"),
    b"what stands here",
    "what stood there before the broken reading stands still"
  );

  let parts = std::fs::read_dir(into.parent().expect("the folder the file stands in"))
    .expect("the folder reads")
    .filter_map(|entry| entry.ok().map(|entry| entry.file_name().to_string_lossy().into_owned()))
    .filter(|name| name.contains("bmo-part"))
    .collect::<Vec<_>>();

  assert!(parts.is_empty(), "the part a broken reading wrote is taken away: {parts:?}");
}

// ------------------------------------------------------------------- one person's own place, over the real routes

#[tokio::test]
async fn one_person_makes_writes_moves_copies_shares_and_deletes_their_own_files() {
  let (root, first, second) = scratch_service("writing").await;

  // The file the person has their supervisor write into their drive.
  let from = machine_path(&root);

  std::fs::write(&from, PLAN.as_bytes()).expect("a file stands to be written");

  let made = held_object(
    &asked(&root, "drive_folder", "u60", json!({ "placeName": "drive", "path": "notes" })).await,
  );

  assert_eq!(made["kind"], json!("folder"), "the folder as the service answered it");
  assert_eq!(made["path"], json!("notes"));

  let wrote = held_object(
    &asked(
      &root,
      "drive_write",
      "u60",
      json!({ "placeName": "drive", "entryPath": "notes/plan.md", "readFrom": from }),
    )
    .await,
  );

  assert_eq!(wrote["byteCount"], json!(PLAN.len()), "the service kept what the file held");

  let opened = first
    .content("drive", "notes/plan.md", &bmo_drive::wire::ContentQuery::default(), None)
    .await
    .expect("the written file reads back");

  assert_eq!(opened.bytes().await.expect("its bytes"), PLAN.as_bytes());

  let moved = held_object(
    &asked(
      &root,
      "drive_move",
      "u60",
      json!({ "placeName": "drive", "entryPath": "notes/plan.md", "path": "notes/week.md" }),
    )
    .await,
  );

  assert_eq!(moved["path"], json!("notes/week.md"), "the entry stands where it was moved to");

  // The folder the entries arrive in stands first: a copy does not make one.
  held_object(
    &asked(&root, "drive_folder", "u60", json!({ "placeName": "drive", "path": "archive" })).await,
  );

  let copied = held_object(
    &asked(
      &root,
      "drive_copy",
      "u60",
      json!({ "placeName": "drive", "paths": ["notes/week.md"], "to": "archive" }),
    )
    .await,
  );

  assert_eq!(copied["items"].as_array().expect("what arrived").len(), 1, "one entry arrived");

  let shared = held_object(
    &asked(&root, "drive_share", "u60", json!({ "placeName": "drive", "path": "notes/week.md" })).await,
  );

  assert!(
    shared["url"]
      .as_str()
      .expect("a link address")
      .ends_with(&format!("/{}", shared["token"].as_str().expect("its own token"))),
    "the link's address holds its token: {shared}"
  );
  assert_eq!(
    first
      .shares(&bmo_drive::wire::SharesQuery::default())
      .await
      .expect("the person's links")
      .items
      .len(),
    1,
    "the standing link is the person's own"
  );

  let deleted = lines(
    &asked(
      &root,
      "drive_delete",
      "u60",
      json!({ "placeName": "drive", "entryPath": "notes/week.md" }),
    )
    .await,
  );

  assert!(deleted.contains("is deleted"), "the lines say it is gone: {deleted}");

  let stood = paths(&first).await;

  assert!(stood.iter().any(|path| path == "archive"), "what was copied stands: {stood:?}");

  let gone = first
    .entry("drive", "notes/week.md")
    .await
    .expect_err("the deleted entry answers nothing");

  assert_eq!(gone.code(), Some("not-found"), "nothing of it is kept");

  // Another person's write from a file outside their own ground is refused outright, and their own space stays
  // empty.
  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_write",
      "u61",
      json!({ "placeName": "drive", "entryPath": "a.md", "readFrom": from }),
    ))
    .await,
  );

  assert!(why.ends_with(OUTSIDE), "the ground's one refusal: {why}");
  assert!(paths(&second).await.is_empty(), "and nothing of theirs was written");
}

// ----------------------------------------------------------------------------------------- the tool as it is set up

#[tokio::test]
async fn a_call_for_an_entry_this_tool_does_not_answer_says_so() {
  let (_asked, root) = stand_ins("unknown", Turn::Own).await;
  let mut handed = json!({ "holderName": "u60" });

  handed["variables"] = json!({ "BMO_DATA_DIR": root.to_string_lossy() });

  let result = answer(
    &json!({ "protocol": 1, "kind": "call", "entry": "bmo/not_here", "session": handed }).to_string(),
  )
  .await;

  assert_eq!(result["isError"], json!(true));
  assert_eq!(
    result["content"][0]["text"],
    json!("ERROR: no entry of this tool is named bmo/not_here"),
    "a name the tool answers nothing under is the tool's own failure, not the caller's"
  );

  // A call of another kind, or of another protocol, answers the same way.
  for wrong in [
    json!({ "protocol": 2, "kind": "call", "entry": "bmo/drive_places", "session": handed }),
    json!({ "protocol": 1, "kind": "describe", "entry": "bmo/drive_places", "session": handed }),
  ] {
    let result = answer(&wrong.to_string()).await;

    assert!(
      result["content"][0]["text"]
        .as_str()
        .expect("a sentence")
        .starts_with("ERROR: this tool answers a protocol 1 call"),
      "{wrong}"
    );
  }
}

#[tokio::test]
async fn a_call_handed_no_data_root_says_the_tool_is_not_set_up() {
  let result = answer(
    &json!({
      "protocol": 1, "kind": "call", "entry": "bmo/drive_places",
      "session": { "holderName": "u60", "variables": {} },
    })
    .to_string(),
  )
  .await;

  assert_eq!(result["isError"], json!(true));
  assert!(
    result["content"][0]["text"]
      .as_str()
      .expect("a sentence")
      .contains("names no data root"),
    "the tool's own failure is named as such: {}",
    result["content"][0]["text"]
  );
}

#[test]
fn only_the_entries_answered_are_held_by_their_full_names() {
  for entry in entries() {
    assert!(held(&full_name(entry.name())).is_some(), "{} answers its own name", entry.name());
  }

  assert!(held("bmo/not_here").is_none(), "a name the tool answers nothing under");
  assert!(held("drive_places").is_none(), "a name without its namespace answers nothing");
}

#[test]
fn every_entry_the_manifest_declares_is_answered_and_its_schemas_stand_beside_it() {
  let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools").join(bmo_drive::tool::TOOL);
  let kept =
    |file: &str| std::fs::read_to_string(folder.join(file)).unwrap_or_else(|why| panic!("{file}: {why}"));
  let manifest: toml::Value = toml::from_str(&kept("tool.toml")).expect("the manifest reads");
  let tool = manifest["tool"].as_table().expect("the manifest names its tool");

  assert_eq!(tool["name"].as_str(), Some(bmo_drive::tool::TOOL), "the tool is named for its folder");
  assert_eq!(tool["protocol"].as_integer(), Some(1), "the host's call protocol");

  let declared = manifest["entry"].as_array().expect("the manifest declares its entries");

  assert!(entry_faults().is_empty(), "no entry is registered twice");
  assert_eq!(
    sorted(
      declared
        .iter()
        .map(|entry| entry["name"].as_str().expect("an entry names itself").to_owned())
    ),
    sorted(entries().map(|entry| entry.name().to_owned())),
    "the manifest declares every entry the executable answers, and no other"
  );

  for declared in declared {
    let name = declared["name"].as_str().expect("an entry names itself");
    let entry = held(&full_name(name)).unwrap_or_else(|| panic!("{name}: declared and answering nothing"));

    assert_eq!(
      declared["namespace"].as_str(),
      Some(bmo_drive::tool::NAMESPACE),
      "{name}: its namespace"
    );
    assert!(
      declared["capabilities"].as_array().is_some_and(|held| held.len() == 1),
      "{name}: a supervisor's record holds the one capability it asks"
    );
    assert!(
      declared["description"].as_str().is_some_and(|line| !line.is_empty()),
      "{name} says what it does"
    );

    let hint = |key: &str| {
      declared
        .get("hints")
        .and_then(toml::Value::as_table)
        .and_then(|hints| hints.get(key))
        .and_then(toml::Value::as_bool)
    };

    assert_eq!(
      hint("read_only").unwrap_or(false),
      READING.contains(&name),
      "{name}: a reading entry marks `read_only` for `call`, a changing one leaves it out for `act`"
    );
    assert_eq!(
      hint("destructive").unwrap_or(false),
      ENDING.contains(&name),
      "{name}: only ending an entry for good, or handing it out under a link, carries the destructive hint"
    );
    assert_eq!(
      hint("open_world"),
      Some(true),
      "{name}: a place may stand on a node or in an object store, off this machine"
    );

    let schemas = entry.schemas();
    let input = declared["input"].as_str().expect("an entry names its input schema");

    assert_eq!(
      kept(input),
      schemas.input,
      "cargo run --example tool_schemas writes {name}'s input again"
    );
    assert!(
      schemas.input.contains("\"additionalProperties\": false"),
      "{name}: an argument the entry does not name is refused, so none can name a person"
    );

    match (declared.get("output").and_then(toml::Value::as_str), schemas.output) {
      (Some(file), Some(written)) => assert_eq!(kept(file), written, "{name}'s output schema"),
      (None, None) => {}
      (Some(file), None) => panic!("{name}: the manifest names {file}, the entry answers no object"),
      (None, Some(_)) => panic!("{name}: the entry answers an object the manifest does not name"),
    }

    let manual = declared["manual"].as_str().expect("an entry names its manual");

    assert!(!manual.contains(".."), "{manual}: a manual stands inside the tool's folder");
    assert!(folder.join(manual).is_file(), "{name}: the manual it names stands beside the manifest");
    assert!(
      kept("manual.md").contains(&format!("`{name}`")),
      "{name}: the manual says what the entry takes and answers"
    );
  }
}
