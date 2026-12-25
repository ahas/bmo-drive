//! What the tests share: a scratch folder, the service's settings and the service stood on a loopback port, its
//! client and a refused call's words; and the account service as the tests of keys stand it in, the relations
//! written, the units' keys and what each declared, answering `POST /callers/check` from them.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use bmo_drive::client::{ClientFailure, DriveClient};
use bmo_drive::http::{Standing, router};
use bmo_drive::settings::Settings;
use bmo_drive::store::Store;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::standins::{Tuple, WEB_TOKEN, holds, serve_standin};

pub(crate) const TOKEN: &str = "drive-token";
pub(crate) const CONSOLE_TOKEN: &str = "drive-console-token";

pub(crate) const KEY_OWN: &str = "key-drive";
pub(crate) const KEY_WEB: &str = "key-web";
pub(crate) const KEY_AGENCY: &str = "key-agency";
pub(crate) const KEY_TESTBED: &str = "key-testbed";
/// A unit the account service knows and the drive's design names in no line.
pub(crate) const KEY_OTHER: &str = "key-other";

/// A key the account service does not know.
pub(crate) const KEY_UNKNOWN: &str = "key-unknown";

/// What the stand-in holds and was asked.
#[derive(Default)]
pub(crate) struct Accounts {
  pub written: BTreeSet<Tuple>,
  /// The end each written relation was given, in epoch milliseconds.
  pub ends: BTreeMap<Tuple, i64>,
  /// The keys known, each the namespace of the unit it belongs to.
  pub keys: BTreeMap<String, String>,
  /// What units declared: each the namespace of the key it was made under, and its lines.
  pub declared: Vec<(String, Vec<Value>)>,
  /// The statuses the next declarations are answered with, in order, before one is taken.
  pub declare_answers: VecDeque<u16>,
  pub declare_calls: usize,
  /// Every request's method and path, and the `Caller-Key` it carried.
  pub seen: Vec<(String, Option<String>)>,
  /// Whether a request carrying `Caller-Key` is refused, as a service that does not take the key does.
  pub refuses_keys: bool,
  /// Whether every caller check fails.
  pub callers_fail: bool,
}

impl Accounts {
  /// Lays the drive's own declaration down as the account service holds it, as a start would have declared it.
  pub(crate) fn take_design(&mut self) {
    let lines = bmo_drive::declared::lines()
      .expect("relations.toml reads")
      .into_iter()
      .map(|line| json!({ "subject": line.subject, "relation": line.relation, "object": line.object }))
      .collect();

    self.declared.push(("drive".to_owned(), lines));
  }

  /// Whether a declared line or a written relation gives `subject` `relation` on `object`, or on its whole kind.
  fn gives(&self, subject: &str, relation: &str, object: &str) -> bool {
    let kind = object.split_once(':').map(|(kind, _)| format!("{kind}:*")).unwrap_or_default();
    let mut held = self.written.clone();

    for (_, lines) in &self.declared {
      for line in lines {
        let text = |name: &str| line[name].as_str().unwrap_or_default();

        held.insert(Tuple::of(text("subject"), text("relation"), text("object")));
      }
    }

    let every = subject.starts_with("service:").then_some("service:*");

    [object, &kind].iter().any(|on| {
      relation == "act_for" && held.contains(&Tuple::of(subject, relation, on))
        || [Some(subject), every]
          .into_iter()
          .flatten()
          .any(|who| holds(&held, &Tuple::of(who, relation, on)))
    })
  }

  fn caller(
    &self,
    key: &str,
    relation: &str,
    object: &str,
    person: Option<&str>,
  ) -> (Option<String>, bool) {
    let Some(namespace) = self.keys.get(key) else { return (None, false) };
    let unit = format!("service:{namespace}");
    let own = object.split_once('/').map_or("", |(own, _)| own);
    // As the account service answers: with a person, the unit's own line on the object is not read.
    let held = match person {
      None => self.gives(&unit, relation, object),
      Some(person) => {
        self.gives(&unit, "act_for", &format!("{own}/user:*"))
          && (self.gives(person, relation, object) || self.gives("user:*", relation, object))
      }
    };

    (Some(namespace.clone()), held)
  }
}

pub(crate) type Stood = Arc<Mutex<Accounts>>;

fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
  headers.get(name).and_then(|value| value.to_str().ok())
}

fn refused(status: StatusCode) -> Response {
  (status, Json(json!({ "code": "refused", "error": "refused" }))).into_response()
}

