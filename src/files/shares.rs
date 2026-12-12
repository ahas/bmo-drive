//! The share links of the file viewer's entries (`docs/files.md`, 「Share links」): the rows of the store's
//! share table, which this module alone reads and writes, the expiry judged at every opening, and what a
//! link hands out.
//!
//! A link is a row rather than a signature: it is listed, read back and taken away before its time.
//! The row, never the request, names the owner, the place and the path, so a token reaches the one entry
//! it was written for, in the places of the owner it was made for.

use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::sqlite::{SqliteArguments, SqliteRow};
use sqlx::{Row, Sqlite, SqlitePool};

use super::change::kind_of;
use super::zip::{entry_name, zip_answer};
use super::{Kind, Place, Span, Within, asked_range, is_folder, places_of, read_answer};
use crate::access::{VIEWER, unchecked};
use crate::clients::web::Tuple;
use crate::events::now_ms;
use crate::http::{Call, Class, Refused, Route, Standing, answer};
use crate::owner::Owner;
use crate::wire::{Share, ShareKey, ShareKind, SharePage, ShareRequest, SharesQuery};

// How many random bytes a token carries.
const TOKEN_BYTES: usize = 32;

// How many links a page carries where none is asked, and the most it may.
const PAGE: u64 = 100;
const PAGE_MOST: u64 = 1000;

pub(super) fn kind_text(kind: ShareKind) -> &'static str {
  match kind {
    ShareKind::File => "file",
    ShareKind::Folder => "folder",
  }
}

pub(super) fn kind_read(text: &str) -> Option<ShareKind> {
  match text {
    "file" => Some(ShareKind::File),
    "folder" => Some(ShareKind::Folder),
    _ => None,
  }
}

/// One row of the share table.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Link {
  token: String,
  /// The owner key it was made for.
  owner: String,
  place: String,
  path: String,
  kind: ShareKind,
  /// Who made it; empty where none was named.
  actor: String,
  created_at: i64,
  expires_at: Option<i64>,
  /// Whether its own relation was written to the account service.
  related: bool,
}

impl Link {
  fn of_row(row: &SqliteRow) -> Result<Self, sqlx::Error> {
    let kind: String = row.try_get("kind")?;

    Ok(Self {
      token: row.try_get("token")?,
      owner: row.try_get("owner")?,
      place: row.try_get("place")?,
      path: row.try_get("path")?,
      kind: kind_read(&kind)
        .ok_or_else(|| sqlx::Error::Decode(format!("no kind of link: {kind}").into()))?,
      actor: row.try_get("created_by")?,
      created_at: row.try_get("created_at")?,
      expires_at: row.try_get("expires_at")?,
      related: row.try_get("related")?,
    })
  }

  /// Whether its time has passed at `now`.
  fn expired(&self, now: i64) -> bool {
    self.expires_at.is_some_and(|at| at <= now)
  }

  /// The link as a caller is told of it, its page under the share address `address`.
  fn share(&self, address: &str) -> Share {
    Share {
      token: self.token.clone(),
      place_name: self.place.clone(),
      path: self.path.clone(),
      name: entry_name(&self.place, &Within::read(&self.path).unwrap_or_default()),
      kind: self.kind,
      url: format!("{}/{}", address.trim_end_matches('/'), self.token),
      actor_name: Some(self.actor.clone()).filter(|actor| !actor.is_empty()),
      created_at: self.created_at,
      expires_at: self.expires_at,
    }
  }
}

/// A statement reading links, its conditions and order after the table.
macro_rules! select {
  ($rest:literal) => {
    concat!(
      "SELECT share_token AS token, owner, place, path, kind, created_by, created_at, expires_at, related \
       FROM file_shares ",
      $rest
    )
  };
}

/// A statement over the store with its values bound.
type Statement = sqlx::query::Query<'static, Sqlite, SqliteArguments<'static>>;

