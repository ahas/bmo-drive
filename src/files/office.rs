//! Office files (`docs/files.md`, 「Office files」): the sessions that open a file to the office engine, and the
//! engine's WOPI calls for its facts and its bytes. This module alone reads and writes the tokens' rows, each the
//! SHA-256 of one token with its reader and the way to the one file it opens. Every call walks that way again, so
//! a share taken back or a reach taken away closes the file at once.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;

use axum::body::Body;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use chrono::{DateTime, SecondsFormat};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::Row;

use super::change::{arriving, conflict_answer, put_file};
use super::members::{granted, path_id};
use super::rows::store_failed;
use super::shares::new_token;
use super::{
  Kind, Place, Places, Prefixed, SPACE, Span, Within, entry_at, is_folder, not_found, path_entry,
  places_of, sha256_hex,
};
use crate::events::now_ms;
use crate::http::{Admission, Call, Refused, Route, Standing, answer};
use crate::owner::Owner;
use crate::settings::Settings;
use crate::slots::OFFICE;
use crate::wire::{
  self, Conflict, OfficeAccessQuery, OfficeEngine, OfficeFileInfo, OfficeOpening, OfficeSaved,
  OfficeSession, ShareKind, SharedOfficeOpening,
};

// What a refusal calls the rows this module reads and writes.
const STORE: &str = "the office tokens";

/// How long a token lasts: ten hours, a working day at one file.
const ACCESS_MS: i64 = 10 * 60 * 60 * 1000;

/// The header the engine hands back, on a save, the moment it was told the file was last written.
const TIMESTAMP_HEADER: &str = "x-cool-wopi-timestamp";

/// What one token stands for.
struct Session {
  /// The owner key it was opened for.
  reader: String,
  /// The owner key of the places the file stands in.
  owner: String,
  place: String,
  /// The file's path in the place, or from the shared entry where it is opened through a member share.
  path: String,
  share: Option<i64>,
  may_write: bool,
  name: Option<String>,
}

/// The way to one file, walked now.
struct Walked {
  /// The owner key of the places it stands in.
  owner: String,
  places: Arc<dyn Places>,
  place: String,
  /// The shared folder the file is read in, cut down to it; none where its path is read in the place itself.
  top: Option<Within>,
  within: Within,
}

impl Walked {
  /// Where the file's path is read: the place, or the shared folder it stands under.
  async fn fenced(&self) -> Result<Box<dyn Place + '_>, Refused> {
    let place = self.places.place(&self.place)?;

    match &self.top {
      Some(top) => place.beneath(top).await,
      None => Ok(Box::new(Prefixed {
        place,
        top: Within::default(),
      })),
    }
  }

  /// The file's path from the place's top.
  fn full_path(&self) -> String {
    match &self.top {
      Some(top) => self.within.under(top).joined(),
      None => self.within.joined(),
    }
  }
}

/// The way `reader` has to the file at `path` of `place` among its own places, or at `path` from the entry of the
/// member share `share`; refused where the reader no longer reaches it.
async fn walk(
  standing: &Standing,
  reader: &str,
  share: Option<i64>,
  place: &str,
  path: &str,
) -> Result<Walked, Refused> {
  let reader = Owner::of_key(reader);
  let within = Within::read(path)?;
  let Some(share) = share else {
    let places = places_of(place, &reader, standing, false).await?;

    return Ok(Walked {
      owner: reader.key,
      places,
      place: place.to_owned(),
      top: None,
      within,
    });
  };
  let (grant, places, top) = granted(standing, share, &reader).await?;
  let (top, within) = match grant.kind {
    ShareKind::File if within.last().is_some() => return Err(not_found()),
    ShareKind::File => (None, top),
    ShareKind::Folder if within.last().is_none() => return Err(is_folder()),
    ShareKind::Folder => (Some(top), within),
  };

  Ok(Walked {
    owner: grant.owner,
    places,
    place: grant.place,
    top,
    within,
  })
}

/// The entry, where it is a file; anything else is no file at that path.
fn file(entry: wire::Entry) -> Result<wire::Entry, Refused> {
  if entry.kind == Kind::File { Ok(entry) } else { Err(not_found()) }
}

/// The id the engine knows a file by, the same for every session on it, its owner's and a member's alike; the
/// owner tells two drives' files apart.
fn file_id(owner: &str, place: &str, path: &str) -> String {
  let owner = if place == SPACE { owner } else { "" };

  sha256_hex(&format!("{owner}\n{place}\n{path}"))
}

/// The address the engine reads a file at: under the settings' callback, else the server's own listen address,
/// an unspecified one read as the loopback one.
fn source(settings: &Settings, file_id: &str) -> String {
  let callback = settings.office.callback.trim().trim_end_matches('/');

  if !callback.is_empty() {
    return format!("{callback}/wopi/files/{file_id}");
  }

  let mut listen = settings.server.listen;

  if listen.ip().is_unspecified() {
    listen.set_ip(match listen.ip() {
      IpAddr::V4(_) => Ipv4Addr::LOCALHOST.into(),
      IpAddr::V6(_) => Ipv6Addr::LOCALHOST.into(),
    });
  }

  format!("http://{listen}/wopi/files/{file_id}")
}

