//! A folder's listing: one order over the whole of it, the pages cut from it, the reading kept for the pages
//! after the first, and the routes that read a folder and one entry.

use std::cmp::Ordering;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::http::{Method, StatusCode};
use axum::response::Response;

use super::space::{SPACE, kept_name};
use super::{Entry, Kind, Within, entry_at, order, path_entry, path_place, places_of, reach, reaches};
use crate::http::{Call, Refused, Route, answer};
use crate::wire::{EntriesQuery, EntryPage, EntrySort, SortOrder};

/// A page cut from a whole list: the members past the `after` already read, at most `limit`.
pub(super) fn page_of<T>(all: Vec<T>, after: Option<u64>, limit: u64) -> (Vec<T>, bool) {
  let after = usize::try_from(after.unwrap_or(0)).unwrap_or(usize::MAX);
  let limit = usize::try_from(limit).unwrap_or(usize::MAX);
  let more = all.len() > after.saturating_add(limit);

  (all.into_iter().skip(after).take(limit).collect(), more)
}

// How long a folder's reading is kept for the pages after its first, and how many folders are kept.
const KEPT_FOR: Duration = Duration::from_secs(30);
const KEPT_MOST: usize = 16;

// Pages a request may ask for, and the one it gets where it names none.
const PAGE: u64 = 200;
const PAGE_MOST: u64 = 1000;

struct Kept {
  place: String,
  path: String,
  at: Instant,
  entries: Arc<Vec<Entry>>,
}

static KEPT: LazyLock<Mutex<Vec<Kept>>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// The folder's reading kept from a moment ago, where there is one.
fn kept(place: &str, path: &str) -> Option<Arc<Vec<Entry>>> {
  let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

  kept.retain(|one| one.at.elapsed() < KEPT_FOR);
  kept
    .iter()
    .find(|one| one.place == place && one.path == path)
    .map(|one| one.entries.clone())
}

fn keep(place: &str, path: &str, entries: Arc<Vec<Entry>>) {
  let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

  kept.retain(|one| !(one.place == place && one.path == path));

  if kept.len() >= KEPT_MOST {
    kept.remove(0);
  }

  kept.push(Kept {
    place: place.to_owned(),
    path: path.to_owned(),
    at: Instant::now(),
    entries,
  });
}

/// Every kept folder reading of the places whose name begins with `prefix`: after a change there, or
/// a machine read again.
pub(super) fn forget_place_prefix(prefix: &str) {
  KEPT
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner())
    .retain(|one| !one.place.starts_with(prefix));
}

/// One order over a whole folder: folders first, then the column asked for, names as the tiebreak.
fn sorted(entries: &[Entry], by: EntrySort, descending: bool) -> Vec<Entry> {
  let mut sorted = entries.to_vec();

  sorted.sort_by(|one, other| {
    let folders = (other.kind == Kind::Folder).cmp(&(one.kind == Kind::Folder));
    let column = match by {
      EntrySort::Name => Ordering::Equal,
      EntrySort::ByteCount => one.size.cmp(&other.size),
      EntrySort::ChangedAt => one.modified.cmp(&other.modified),
    };
    let named = column.then_with(|| order::natural(&one.name, &other.name));

    folders.then(if descending { named.reverse() } else { named })
  });

  sorted
}

/// One page of a folder, cut from one order over the whole of it.
pub struct EntriesList;

impl Route for EntriesList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/places/{placeName}/entries";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let id = path_place(&mut call).await?;
    let query: EntriesQuery = call.query()?;
    let within = Within::read(query.path.as_deref().unwrap_or_default())?;
    let path = within.joined();
    let kept_as = kept_name(&id, &owner);

    // A kept reading is handed out only to an owner who reaches the place at all.
    if id != SPACE {
      let reach = reach::of(&owner, call.standing()).await?;

      reaches(&id, &reach)?;
    }

    let fresh = query.fresh == Some(true);
    let entries = match kept(&kept_as, &path).filter(|_| !fresh) {
      Some(entries) => entries,
      None => {
        let places = places_of(&id, &owner, call.standing(), false).await?;
        let read = Arc::new(places.place(&id)?.read_folder(&within).await?);

        keep(&kept_as, &path, read.clone());
        read
      }
    };

    Ok(answer(StatusCode::OK, listed_page(&entries, &query, &id, &within)))
  }
}

/// One page of a folder's entries as a listing asks for it, cut from one order over the whole folder, each
/// entry standing in the folder at `within` of the place `place_name`.
pub(super) fn listed_page(
  entries: &[Entry],
  query: &EntriesQuery,
  place_name: &str,
  within: &Within,
) -> EntryPage {
  let by = query.sort.unwrap_or_default();
  let descending = query.order.unwrap_or_default() == SortOrder::Desc;
  let limit = query.limit.unwrap_or(PAGE).clamp(1, PAGE_MOST);
  let shown: Vec<Entry> = if query.folders == Some(true) {
    entries.iter().filter(|entry| entry.kind == Kind::Folder).cloned().collect()
  } else {
    entries.to_vec()
  };
  let total = shown.len() as u64;
  let (page, more) = page_of(sorted(&shown, by, descending), query.after, limit);

  EntryPage {
    items: page.iter().map(|entry| entry.wire(place_name, within)).collect(),
    more,
    total_count: total,
  }
}

crate::route!(EntriesList);

/// One entry, as it stands now.
pub struct EntryRead;

impl Route for EntryRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/places/{placeName}/entries/{entryPath}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let (id, within) = path_entry(&mut call).await?;
    let places = places_of(&id, &owner, call.standing(), false).await?;

    Ok(answer(StatusCode::OK, entry_at(places.place(&id)?, &within).await?))
  }
}

crate::route!(EntryRead);
