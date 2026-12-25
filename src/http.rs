//! Routes, the calls they answer, their refusals, and the router the service stands them on
//! (`docs/api.md`, 「Conventions」).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{FromRequestParts, Query, RawPathParams, Request, State};
use axum::http::{Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{MethodFilter, MethodRouter};
use bmo_app_service::Refusal;
use bmo_console_face::ConsoleFace;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::callers;
use crate::clients::machines::Machines;
use crate::clients::web::Web;
use crate::console;
use crate::declared;
use crate::events::Events;
use crate::owner::{OWNER_KEY, Owner};
use crate::settings::Settings;
use crate::slots::Filled;
use crate::store::Store;

pub use inventory;

/// One route the service answers, registered beside its answer with `bmo_drive::route!`.
pub trait Route: Send + Sync + 'static {
  const METHOD: Method;
  /// The path, in the router's own syntax: `/shares/{token}`.
  const PATH: &'static str;
  /// What a unit's key must hold to reach the route.
  const CLASS: Class = Class::Screens;
  /// What lets a call reach it: the bearer, unless the route reads a token of its own.
  const ADMISSION: Admission = Admission::Bearer;

  fn answer(&self, call: Call) -> impl Future<Output = Result<Response, Refused>> + Send;
}

/// What lets a call reach a route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
  /// One of the settings' tokens, or a unit's key, as the bearer.
  Bearer,
  /// A token of the route's own, which the route reads itself: the office engine's calls for a file
  /// (`docs/api.md`, 「Office files」). The bearer stands aside.
  Own,
}

/// What a unit's key is judged on at a route (`docs/api.md`, 「Who calls」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
  /// A route of the screens and the tool, reached as the person `Owner-Key` names.
  Screens,
  /// A read of a linked entry, for the person `Owner-Key` names, the key judged alone.
  Linked,
  /// A read a share link's holder makes, for no person.
  Link,
  /// The health route.
  Health,
}

type Answering<'a> = Pin<Box<dyn Future<Output = Result<Response, Refused>> + Send + 'a>>;

/// A route as the router holds it, whatever its type.
pub trait Answers: Send + Sync {
  fn method(&self) -> Method;
  fn path(&self) -> &'static str;
  fn class(&self) -> Class;
  fn admission(&self) -> Admission;
  fn answer(&self, call: Call) -> Answering<'_>;
}

impl<R: Route> Answers for R {
  fn method(&self) -> Method {
    R::METHOD
  }

  fn path(&self) -> &'static str {
    R::PATH
  }

  fn class(&self) -> Class {
    R::CLASS
  }

  fn admission(&self) -> Admission {
    R::ADMISSION
  }

  fn answer(&self, call: Call) -> Answering<'_> {
    Box::pin(Route::answer(self, call))
  }
}

/// One registered route.
pub struct Registered(pub &'static dyn Answers);

inventory::collect!(Registered);

/// Registers a route with the service: `bmo_drive::route!(Health);`
#[macro_export]
macro_rules! route {
  ($route:expr) => {
    $crate::http::inventory::submit! { $crate::http::Registered(&$route) }
  };
}

/// Every route linked into this binary.
pub fn routes() -> impl Iterator<Item = &'static dyn Answers> {
  inventory::iter::<Registered>.into_iter().map(|entry| entry.0)
}

/// A route's name as a caller writes it: its method and its path.
pub fn route_name(method: &Method, path: &str) -> String {
  format!("{method} {path}")
}

/// What is wrong with the routes linked in: two answers for one method and path would leave which one
/// answers to the order they were linked, so the service refuses to stand on any.
pub fn route_faults() -> Vec<String> {
  let mut seen = BTreeSet::new();

  routes()
    .map(|route| route_name(&route.method(), route.path()))
    .filter(|name| !seen.insert(name.clone()))
    .map(|name| format!("{name}: registered twice"))
    .collect()
}

/// A refusal: a status, and a body in the platform's refusal shape, a kebab-case code under `code`, an English
/// sentence under `error`, and where the caller may not do what it asked, who may under `whoMay` and the step
/// it takes instead under `next` (`docs/api.md`, 「Refusals」).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
  pub status: StatusCode,
  /// The kebab-case code a caller matches on.
  pub code: Cow<'static, str>,
  /// The English sentence, for a log.
  pub error: String,
  /// Who may do what was refused.
  pub who_may: Option<Box<str>>,
  /// The step the caller takes instead.
  pub next: Option<Box<str>>,
  /// What else the body carries beside them, under the names the route gives it.
  pub more: Map<String, Value>,
}

