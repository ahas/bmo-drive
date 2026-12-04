//! How an entry's answer reads: the lines a person is given beside the object the route answered
//! (`docs/api.md`, 「The hosted tool」). One place, one entry, one page: the same words whether an entry read
//! the thing or changed it, so a change answers in the shape a reading does. Nothing here holds a rule of its
//! own: every line says a field of the object standing beside it.

use crate::wire::{Entry, EntryKind, Place, PlaceKind, ShareKind, Shared};

/// One place as a line: its name, which is what every other entry gives it, what it is, what a person reads
/// it as, what is left in it and why it cannot be opened.
pub(super) fn place_line(place: &Place) -> String {
  let free = place.free_bytes.map_or(String::new(), |free| format!("  {free} bytes free"));
  let closed = place
    .reason
    .as_deref()
    .map_or(String::new(), |reason| format!("  cannot be opened now: {reason}"));

  format!("{}  {}  {}{free}{closed}", place.name, place_kind(place.kind), place.label)
}

/// One entry another owner shares with the asker as a line: the place name every other entry opens it by,
/// whether it is a file or a folder, its name and whose it is.
pub(super) fn shared_line(shared: &Shared) -> String {
  let kind = match shared.kind {
    ShareKind::File => "shared file",
    ShareKind::Folder => "shared folder",
  };

  format!(
    "{}  {kind}  {}  shared by owner {}",
    Shared::place_name(shared.id),
    shared.name,
    shared.owner_key
  )
}

/// One entry as a line: its path, which is what opens it, its kind, its length and where a link leads.
pub(super) fn entry_line(entry: &Entry) -> String {
  let size = entry.byte_count.map_or(String::new(), |bytes| format!("  {bytes} bytes"));
  let leads = entry
    .link_target
    .as_deref()
    .filter(|target| !target.is_empty())
    .map_or(String::new(), |target| format!("  link to {target}"));

  format!("{}  {}{size}{leads}", entry.path, entry_kind(entry.kind))
}

/// A page's lines, with the step a reader takes where more stands behind them: `after` is a count of what was
/// already read, so the line names the count to ask again with.
pub(super) fn further(
  mut lines: Vec<String>,
  more: bool,
  already: u64,
  read: usize,
  what: &str,
) -> Vec<String> {
  if more {
    lines.push(format!(
      "More stand behind these: ask again with after set to {} for the next {what}.",
      already + read as u64
    ));
  }

  lines
}

/// What a place is, in the word the answer gives it.
fn place_kind(kind: PlaceKind) -> &'static str {
  match kind {
    PlaceKind::Drive => "drive",
    PlaceKind::Volume => "volume",
    PlaceKind::Store => "store",
    PlaceKind::Node => "node",
  }
}

/// What an entry is, in the word the answer gives it.
fn entry_kind(kind: EntryKind) -> &'static str {
  match kind {
    EntryKind::Folder => "folder",
    EntryKind::File => "file",
    EntryKind::Other => "other",
  }
}
