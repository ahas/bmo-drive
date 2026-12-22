//! The entries another unit links (`docs/api.md`, 「Linked files」): the three reads of bmo-app-sdk's attach contract,
//! each for the reader `Owner-Key` names, over that reader's own space alone. They also stand under the project
//! source's base. A file's or a folder's reference is its path from the space's top.

use axum::body::to_bytes;
use axum::http::{Method, StatusCode};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Kind, Span, Within, entry_at, places_of};
use crate::http::{Call, Class, Refused, Route, answer};
use crate::owner::{KEY_MOST, Owner};

use super::space::SPACE;

/// The one kind of thing the drive lets another unit link: a file or a folder of the reader's space.
pub const KIND: &str = "file";
/// The most a find answers.
const FIND_MOST: usize = 50;
/// The most bytes a read takes of a file.
const READ_MOST: u64 = 1_000_000;

/// The reader a linked read names in `Owner-Key`, an owner of the member role.
fn reader(call: &Call) -> Result<Owner, Refused> {
  let key = call.header("owner-key").map(|key| key.trim().to_owned()).filter(|key| !key.is_empty());
  let key = key.ok_or_else(|| {
    Refused::new(StatusCode::FORBIDDEN, "forbidden", "the call names no reader in Owner-Key")
  })?;
  if key.chars().count() > KEY_MOST {
    return Err(Refused::new(
      StatusCode::BAD_REQUEST,
      "bad-request",
      "the Owner-Key is longer than 200 characters",
    ));
  }
  Ok(Owner::of_key(key))
}

/// What a key is judged on at the base a read stands under.
const fn class(linked: bool) -> Class {
  if linked { Class::Linked } else { Class::Source }
}

/// The console path that opens the folder an entry stands in, in the files screen.
fn path_of(path: &str) -> String {
  let folder = path.rsplit_once('/').map(|(folder, _)| folder).unwrap_or("");
  let mut url = reqwest::Url::parse("http://path.invalid/files").expect("a fixed address parses");
  url.query_pairs_mut().append_pair("place", SPACE);
  if !folder.is_empty() {
    url.query_pairs_mut().append_pair("path", folder);
  }
  format!("/files?{}", url.query().unwrap_or_default())
}

#[derive(Debug, Deserialize)]
struct FindQuery {
  kind: Option<String>,
  q: Option<String>,
  limit: Option<usize>,
}

/// `GET /links/find`: the entries of a folder of the reader's space whose names hold the words — the
/// words after the last `/` matched in the folder the words before it name, the top where they name none.
pub struct SourceFind<const LINKED: bool>;

impl<const LINKED: bool> Route for SourceFind<LINKED> {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = if LINKED { "/links/find" } else { "/project-source/find" };
  const CLASS: Class = class(LINKED);

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let owner = reader(&call)?;
    let query: FindQuery = call.query()?;
    if query.kind.as_deref().is_some_and(|kind| kind != KIND) {
      return Ok(answer(StatusCode::OK, json!({ "items": [] })));
    }
    let words = query.q.unwrap_or_default();
    let (folder, term) = words.trim().rsplit_once('/').unwrap_or(("", words.trim()));
    let within = Within::read(folder.trim_matches('/'))?;
    let places = places_of(SPACE, &owner, call.standing(), false).await?;
    let entries = places.place(SPACE)?.read_folder(&within).await?;
    let term = term.to_lowercase();
    let limit = query.limit.unwrap_or(20).clamp(1, FIND_MOST);
    let items: Vec<Value> = entries
      .iter()
      .filter(|entry| matches!(entry.kind, Kind::File | Kind::Folder))
      .filter(|entry| entry.name.to_lowercase().contains(&term))
      .take(limit)
      .map(|entry| {
        let wired = entry.wire(SPACE, &within);
        json!({ "ref": wired.path, "title": wired.name, "summary": if folder.is_empty() { "/".to_owned() } else { folder.to_owned() } })
      })
      .collect();
    Ok(answer(StatusCode::OK, json!({ "items": items })))
  }
}

crate::route!(SourceFind::<false>);
crate::route!(SourceFind::<true>);

#[derive(Debug, Deserialize)]
struct Resolving {
  refs: Vec<String>,
}

/// `POST /links/resolve`: each path of the reader's space as it stands — `ok` with its name, its change
/// and the path that opens its folder, or `gone` where nothing stands there now.
pub struct SourceResolve<const LINKED: bool>;

impl<const LINKED: bool> Route for SourceResolve<LINKED> {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = if LINKED { "/links/resolve" } else { "/project-source/resolve" };
  const CLASS: Class = class(LINKED);

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let owner = reader(&call)?;
    let asked: Resolving = call.body().await?;
    let places = places_of(SPACE, &owner, call.standing(), false).await?;
    let place = places.place(SPACE)?;
    let mut items = Vec::new();
    for reference in asked.refs.iter().take(200) {
      let found = match Within::read(reference) {
        Ok(within) => entry_at(place, &within).await.ok(),
        Err(_) => None,
      };
      items.push(match found {
        Some(entry) => json!({
          "ref": reference,
          "state": "ok",
          "title": entry.name,
          "icon": if entry.kind == Kind::Folder { "i-material-symbols-folder-outline" } else { "i-material-symbols-draft-outline" },
          "summary": entry.byte_count.map(|bytes| format!("{bytes} bytes")),
          "changedAt": entry.changed_at,
          "path": path_of(reference),
        }),
        None => json!({ "ref": reference, "state": "gone" }),
      });
    }
    Ok(answer(StatusCode::OK, json!({ "items": items })))
  }
}

crate::route!(SourceResolve::<false>);
crate::route!(SourceResolve::<true>);

#[derive(Debug, Deserialize)]
struct ReadQuery {
  #[serde(rename = "ref")]
  reference: String,
}

/// `GET /links/read`: a file of the reader's space as text, its first million bytes; 422 `no-text` for a
/// folder or a file that is not UTF-8 text.
pub struct SourceRead<const LINKED: bool>;

impl<const LINKED: bool> Route for SourceRead<LINKED> {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = if LINKED { "/links/read" } else { "/project-source/read" };
  const CLASS: Class = class(LINKED);

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let owner = reader(&call)?;
    let query: ReadQuery = call.query()?;
    let within = Within::read(&query.reference)?;
    let places = places_of(SPACE, &owner, call.standing(), false).await?;
    let place = places.place(SPACE)?;
    let entry = entry_at(place, &within).await?;
    let no_text = || Refused::new(StatusCode::UNPROCESSABLE_ENTITY, "no-text", "the entry holds no text");
    if entry.kind != Kind::File {
      return Err(no_text());
    }
    let opened = place.open(&within, Span::head(READ_MOST)).await?;
    let truncated = opened.size > READ_MOST;
    let bytes = to_bytes(opened.body, READ_MOST as usize + 1).await.map_err(|_| no_text())?;
    let text = String::from_utf8(bytes.to_vec()).map_err(|_| no_text())?;
    Ok(answer(StatusCode::OK, json!({ "text": text, "truncated": truncated })))
  }
}

crate::route!(SourceRead::<false>);
crate::route!(SourceRead::<true>);