/// Records the request and answers the refusal it meets before its route, if any: no server token, or a key at a
/// stand-in that refuses keys.
fn barred(accounts: &mut Accounts, line: &str, headers: &HeaderMap) -> Option<Response> {
  let key = text(headers, "caller-key").map(str::to_owned);

  accounts.seen.push((line.to_owned(), key.clone()));

  if text(headers, header::AUTHORIZATION.as_str()) != Some(&format!("Bearer {WEB_TOKEN}")) {
    return Some(refused(StatusCode::UNAUTHORIZED));
  }

  (key.is_some() && accounts.refuses_keys).then(|| refused(StatusCode::FORBIDDEN))
}

async fn checks(State(stood): State<Stood>, headers: HeaderMap, Json(body): Json<Value>) -> Response {
  let mut accounts = stood.lock().expect("the stand-in opens");

  if let Some(refusal) = barred(&mut accounts, "POST /relations/checks", &headers) {
    return refusal;
  }

  let asked: Vec<Tuple> = serde_json::from_value(body["checks"].clone()).expect("checks read");
  let allowed: Vec<bool> = asked.iter().map(|one| holds(&accounts.written, one)).collect();

  Json(json!({ "allowed": allowed })).into_response()
}

async fn write(State(stood): State<Stood>, headers: HeaderMap, Json(body): Json<Value>) -> Response {
  let mut accounts = stood.lock().expect("the stand-in opens");

  if let Some(refusal) = barred(&mut accounts, "PUT /relations", &headers) {
    return refusal;
  }

  let tuple: Tuple = serde_json::from_value(body.clone()).expect("the relation reads");

  if let Some(end) = body["expiresAt"].as_i64() {
    accounts.ends.insert(tuple.clone(), end);
  }
  accounts.written.insert(tuple);

  StatusCode::NO_CONTENT.into_response()
}

async fn remove(State(stood): State<Stood>, headers: HeaderMap, Json(tuple): Json<Tuple>) -> Response {
  let mut accounts = stood.lock().expect("the stand-in opens");

  if let Some(refusal) = barred(&mut accounts, "DELETE /relations", &headers) {
    return refusal;
  }

  accounts.ends.remove(&tuple);
  accounts.written.remove(&tuple);

  StatusCode::NO_CONTENT.into_response()
}

async fn callers_check(
  State(stood): State<Stood>,
  headers: HeaderMap,
  Json(body): Json<Value>,
) -> Response {
  let mut accounts = stood.lock().expect("the stand-in opens");

  if let Some(refusal) = barred(&mut accounts, "POST /callers/check", &headers) {
    return refusal;
  }
  if accounts.callers_fail {
    return refused(StatusCode::INTERNAL_SERVER_ERROR);
  }

  let field = |name: &str| body[name].as_str().unwrap_or_default();
  let (caller, held) =
    accounts.caller(field("key"), field("relation"), field("object"), body["for"].as_str());

  Json(json!({ "caller": caller, "holds": held })).into_response()
}

async fn declared(State(stood): State<Stood>, headers: HeaderMap, Json(body): Json<Value>) -> Response {
  let mut accounts = stood.lock().expect("the stand-in opens");

  accounts.declare_calls += 1;

  if let Some(status) = accounts.declare_answers.pop_front() {
    return refused(StatusCode::from_u16(status).expect("a status"));
  }

  let Some(namespace) = text(&headers, "caller-key").and_then(|key| accounts.keys.get(key)).cloned() else {
    return refused(StatusCode::UNAUTHORIZED);
  };
  let lines = body["relations"].as_array().cloned().unwrap_or_default();

  accounts.declared.retain(|(held, _)| *held != namespace);
  accounts.declared.push((namespace, lines));

  StatusCode::OK.into_response()
}

/// The stand-in, knowing the tests' keys; its address and what it holds.
pub(crate) async fn stand_accounts() -> (String, Stood) {
  let stood = Stood::default();

  stood.lock().expect("the stand-in opens").keys = [
    (KEY_OWN, "drive"),
    (KEY_WEB, "web"),
    (KEY_AGENCY, "agency"),
    (KEY_TESTBED, "testbed"),
    (KEY_OTHER, "other"),
  ]
  .into_iter()
  .map(|(key, unit)| (key.to_owned(), unit.to_owned()))
  .collect();

  let app = Router::new()
    .route("/relations/checks", post(checks))
    .route("/relations", put(write).delete(remove))
    .route("/relations/designed", put(declared))
    .route("/callers/check", post(callers_check))
    .route("/attachments", get(attachments_of))
    .with_state(stood.clone());

  (serve_standin(app).await, stood)
}

/// Where one test's folder stands, on the disk the build stands on, made or not. The tests share one process,
/// so a name opens with its module's.
pub(crate) fn scratch_path(name: &str) -> PathBuf {
  Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{}-{name}", std::process::id()))
}

/// A folder of its own for one test, made empty.
pub(crate) fn scratch(name: &str) -> PathBuf {
  let folder = scratch_path(name);
  let _ = std::fs::remove_dir_all(&folder);
  std::fs::create_dir_all(&folder).expect("the scratch folder is made");

  folder
}