impl Refused {
  /// A refusal under the status and the code the route gives it.
  pub fn new(status: StatusCode, code: &'static str, error: impl Into<String>) -> Self {
    Self {
      status,
      code: Cow::Borrowed(code),
      error: error.into(),
      who_may: None,
      next: None,
      more: Map::new(),
    }
  }

  /// Who may do what was refused.
  pub fn who_may(mut self, who: impl Into<String>) -> Self {
    self.who_may = Some(who.into().into_boxed_str());
    self
  }

  /// The step the caller takes instead.
  pub fn next(mut self, next: impl Into<String>) -> Self {
    self.next = Some(next.into().into_boxed_str());
    self
  }

  /// A body or a query not of the route's shape: 400 `bad-request`, the sentence naming what is wrong.
  pub fn bad_request(error: impl Into<String>) -> Self {
    Self::new(StatusCode::BAD_REQUEST, "bad-request", error)
  }

  /// A caller the token lets in, asking without what the route needs of the reader: 403 `forbidden`.
  pub fn forbidden(error: impl Into<String>) -> Self {
    Self::new(StatusCode::FORBIDDEN, "forbidden", error)
  }

  /// Nothing at the key the path names: 404 `not-found`.
  pub fn not_found(error: impl Into<String>) -> Self {
    Self::new(StatusCode::NOT_FOUND, "not-found", error)
  }

  /// A name already taken, or a state that does not allow the change: 409 `conflict`.
  pub fn conflict(error: impl Into<String>) -> Self {
    Self::new(StatusCode::CONFLICT, "conflict", error)
  }

  /// A member that stood once and never will again: 410 `gone`.
  pub fn gone(error: impl Into<String>) -> Self {
    Self::new(StatusCode::GONE, "gone", error)
  }

  /// A well-formed request a rule of the service refuses: 422, under the rule's own code.
  pub fn rule(code: &'static str, error: impl Into<String>) -> Self {
    Self::new(StatusCode::UNPROCESSABLE_ENTITY, code, error)
  }

  /// Something this service reached did not answer as asked: 502 `upstream-failed`.
  pub fn upstream(error: impl Into<String>) -> Self {
    Self::new(StatusCode::BAD_GATEWAY, "upstream-failed", error)
  }

  /// What a route answers for a failure it did not expect: 500 `failed`, with the failure's own words.
  pub fn failed(error: impl std::fmt::Display) -> Self {
    Self::new(StatusCode::INTERNAL_SERVER_ERROR, "failed", error.to_string())
  }

  /// The refusal with one more field in its body; `error` and `code` stay its own.
  pub fn with(mut self, name: impl Into<String>, value: impl Serialize) -> Self {
    self.more.insert(name.into(), json!(value));
    self
  }
}

impl std::fmt::Display for Refused {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(formatter, "{} {}: {}", self.status.as_u16(), self.code, self.error)
  }
}

impl From<bmo_app_service::Refused> for Refused {
  fn from(refused: bmo_app_service::Refused) -> Self {
    let Refusal {
      code,
      error,
      who_may,
      next,
    } = refused.refusal;

    Self {
      status: refused.status,
      code: Cow::Owned(code),
      error,
      who_may: who_may.map(String::into_boxed_str),
      next: next.map(String::into_boxed_str),
      more: Map::new(),
    }
  }
}

impl IntoResponse for Refused {
  fn into_response(self) -> Response {
    let refusal = Refusal {
      code: self.code.into_owned(),
      error: self.error,
      who_may: self.who_may.map(String::from),
      next: self.next.map(String::from),
    };
    let mut body = self.more;

    if let Value::Object(fields) = json!(refusal) {
      body.extend(fields);
    }

    (self.status, Json(Value::Object(body))).into_response()
  }
}