fn store_failed(error: sqlx::Error) -> Refused {
  Refused::failed(format!("the share store could not be read or written: {error}"))
}

/// The links a statement reads.
async fn read(store: &SqlitePool, statement: Statement) -> Result<Vec<Link>, Refused> {
  let rows = statement.fetch_all(store).await.map_err(store_failed)?;

  rows.iter().map(Link::of_row).collect::<Result<_, _>>().map_err(store_failed)
}

/// How many rows a statement changed.
async fn write(store: &SqlitePool, statement: Statement) -> Result<u64, Refused> {
  Ok(statement.execute(store).await.map_err(store_failed)?.rows_affected())
}

/// A token drawn again until it opens on anything but a dash, which a command line handed the token
/// reads as an option (`docs/files.md`, 「Share links」); one draw in sixty-four is redrawn.
fn new_token() -> String {
  let mut bytes = [0_u8; TOKEN_BYTES];

  loop {
    rand::rng().fill_bytes(&mut bytes);

    let token = URL_SAFE_NO_PAD.encode(bytes);

    if !token.starts_with('-') {
      return token;
    }
  }
}

/// Links whose time has passed, gone, each told as an event. Every listing and making sweeps; nothing
/// relies on it having run, since a link is refused by its own expiry being read.
async fn sweep(standing: &Standing, now: i64) -> Result<(), Refused> {
  let store = standing.store.pool();
  let passed = read(
    store,
    sqlx::query(select!("WHERE expires_at IS NOT NULL AND expires_at <= $1")).bind(now),
  )
  .await?;

  for link in passed {
    if write(
      store,
      sqlx::query("DELETE FROM file_shares WHERE share_token = $1").bind(link.token.clone()),
    )
    .await?
      > 0
    {
      standing
        .events
        .publish(&link.owner, "share.deleted", ShareKey { token: link.token })
        .await;
    }
  }

  Ok(())
}

async fn of_entry(
  store: &SqlitePool,
  owner: String,
  place: String,
  path: String,
) -> Result<Option<Link>, Refused> {
  let statement = sqlx::query(select!("WHERE owner = $1 AND place = $2 AND path = $3"))
    .bind(owner)
    .bind(place)
    .bind(path);

  Ok(read(store, statement).await?.pop())
}

/// The row one token names, as it stands: not swept first, so a link whose time has passed is told
/// apart from a token that never named one.
async fn of_token(store: &SqlitePool, token: String) -> Result<Option<Link>, Refused> {
  Ok(read(store, sqlx::query(select!("WHERE share_token = $1")).bind(token)).await?.pop())
}

/// The link of one entry of an owner: the one that stands, kept as it was made, or this one, and whether it
/// was made now. The table holds one row per entry of an owner, so the writing and the looking are one step
/// each and two askings at once hand back one link; a link is never quietly replaced while somebody may still
/// be handing it out.
async fn kept_or_made(store: &SqlitePool, link: Link) -> Result<(Link, bool), Refused> {
  let statement = sqlx::query(
    "INSERT INTO file_shares (share_token, owner, place, path, kind, created_by, created_at, expires_at)
     VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT (owner, place, path) DO NOTHING",
  )
  .bind(link.token)
  .bind(link.owner.clone())
  .bind(link.place.clone())
  .bind(link.path.clone())
  .bind(kind_text(link.kind))
  .bind(link.actor)
  .bind(link.created_at)
  .bind(link.expires_at);
  let made = write(store, statement).await? > 0;
  let standing = of_entry(store, link.owner, link.place, link.path)
    .await?
    .ok_or_else(|| Refused::failed("the link was neither kept nor made"))?;

  Ok((standing, made))
}