/// The drive's own key, kept in `folder`'s data root as the deployment's identity step leaves it.
pub(crate) fn keep_key(folder: &Path, key: &str) {
  let identity = folder.join("data/env/identity");

  std::fs::create_dir_all(&identity).expect("the identity folder is made");
  std::fs::write(identity.join("drive.token"), format!("{key}\n")).expect("the key is written");
}

/// What a test's service is stood with, beside what every one is.
pub(crate) struct Stand<'a> {
  /// The address of the machines slot's filler; the default fills nothing.
  pub node: &'a str,
  /// The account service's address; none is named where empty.
  pub accounts: &'a str,
  /// The spaces' root; the folder's own `spaces` where none.
  pub root: Option<&'a str>,
  /// The share links' address; the default settings' where none.
  pub share: Option<&'a str>,
  /// The office engine's road; the server's own where empty.
  pub office: &'a str,
}

impl Default for Stand<'_> {
  fn default() -> Self {
    Self {
      node: "http://[::1]:9",
      accounts: "",
      root: None,
      share: None,
      office: "",
    }
  }
}

/// The node stand-in each account stand-in lists as the filler of the machines slot, by the stand-in's address.
pub(crate) static MACHINE_FILLERS: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

/// `GET /attachments` of an account stand-in: the node stand-in a test named beside it.
pub(crate) async fn attachments_of(headers: HeaderMap) -> Json<Value> {
  let host = headers.get(header::HOST).and_then(|host| host.to_str().ok()).unwrap_or_default();
  let machines = MACHINE_FILLERS
    .lock()
    .expect("the fillers are read")
    .get(&format!("http://{host}"))
    .cloned();
  let attachments: Vec<Value> = machines
    .into_iter()
    .map(|address| {
      json!({ "service": "machines", "address": address, "name": { "en": "Machines" }, "icon": "i",
        "fills": [{ "slot": "agency/machines" }] })
    })
    .collect();

  Json(json!({ "attachments": attachments }))
}

/// The settings of a service with its data root, store, spaces and bundle folder under `folder`.
pub(crate) fn settings(folder: &Path, stand: Stand) -> Settings {
  let root = stand.root.map_or_else(|| folder.join("spaces").display().to_string(), str::to_owned);
  let share = stand
    .share
    .map(|address| format!("[share]\naddress = \"{address}\"\n"))
    .unwrap_or_default();
  if !stand.accounts.is_empty() && stand.node != Stand::default().node {
    MACHINE_FILLERS
      .lock()
      .expect("the fillers are written")
      .insert(stand.accounts.to_owned(), stand.node.to_owned());
  }
  // A service that reads a slot reads it under its own key.
  if stand.node != Stand::default().node && !folder.join("data/env/identity/drive.token").exists() {
    keep_key(folder, KEY_OWN);
  }
  let written = format!(
    r#"
[server]
listen = "127.0.0.1:0"
token = "{TOKEN}"
data_root = "{data}"

[store]
path = "{store}"

[accounts]
address = "{accounts}"
token = "{WEB_TOKEN}"

[console]
token = "{CONSOLE_TOKEN}"
folder = "{bundle}"

{share}
[office]
callback = "{office}"

[storage]
kind = "local"
root = "{root}"
backup = "A test's storage, kept nowhere."
"#,
    data = folder.join("data").display(),
    store = folder.join("drive.db").display(),
    accounts = stand.accounts,
    bundle = folder.join("dist").display(),
    office = stand.office,
  );
  std::fs::write(folder.join("settings.local.toml"), written).expect("the settings are written");

  Settings::read(folder, Some(Default::default())).expect("the settings are read")
}

/// A loopback port taken, and the address it answers at.
pub(crate) async fn listen() -> (TcpListener, String) {
  let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  (listener, address)
}

/// The service as `settings` stands it, answering on `listener`.
pub(crate) async fn serve_on(listener: TcpListener, settings: Settings) {
  let store = Store::open(&settings.store.path).await.expect("the store opens");
  let router = router(Standing::new(settings, store)).expect("the routes stand");

  tokio::spawn(async move { axum::serve(listener, router).await });
}

/// The service as `settings` stands it; its address.
pub(crate) async fn serve(settings: Settings) -> String {
  let (listener, address) = listen().await;

  serve_on(listener, settings).await;

  address
}

pub(crate) fn client(address: &str, owner: &str) -> DriveClient {
  DriveClient::new(address, TOKEN).with_owner(owner)
}

/// The status and the code a refused call answered.
pub(crate) fn status(failure: ClientFailure) -> (u16, String) {
  let code = failure.code().unwrap_or_default().to_owned();

  match failure {
    ClientFailure::Answered { status, .. } => (status, code),
    other => panic!("the service did not answer: {other}"),
  }
}