/// What the service stands on, which every call carries.
#[derive(Clone)]
pub struct Standing {
  pub settings: Arc<Settings>,
  /// The share links' and the events' store, open and migrated.
  pub store: Store,
  /// Whatever fills the slot of machines.
  pub node: Arc<Machines>,
  /// The services filling the slots.
  pub slots: Arc<Filled>,
  /// The account service, asked who holds a relation on what this service keeps and on the machines it walks.
  pub web: Web,
  /// The keys whose space ownership the account service has been told in this service's life.
  pub owned: Arc<Mutex<HashSet<String>>>,
  /// The service's event stream.
  pub events: Events,
  /// The console face, built from the declaration, the bundle's folder and the console credential, or why none
  /// stands.
  pub face: Result<ConsoleFace, String>,
}

impl Standing {
  pub fn new(settings: Settings, store: Store) -> Self {
    let key = declared::own_key(&settings).ok();
    let token = settings.accounts.bearer().unwrap_or_else(|why| {
      eprintln!("bmo-drive: no relation is asked: {why}");
      String::new()
    });
    let web = Web::new(&settings.accounts.address, &token).with_key(key.clone());
    let slots = Arc::new(Filled::new(&settings.accounts.address, &token, key.as_deref()));
    let node = Arc::new(Machines::new(slots.clone(), key));
    let events = Events::new(store.clone());
    let face = console::face_of(&settings, &web);

    Self {
      settings: Arc::new(settings),
      store,
      node,
      slots,
      web,
      owned: Arc::default(),
      events,
      face,
    }
  }
}

/// One request a route answers.
pub struct Call {
  pub request: Request,
  standing: Arc<Standing>,
}

// The most a JSON body read whole may carry: 1 MiB, far beyond any route's fields. A file's bytes are
// streamed, never read whole.
const BODY_LIMIT: usize = 1024 * 1024;

impl Call {
  pub fn new(request: Request, standing: Arc<Standing>) -> Self {
    Self { request, standing }
  }

  /// What the service stands on.
  pub fn standing(&self) -> &Standing {
    &self.standing
  }

  /// The parameters the route's path names, by name, percent-decoded.
  pub async fn path_params(&mut self) -> Result<HashMap<String, String>, Refused> {
    let (mut parts, body) = std::mem::take(&mut self.request).into_parts();
    let read = RawPathParams::from_request_parts(&mut parts, &()).await;

    self.request = Request::from_parts(parts, body);

    let params = read.map_err(|why| Refused::bad_request(why.body_text()))?;

    Ok(params.iter().map(|(name, value)| (name.to_owned(), value.to_owned())).collect())
  }

  /// One parameter the route's path names, empty where it names none.
  pub async fn path_param(&mut self, name: &str) -> Result<String, Refused> {
    Ok(self.path_params().await?.remove(name).unwrap_or_default())
  }

  /// One header's value, where it is given and reads as text.
  pub fn header(&self, name: impl header::AsHeaderName) -> Option<String> {
    self
      .request
      .headers()
      .get(name)
      .and_then(|value| value.to_str().ok())
      .map(str::to_owned)
  }

  /// The query read as the route's shape; any parameter the shape does not name is passed over.
  pub fn query<T: DeserializeOwned>(&self) -> Result<T, Refused> {
    Query::<T>::try_from_uri(self.request.uri())
      .map(|Query(query)| query)
      .map_err(|why| Refused::bad_request(format!("the query is not the route's: {}", why.body_text())))
  }

  /// The body read as JSON of the route's shape. A route reads it once.
  pub async fn body<T: DeserializeOwned>(&mut self) -> Result<T, Refused> {
    let body = std::mem::take(self.request.body_mut());
    let bytes = axum::body::to_bytes(body, BODY_LIMIT)
      .await
      .map_err(|why| Refused::bad_request(why.to_string()))?;

    serde_json::from_slice(&bytes)
      .map_err(|why| Refused::bad_request(format!("the body is not the route's: {why}")))
  }

  /// The owner the request acts for, read from its `Owner-Key` (`docs/api.md`, 「Owners」).
  pub fn owner(&self) -> Result<Owner, Refused> {
    Owner::keyed(self.header(OWNER_KEY).as_deref())
  }

  /// Whether the caller asks for JSON rather than a stream.
  pub fn accepts_json(&self) -> bool {
    self
      .header(header::ACCEPT)
      .is_some_and(|accept| accept.split(',').any(|one| one.trim().starts_with("application/json")))
  }
}

/// An answer: a JSON body under a status.
pub fn answer(status: StatusCode, body: impl Serialize) -> Response {
  (status, Json(body)).into_response()
}