/// A token for `session`, kept by its digest until it ends, and that moment; the ended ones are swept.
async fn issue(standing: &Standing, file_id: &str, session: Session) -> Result<(String, i64), Refused> {
  let store = standing.store.pool();
  let now = now_ms();
  let until = now + ACCESS_MS;
  let token = new_token();

  sqlx::query("DELETE FROM office_tokens WHERE expires_at <= $1")
    .bind(now)
    .execute(store)
    .await
    .map_err(store_failed(STORE))?;
  sqlx::query(
    "INSERT INTO office_tokens
       (digest, file_id, reader, owner, place, path, share_id, may_write, name, expires_at)
     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
  )
  .bind(sha256_hex(&token))
  .bind(file_id)
  .bind(session.reader)
  .bind(session.owner)
  .bind(session.place)
  .bind(session.path)
  .bind(session.share)
  .bind(session.may_write)
  .bind(session.name)
  .bind(until)
  .execute(store)
  .await
  .map_err(store_failed(STORE))?;

  Ok((token, until))
}

/// What a session is asked for.
struct Asked {
  reader: String,
  share: Option<i64>,
  place: String,
  path: String,
  name: Option<String>,
}

/// A session on the file asked for, once it stands as a file the reader reaches. It changes the file only where
/// `changing` says the road does and the place keeps when the file changed, which a save is judged by.
async fn open(standing: &Standing, asked: Asked, changing: bool) -> Result<Response, Refused> {
  let walked = walk(standing, &asked.reader, asked.share, &asked.place, &asked.path).await?;
  let entry = entry_at(&*walked.fenced().await?, &walked.within).await?;

  if entry.kind == Kind::Folder {
    return Err(is_folder());
  }

  let editable = file(entry)?.changed_at.is_some() && changing;
  let file_id = file_id(&walked.owner, &walked.place, &walked.full_path());
  let session = Session {
    reader: asked.reader,
    owner: walked.owner,
    place: walked.place,
    path: asked.path,
    share: asked.share,
    may_write: editable,
    name: asked.name.map(|name| name.trim().to_owned()).filter(|name| !name.is_empty()),
  };
  let (access_token, access_token_ttl) = issue(standing, &file_id, session).await?;

  Ok(answer(
    StatusCode::OK,
    OfficeSession {
      source: source(&standing.settings, &file_id),
      access_token,
      access_token_ttl,
      editable,
    },
  ))
}

/// The service a screen opens office files with: the filler of the office slot, none where nothing fills it. The
/// screen calls it through the console under that name.
pub struct OfficeEngineRead;

impl Route for OfficeEngineRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/office/engine";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    call.owner()?;
    let filler = call.standing().slots.first(OFFICE).await.map_err(Refused::upstream)?;

    Ok(answer(
      StatusCode::OK,
      OfficeEngine {
        service: filler.map(|filler| filler.service),
      },
    ))
  }
}

crate::route!(OfficeEngineRead);

/// A file of the asking owner's places opened to the office engine.
pub struct OfficeOpen;

impl Route for OfficeOpen {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/places/{placeName}/entries/{entryPath}/office";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let (place, within) = path_entry(&mut call).await?;
    let opening: OfficeOpening = call.body().await?;
    let asked = Asked {
      reader: owner.key,
      share: None,
      place,
      path: within.joined(),
      name: opening.name,
    };

    open(call.standing(), asked, true).await
  }
}

crate::route!(OfficeOpen);

/// A file shared with the asking owner opened to the office engine, to be shown alone.
pub struct SharedOfficeOpen;

impl Route for SharedOfficeOpen {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/shared/{id}/office";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let share = path_id(&mut call).await?;
    let opening: SharedOfficeOpening = call.body().await?;
    let asked = Asked {
      reader: owner.key,
      share: Some(share),
      // The share's row names the place.
      place: String::new(),
      path: Within::read(&opening.path)?.joined(),
      name: opening.name,
    };

    open(call.standing(), asked, false).await
  }
}

crate::route!(SharedOfficeOpen);

/// The session the request's token stands for on the file the route names: 401 where the token is missing, wrong
/// or ended, or opens another file.
async fn presented(call: &mut Call) -> Result<Session, Refused> {
  let file_id = call.path_param("fileId").await?;
  let query: OfficeAccessQuery = call.query()?;
  let row = sqlx::query(
    "SELECT reader, owner, place, path, share_id, may_write, name FROM office_tokens
     WHERE digest = $1 AND file_id = $2 AND expires_at > $3",
  )
  .bind(sha256_hex(&query.access_token))
  .bind(file_id)
  .bind(now_ms())
  .fetch_optional(call.standing().store.pool())
  .await
  .map_err(store_failed(STORE))?
  .ok_or_else(|| {
    Refused::new(StatusCode::UNAUTHORIZED, "unauthorized", "the access token is missing, wrong or ended")
  })?;
  let read = || {
    Ok(Session {
      reader: row.try_get("reader")?,
      owner: row.try_get("owner")?,
      place: row.try_get("place")?,
      path: row.try_get("path")?,
      share: row.try_get("share_id")?,
      may_write: row.try_get("may_write")?,
      name: row.try_get("name")?,
    })
  };

  read().map_err(store_failed(STORE))
}

