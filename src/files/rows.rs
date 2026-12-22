//! What the modules reading the store's rows share: a bound statement, the refusal of a store that failed and
//! the cut of a page.

use sqlx::Sqlite;
use sqlx::sqlite::SqliteArguments;

use crate::http::Refused;

/// A statement over the store with its values bound.
pub(super) type Statement = sqlx::query::Query<'static, Sqlite, SqliteArguments<'static>>;

/// The refusal of a reading or writing of `store` that failed.
pub(super) fn store_failed(store: &'static str) -> impl Fn(sqlx::Error) -> Refused {
  move |error| Refused::failed(format!("{store} could not be read or written: {error}"))
}

/// How many rows a page of `limit` is read with: one more, which tells whether others follow.
pub(super) fn one_more(limit: u64) -> i64 {
  i64::try_from(limit + 1).unwrap_or(i64::MAX)
}

/// `rows` cut to a page of `limit`, and whether others follow.
pub(super) fn cut_page<T>(rows: &mut Vec<T>, limit: u64) -> bool {
  let more = rows.len() as u64 > limit;

  rows.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
  more
}
