//! Bookmarks (`docs/files.md`, 「Bookmarks」): the rows of the store's bookmark table, which this module alone
//! reads and writes. A bookmark names an entry by its place and path for its owner and gives nobody any
//! access; listing and removing one reads no entry.

use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};

use super::change::kind_of;
use super::shares::{kind_read, kind_text};
use super::zip::entry_name;
use super::{Kind, Within, places_of};
use crate::events::now_ms;
use crate::http::{Call, Refused, Route, answer};
use crate::wire::{Bookmark, BookmarkPage, BookmarkRequest, BookmarksQuery, ShareKind};

// How many bookmarks a page carries where none is asked, and the most it may.
const PAGE: u64 = 100;
const PAGE_MOST: u64 = 1000;

/// A statement reading bookmarks, its conditions and order after the table.
macro_rules! select {
  ($rest:literal) => {
    concat!("SELECT id, place, path, kind, created_at FROM bookmarks ", $rest)
  };
}

fn store_failed(error: sqlx::Error) -> Refused {
  Refused::failed(format!("the bookmark store could not be read or written: {error}"))
}

fn of_row(row: &SqliteRow) -> Result<Bookmark, sqlx::Error> {
  let place: String = row.try_get("place")?;
  let path: String = row.try_get("path")?;
  let kind: String = row.try_get("kind")?;

  Ok(Bookmark {
    id: row.try_get("id")?,
    name: entry_name(&place, &Within::read(&path).unwrap_or_default()),
    place_name: place,
    path,
    kind: kind_read(&kind)
      .ok_or_else(|| sqlx::Error::Decode(format!("no kind of bookmark: {kind}").into()))?,
    created_at: row.try_get("created_at")?,
  })
}

async fn of_entry(store: &SqlitePool, owner: &str, place: &str, path: &str) -> Result<Bookmark, Refused> {
  let row = sqlx::query(select!("WHERE owner = $1 AND place = $2 AND path = $3"))
    .bind(owner)
    .bind(place)
    .bind(path)
    .fetch_one(store)
    .await
    .map_err(store_failed)?;

  of_row(&row).map_err(store_failed)
}

/// The asking owner's bookmarks, the newest first.
pub struct BookmarksList;

impl Route for BookmarksList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/bookmarks";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let query: BookmarksQuery = call.query()?;
    let limit = query.limit.unwrap_or(PAGE).clamp(1, PAGE_MOST);
    let rows = sqlx::query(select!("WHERE owner = $1 AND id < $2 ORDER BY id DESC LIMIT $3"))
      .bind(owner.key)
      .bind(query.after.unwrap_or(i64::MAX))
      .bind(i64::try_from(limit + 1).unwrap_or(i64::MAX))
      .fetch_all(call.standing().store.pool())
      .await
      .map_err(store_failed)?;
    let mut items: Vec<Bookmark> =
      rows.iter().map(of_row).collect::<Result<_, _>>().map_err(store_failed)?;
    let more = items.len() as u64 > limit;

    items.truncate(usize::try_from(limit).unwrap_or(usize::MAX));

    Ok(answer(StatusCode::OK, BookmarkPage { items, more }))
  }
}

crate::route!(BookmarksList);

/// The bookmark of one entry: made now, or the one already standing. The entry is read first and judged a
/// file or a folder there, before any row is written.
pub struct BookmarksCreate;

impl Route for BookmarksCreate {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/bookmarks";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let asked: BookmarkRequest = call.body().await?;
    let standing = call.standing();
    let within = Within::read(&asked.path)?;
    let places = places_of(&asked.place_name, &owner, standing, false).await?;
    let kind = match kind_of(places.place(&asked.place_name)?, &within).await? {
      Kind::File => ShareKind::File,
      Kind::Folder => ShareKind::Folder,
      Kind::Other => {
        return Err(Refused::rule("not-bookmarkable", "only a file or a folder can be bookmarked"));
      }
    };
    let store = standing.store.pool();
    let path = within.joined();
    let made = sqlx::query(
      "INSERT INTO bookmarks (owner, place, path, kind, created_at) VALUES ($1, $2, $3, $4, $5)
       ON CONFLICT (owner, place, path) DO NOTHING",
    )
    .bind(owner.key.as_str())
    .bind(asked.place_name.as_str())
    .bind(path.as_str())
    .bind(kind_text(kind))
    .bind(now_ms())
    .execute(store)
    .await
    .map_err(store_failed)?
    .rows_affected()
      > 0;
    let bookmark = of_entry(store, &owner.key, &asked.place_name, &path).await?;

    Ok(answer(if made { StatusCode::CREATED } else { StatusCode::OK }, bookmark))
  }
}

crate::route!(BookmarksCreate);

/// One bookmark of the asking owner taken away by its number, its entry unread.
pub struct BookmarkDelete;

impl Route for BookmarkDelete {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/bookmarks/{id}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let absent = || Refused::not_found("no such bookmark");
    let id: i64 = call.path_param("id").await?.parse().map_err(|_| absent())?;
    let removed = sqlx::query("DELETE FROM bookmarks WHERE id = $1 AND owner = $2")
      .bind(id)
      .bind(owner.key)
      .execute(call.standing().store.pool())
      .await
      .map_err(store_failed)?
      .rows_affected();

    if removed == 0 {
      return Err(absent());
    }

    Ok(StatusCode::NO_CONTENT.into_response())
  }
}

crate::route!(BookmarkDelete);