/// Whether `presented` is one of the settings' tokens, the service's own or the console's (`docs/api.md`,
/// 「Conventions」); an empty token is none.
fn accepted(presented: &str, settings: &Settings) -> bool {
  [&settings.server.token, &settings.console.token]
    .into_iter()
    .any(|expected| !expected.is_empty() && presented == expected)
}

/// A missing or wrong token: 401 `unauthorized`.
fn unauthorized(error: &str) -> Refused {
  Refused::new(StatusCode::UNAUTHORIZED, "unauthorized", error)
}

/// The bearer of a call that is no token: a unit's key, which the route it reaches has the account service
/// answer for.
#[derive(Clone)]
struct Keyed(Arc<str>);

/// A route the bearer lets in is reached with one of the settings' tokens as its bearer, or with another bearer
/// to be judged as a unit's key, which takes an account service to answer for it.
async fn require_token(
  State(standing): State<Arc<Standing>>,
  mut request: Request,
  next: Next,
) -> Response {
  let presented = request
    .headers()
    .get(header::AUTHORIZATION)
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.strip_prefix("Bearer "))
    .filter(|presented| !presented.is_empty());

  match presented {
    Some(presented) if accepted(presented, &standing.settings) => next.run(request).await,
    Some(presented) if !standing.settings.accounts.address.is_empty() => {
      let key = Keyed(presented.into());

      request.extensions_mut().insert(key);
      next.run(request).await
    }
    _ => unauthorized("a missing or wrong token").into_response(),
  }
}

async fn no_route(request: Request) -> Response {
  if request.extensions().get::<Keyed>().is_some() {
    return unauthorized("a missing or wrong token").into_response();
  }

  Refused::new(
    StatusCode::NOT_FOUND,
    "no-route",
    format!("no route answers {}", route_name(request.method(), request.uri().path())),
  )
  .into_response()
}

/// The router answering every registered route behind the token, but those reading a token of their own, and the
/// console face's routes behind the face's own guard where a face stands; or what is wrong with the routes linked
/// in.
pub fn router(standing: Standing) -> Result<Router, Vec<String>> {
  let faults = route_faults();

  if !faults.is_empty() {
    return Err(faults);
  }

  let mut by_path: BTreeMap<&'static str, MethodRouter<Arc<Standing>>> = BTreeMap::new();
  let mut own: BTreeMap<&'static str, MethodRouter<Arc<Standing>>> = BTreeMap::new();
  let mut faults = Vec::new();

  for route in routes() {
    let Ok(filter) = MethodFilter::try_from(route.method()) else {
      faults.push(format!("{}: the method cannot be routed", route_name(&route.method(), route.path())));
      continue;
    };
    let handler = move |State(standing): State<Arc<Standing>>, request: Request| async move {
      if let Some(Keyed(key)) = request.extensions().get::<Keyed>().cloned() {
        let method = request.method().clone();
        let owner = request
          .headers()
          .get(OWNER_KEY)
          .and_then(|value| value.to_str().ok())
          .map(str::to_owned);

        if let Err(refused) =
          callers::admit(&standing, &key, route.class(), &method, owner.as_deref()).await
        {
          return refused.into_response();
        }
      }

      route
        .answer(Call::new(request, standing))
        .await
        .unwrap_or_else(IntoResponse::into_response)
    };
    let paths = match route.admission() {
      Admission::Bearer => &mut by_path,
      Admission::Own => &mut own,
    };
    let methods = paths.remove(route.path()).unwrap_or_default();

    paths.insert(route.path(), methods.on(filter, handler));
  }

  if !faults.is_empty() {
    return Err(faults);
  }

  let face = standing.face.as_ref().ok().map(ConsoleFace::router);
  let standing = Arc::new(standing);
  let router = by_path
    .into_iter()
    .fold(Router::new(), |router, (path, methods)| router.route(path, methods.fallback(no_route)))
    .fallback(no_route)
    .layer(middleware::from_fn_with_state(standing.clone(), require_token));

  // Added after the layer, so the bearer is never asked of them.
  let router = own
    .into_iter()
    .fold(router, |router, (path, methods)| router.route(path, methods.fallback(no_route)))
    .with_state(standing);

  Ok(match face {
    Some(face) => router.merge(face),
    None => router,
  })
}