/// The moment a file was last written, as the engine is told it and hands it back when it saves: the second it
/// changed, its fraction drawn from that moment and its size, so a file written anew within one second reads as
/// changed all the same.
fn modified_time(entry: &wire::Entry) -> Result<String, Refused> {
  let at = entry.changed_at.unwrap_or(0);
  let digest = Sha256::digest(format!("{at}:{}", entry.byte_count.unwrap_or(0)));
  let fraction = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000_000;

  DateTime::from_timestamp(at.div_euclid(1000), fraction)
    .map(|moment| moment.to_rfc3339_opts(SecondsFormat::Nanos, true))
    .ok_or_else(|| Refused::failed(format!("the changed time {at} ms is no moment a date reads")))
}

/// The origin of the console's pages, which frame the engine and hear it: that of the address the share links'
/// pages stand under; none where it is no web address.
fn console_origin(address: &str) -> Option<String> {
  let origin = reqwest::Url::parse(address).ok()?.origin();

  origin.is_tuple().then(|| origin.ascii_serialization())
}

/// The office engine's WOPI CheckFileInfo: the facts of the file its token opens.
pub struct WopiFileRead;

impl Route for WopiFileRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/wopi/files/{fileId}";
  const ADMISSION: Admission = Admission::Own;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let session = presented(&mut call).await?;
    let standing = call.standing();
    let walked = walk(standing, &session.reader, session.share, &session.place, &session.path).await?;
    let entry = file(entry_at(&*walked.fenced().await?, &walked.within).await?)?;

    Ok(answer(
      StatusCode::OK,
      OfficeFileInfo {
        last_modified_time: modified_time(&entry)?,
        base_file_name: entry.name,
        size: entry.byte_count.unwrap_or(0),
        owner_id: session.owner,
        user_id: session.reader,
        user_friendly_name: session.name,
        user_can_write: session.may_write,
        user_can_not_write_relative: true,
        post_message_origin: console_origin(&standing.settings.share.address),
      },
    ))
  }
}

crate::route!(WopiFileRead);

/// The office engine's WOPI GetFile: the bytes of the file its token opens.
pub struct WopiContentsRead;

impl Route for WopiContentsRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/wopi/files/{fileId}/contents";
  const ADMISSION: Admission = Admission::Own;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let session = presented(&mut call).await?;
    let walked =
      walk(call.standing(), &session.reader, session.share, &session.place, &session.path).await?;
    let opened = walked.fenced().await?.open(&walked.within, Span::WHOLE).await?;
    let mut response = Response::new(if opened.length == 0 { Body::empty() } else { opened.body });
    let headers = response.headers_mut();

    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(opened.length));

    Ok(response)
  }
}

crate::route!(WopiContentsRead);

/// The office engine's WOPI PutFile: the file written over, under a token that changes it, where it still stands
/// as the engine read it.
pub struct WopiContentsSave;

impl Route for WopiContentsSave {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/wopi/files/{fileId}/contents";
  const ADMISSION: Admission = Admission::Own;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let session = presented(&mut call).await?;

    if !session.may_write {
      return Err(Refused::forbidden("this token shows the file alone"));
    }

    let handed_back = call.header(TIMESTAMP_HEADER);
    let upload = arriving(&mut call)?;
    let standing = call.standing();
    let walked = walk(standing, &session.reader, session.share, &session.place, &session.path).await?;
    let stands = file(entry_at(&*walked.fenced().await?, &walked.within).await?)?;

    // A file written since it was read, or a save with no moment at all, as the engine sends when a window is
    // told to overwrite, is WOPI's conflict, which the window shows as the file changed under it.
    if handed_back != Some(modified_time(&stands)?) {
      return Ok(answer(StatusCode::CONFLICT, json!({ "COOLStatusCode": 1010 })));
    }

    // Only a token for the reader's own places changes a file, so the path is read in the place itself.
    let owner = Owner::of_key(session.reader);
    let written = put_file(
      standing,
      &owner,
      &*walked.places,
      &walked.place,
      &walked.within,
      Conflict::Replace,
      upload,
    )
    .await?;

    Ok(match written {
      Ok((_, entry)) => answer(
        StatusCode::OK,
        OfficeSaved {
          last_modified_time: modified_time(&entry)?,
        },
      ),
      Err(names) => conflict_answer(names),
    })
  }
}

crate::route!(WopiContentsSave);