/// The relation a link is judged by: the subject `link:` and the SHA-256 of its token in lowercase hex, `viewer`
/// on the object of the same digest, ending where the link ends.
fn link_relation(token: &str, expires_at: Option<i64>) -> Tuple {
  let digest: String = Sha256::digest(token.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect();

  Tuple {
    subject: format!("link:{digest}"),
    relation: VIEWER,
    object: format!("drive/link:{digest}"),
    expires_at,
  }
}

/// The link's relation written where it has not been yet, and marked so: once, so that one taken away in the
/// account service stays away.
async fn relate(standing: &Standing, link: &Link) -> Result<(), Refused> {
  if link.related {
    return Ok(());
  }

  let relation = link_relation(&link.token, link.expires_at);

  standing.web.write(&relation).await.map_err(|why| unchecked(&why))?;
  write(
    standing.store.pool(),
    sqlx::query("UPDATE file_shares SET related = 1 WHERE share_token = $1").bind(link.token.clone()),
  )
  .await
  .map(drop)
}

/// The link a holder's token names, refused where it opens nothing: never named, or its time passed.
async fn opened(store: &SqlitePool, token: String) -> Result<Link, Refused> {
  let link = if token.is_empty() { None } else { of_token(store, token).await? };

  match link {
    None => Err(Refused::not_found("no such share link")),
    Some(link) if link.expired(now_ms()) => Err(Refused::gone("the share link's time has passed")),
    Some(link) => Ok(link),
  }
}

/// What the entry at `within` is now: a file or a folder. Anything else, or nothing there, is refused as
/// the file routes refuse it.
pub(super) async fn standing_entry(place: &dyn Place, within: &Within) -> Result<ShareKind, Refused> {
  match kind_of(place, within).await? {
    Kind::File => {
      place.open(within, Span::head(0)).await?;

      Ok(ShareKind::File)
    }
    Kind::Folder => {
      place.read_folder(within).await?;

      Ok(ShareKind::Folder)
    }
    Kind::Other => Err(Refused::rule("not-shareable", "only a file or a folder can be shared")),
  }
}

/// The link a holder's token names, with its entry still standing as the kind it was shared as in the
/// places of the owner it was made for.
async fn holding(standing: &Standing, token: String) -> Result<(Link, Owner), Refused> {
  let link = opened(standing.store.pool(), token).await?;

  relate(standing, &link).await?;

  let held = standing
    .web
    .checks(&[link_relation(&link.token, None)])
    .await
    .map_err(|why| unchecked(&why))?;

  if held.first() != Some(&true) {
    return Err(Refused::not_found("no such share link"));
  }

  let owner = Owner::of_key(link.owner.clone());
  let within = Within::read(&link.path)?;
  let places = places_of(&link.place, &owner, standing, false).await?;

  if standing_entry(places.place(&link.place)?, &within).await? != link.kind {
    return Err(Refused::not_found("the shared entry no longer stands at its path"));
  }

  Ok((link, owner))
}

/// What nothing may keep, since a link runs out.
fn uncached(mut response: Response) -> Response {
  response
    .headers_mut()
    .insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
  response
}

/// The asking owner's live links, the newest first, links whose time has passed swept first.
pub struct SharesList;

impl Route for SharesList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/shares";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let query: SharesQuery = call.query()?;
    let limit = query.limit.unwrap_or(PAGE).clamp(1, PAGE_MOST);
    let standing = call.standing();

    sweep(standing, now_ms()).await?;

    let statement = sqlx::query(select!(
      "WHERE owner = $1 AND created_at < $2 ORDER BY created_at DESC, place, path LIMIT $3"
    ))
    .bind(owner.key)
    .bind(query.after.unwrap_or(i64::MAX))
    .bind(i64::try_from(limit + 1).unwrap_or(i64::MAX));
    let mut links = read(standing.store.pool(), statement).await?;
    let more = links.len() as u64 > limit;

    links.truncate(usize::try_from(limit).unwrap_or(usize::MAX));

    let address = &standing.settings.share.address;
    let items = links.iter().map(|link| link.share(address)).collect();

    Ok(answer(StatusCode::OK, SharePage { items, more }))
  }
}

crate::route!(SharesList);

/// The link of one entry, until the time asked or with no end: made now, or the live one already standing.
/// The entry is read first and judged a file or a folder there, before any row is written.
pub struct SharesCreate;

impl Route for SharesCreate {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/shares";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let asked: ShareRequest = call.body().await?;
    let at = now_ms();

    if asked.expires_at.is_some_and(|expires| expires <= at) {
      return Err(Refused::rule("bad-expiry", "the link's end has already passed"));
    }

    let standing = call.standing();
    let within = Within::read(&asked.path)?;
    let places = places_of(&asked.place_name, &owner, standing, false).await?;
    let kind = standing_entry(places.place(&asked.place_name)?, &within).await?;

    sweep(standing, at).await?;

    let (link, made) = kept_or_made(
      standing.store.pool(),
      Link {
        token: new_token(),
        owner: owner.key.clone(),
        place: asked.place_name,
        path: within.joined(),
        kind,
        actor: asked.actor_name.unwrap_or_default(),
        created_at: at,
        expires_at: asked.expires_at,
        related: false,
      },
    )
    .await?;

    // A link whose relation is not written yet is written at its first opening.
    if let Err(why) = relate(standing, &link).await {
      eprintln!("bmo-drive: the relation of a share link was not written: {}", why.error);
    }

    let share = link.share(&standing.settings.share.address);

    if made {
      standing.events.publish(&owner.key, "share.created", &share).await;
    }

    Ok(answer(if made { StatusCode::CREATED } else { StatusCode::OK }, share))
  }
}

crate::route!(SharesCreate);

/// A link and what it opens, read from its entry as it stands now.
pub struct ShareRead;

impl Route for ShareRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/shares/{token}";
  const CLASS: Class = Class::Link;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let token = call.path_param("token").await?;
    let (link, _) = holding(call.standing(), token).await?;

    Ok(uncached(answer(StatusCode::OK, link.share(&call.standing().settings.share.address))))
  }
}

crate::route!(ShareRead);

/// One link of the asking owner taken away by its token; it stops at once.
pub struct ShareDelete;

impl Route for ShareDelete {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/shares/{token}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let token = call.path_param("token").await?;
    let statement = sqlx::query("DELETE FROM file_shares WHERE share_token = $1 AND owner = $2")
      .bind(token.clone())
      .bind(owner.key.clone());

    if write(call.standing().store.pool(), statement).await? == 0 {
      return Err(Refused::not_found("no such share link"));
    }

    // The row is gone, so the link opens nothing whether or not its relation could be taken off.
    if let Err(why) = call.standing().web.remove(&link_relation(&token, None)).await {
      eprintln!("bmo-drive: the relation of a share link taken away was not removed: {why}");
    }

    call.standing().events.publish(&owner.key, "share.deleted", ShareKey { token }).await;

    Ok(StatusCode::NO_CONTENT.into_response())
  }
}

crate::route!(ShareDelete);

/// What a link hands out: the file as a download with its byte range answered, so a broken download
/// resumes, or the folder as its zip.
pub struct ShareContent;

impl Route for ShareContent {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/shares/{token}/content";
  const CLASS: Class = Class::Link;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let token = call.path_param("token").await?;
    let (link, owner) = holding(call.standing(), token).await?;
    let within = Within::read(&link.path)?;
    let response = match link.kind {
      ShareKind::Folder => zip_answer(call.standing(), &owner, link.place, vec![within]).await?,
      ShareKind::File => {
        if within.last().is_none() {
          return Err(is_folder());
        }

        let range = asked_range(&call);
        let places = places_of(&link.place, &owner, call.standing(), false).await?;

        read_answer(
          places.place(&link.place)?,
          &within,
          range.unwrap_or(Span::WHOLE),
          range.is_some(),
          true,
        )
        .await?
      }
    };

    Ok(uncached(response))
  }
}

crate::route!(ShareContent);
