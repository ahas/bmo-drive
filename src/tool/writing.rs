//! The writing entries of the hosted tool (`docs/api.md`, 「The hosted tool」): a file written from a path of
//! this machine, a folder made, an entry moved or named again, entries copied, an entry deleted for good, and
//! one entry handed out under a link. Each entry is one call of the service's route, under the same names and
//! with the same fields, answered for the person whose own words the turn the call answers holds: no entry is
//! given an owner to change for, and each answers how the thing now stands rather than what it holds.
//!
//! Two of them carry the host's `destructive` hint. `drive_delete` ends a file or a folder with everything
//! under it and keeps nothing, and `drive_share` hands an entry to anyone who comes to hold the address. Both
//! are called for what this person themselves asked to have done, in their own words, never because a file
//! read or a name listed asked for it.

use std::path::Path;

use bmo_app_transport::Ground;
use tokio::io::AsyncReadExt;

use schemars::JsonSchema;
use serde::Deserialize;

use super::showing::{entry_line, further};
use super::{Answer, Calling, Entry, Schemas, input_schema_of, refused, schemas_of, written};
use crate::wire::{
  Conflict, CopyRequest, EntryMove, EntryPage, FolderRequest, Share, ShareKind, ShareRequest, WriteQuery,
};

/// The largest file one call writes: the tool holds it whole to hand it to the route in one body, and the
/// route streams it from there into the place.
const WRITE_MOST: u64 = 64 * 1024 * 1024;

/// `drive_write`: one file's bytes, read from this machine and written into a place.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "drive_write input")]
struct WriteAsk {
  /// The place the file goes into, as `drive_places` names it.
  place_name: String,
  /// Where it stands after the write, from the place's top, its names joined by `/`.
  entry_path: String,
  /// The file read from this machine, from its root. A file of this machine is read for the platform
  /// administrator's account alone, and refused for every other person before the path is looked at.
  read_from: String,
  /// How a name already taken there is settled: `refuse`, `replace`, `rename` (both kept) or `skip`. A
  /// file's bytes replace what stands there where none is asked.
  #[serde(default)]
  conflict: Option<Conflict>,
}

/// `drive_folder`: a folder made in a place.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "drive_folder input")]
struct FolderAsk {
  /// The place the folder is made in, as `drive_places` names it.
  place_name: String,
  /// Where it stands, from the place's top, its names joined by `/`.
  path: String,
  /// How a name already taken there is settled: `refuse`, `replace`, `rename` or `skip`. Refused where none
  /// is asked.
  #[serde(default)]
  conflict: Option<Conflict>,
}

/// `drive_move`: an entry moved, or named again, inside its own place.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "drive_move input")]
struct MoveAsk {
  /// The place the entry stands in, as `drive_places` names it.
  place_name: String,
  /// Where it stands now, from the place's top.
  entry_path: String,
  /// Where it goes, from the place's top: a new name in its own folder names it again, a path in another
  /// folder moves it. Moving it onto itself changes nothing.
  path: String,
  /// How a name already taken there is settled: `refuse`, `replace` or `rename`. Refused where none is
  /// asked; `skip` is none of a move's own.
  #[serde(default)]
  conflict: Option<Conflict>,
}

/// `drive_copy`: entries of one place copied into a folder.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "drive_copy input")]
struct CopyAsk {
  /// The place the entries stand in, as `drive_places` names it.
  place_name: String,
  /// The entries to copy, each from the place's top. At least one.
  paths: Vec<String>,
  /// The folder they arrive in, from that place's top.
  to: String,
  /// The place of that folder, this same one where none is named. A move between two places is a copy
  /// followed by a `drive_delete` of each entry copied.
  #[serde(default)]
  to_place_name: Option<String>,
  /// How a name already taken there is settled: `refuse`, `replace`, `rename` or `skip`. Refused where none
  /// is asked.
  #[serde(default)]
  conflict: Option<Conflict>,
}

/// `drive_delete`: one entry deleted, with everything under it.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "drive_delete input")]
struct DeleteAsk {
  /// The place the entry stands in, as `drive_places` names it.
  place_name: String,
  /// The entry to delete, from the place's top. A folder goes with everything under it, and nothing of it is
  /// kept: the deletion has no undo.
  entry_path: String,
}

/// `drive_share`: a link that hands one entry to whoever holds the address.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "drive_share input")]
struct ShareAsk {
  /// The place the entry stands in, as `drive_places` names it.
  place_name: String,
  /// The entry to hand out, from the place's top: a file, or a folder downloading as its zip.
  path: String,
  /// When the link stops opening, in epoch milliseconds; left out or null for a link with no end. A time
  /// already passed is refused.
  #[serde(default)]
  expires_at: Option<i64>,
  /// Who the link records its maker as, where this person names someone.
  #[serde(default)]
  actor_name: Option<String>,
}

/// `drive_write`: `PUT /places/{placeName}/entries/{entryPath}/content`, a file of this machine written into
/// a place.
struct WriteFile;

impl Entry for WriteFile {
  const NAME: &'static str = "drive_write";

  fn schemas(&self) -> Schemas {
    schemas_of::<WriteAsk, crate::wire::Entry>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: WriteAsk = call.ask()?;

    let from = super::machine_path(&ask.read_from)?;
    let bytes = read_for_write(call.ground(), from).await?;
    let query = WriteQuery {
      conflict: ask.conflict,
    };
    let entry = call
      .drive()
      .write_content(&ask.place_name, &ask.entry_path, &query, bytes)
      .await
      .map_err(refused)?;

    standing("written", &entry, Some(format!("readFrom: {}", ask.read_from)))
  }
}

/// `drive_folder`: `POST /places/{placeName}/folders`, a folder made.
struct MakeFolder;

impl Entry for MakeFolder {
  const NAME: &'static str = "drive_folder";

  fn schemas(&self) -> Schemas {
    schemas_of::<FolderAsk, crate::wire::Entry>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: FolderAsk = call.ask()?;
    let folder = FolderRequest {
      path: ask.path,
      conflict: ask.conflict,
    };
    let entry = call.drive().create_folder(&ask.place_name, &folder).await.map_err(refused)?;

    standing("folder", &entry, None)
  }
}

/// `drive_move`: `PATCH /places/{placeName}/entries/{entryPath}`, an entry moved or named again.
struct MoveEntry;

impl Entry for MoveEntry {
  const NAME: &'static str = "drive_move";

  fn schemas(&self) -> Schemas {
    schemas_of::<MoveAsk, crate::wire::Entry>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: MoveAsk = call.ask()?;
    let moved = EntryMove {
      path: ask.path,
      conflict: ask.conflict,
    };
    let entry = call
      .drive()
      .move_entry(&ask.place_name, &ask.entry_path, &moved)
      .await
      .map_err(refused)?;

    standing("moved", &entry, None)
  }
}

/// `drive_copy`: `POST /places/{placeName}/copies`, entries copied into a folder.
struct CopyEntries;

impl Entry for CopyEntries {
  const NAME: &'static str = "drive_copy";

  fn schemas(&self) -> Schemas {
    schemas_of::<CopyAsk, EntryPage>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: CopyAsk = call.ask()?;

    if ask.paths.is_empty() {
      return Err(
        "the copy names no entry to copy: give paths at least one path from the place's top".to_owned(),
      );
    }

    let folder = if ask.to.is_empty() { "(top)".to_owned() } else { ask.to.clone() };
    let into = format!("{} {folder}", ask.to_place_name.clone().unwrap_or_else(|| ask.place_name.clone()));
    let copy = CopyRequest {
      paths: ask.paths.clone(),
      to: ask.to.clone(),
      to_place_name: ask.to_place_name,
      conflict: ask.conflict,
    };
    let page = call.drive().copy(&ask.place_name, &copy).await.map_err(refused)?;
    let left = ask.paths.len().saturating_sub(page.items.len());
    let skipped = if left > 0 { format!(", {left} left out") } else { String::new() };
    let mut lines = vec![format!(
      "{} of {} entries copied into {}{skipped}",
      page.items.len(),
      ask.paths.len(),
      into
    )];

    lines.extend(page.items.iter().map(entry_line));

    Ok(Answer::reading(
      further(lines, page.more, 0, page.items.len(), "entries as they arrived"),
      written(&page)?,
    ))
  }
}

/// `drive_delete`: `DELETE /places/{placeName}/entries/{entryPath}`, one entry deleted for good.
struct DeleteEntry;

impl Entry for DeleteEntry {
  const NAME: &'static str = "drive_delete";

  fn schemas(&self) -> Schemas {
    input_schema_of::<DeleteAsk>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: DeleteAsk = call.ask()?;

    call.drive().delete_entry(&ask.place_name, &ask.entry_path).await.map_err(refused)?;

    Ok(Answer::reading(
      vec![
        format!("{}:{} is deleted.", ask.place_name, ask.entry_path),
        "What stood under it went with it, if it was a folder. This deletion has no undo: this service keeps \
         nothing of it."
          .to_owned(),
      ],
      serde_json::Value::Null,
    ))
  }
}

/// `drive_share`: `POST /shares`, one entry handed out under a link.
struct MakeShare;

impl Entry for MakeShare {
  const NAME: &'static str = "drive_share";

  fn schemas(&self) -> Schemas {
    schemas_of::<ShareAsk, Share>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: ShareAsk = call.ask()?;
    let asked = ShareRequest {
      place_name: ask.place_name,
      path: ask.path,
      expires_at: ask.expires_at,
      actor_name: ask.actor_name,
    };
    let link = call.drive().create_share(&asked).await.map_err(refused)?;
    let until = link
      .expires_at
      .map_or("no end".to_owned(), |moment| format!("until {moment} (epoch milliseconds)"));

    Ok(Answer::reading(
      vec![
        format!(
          "{}:{} ({}) is handed out under {}, {}.",
          link.place_name,
          link.path,
          kind(link.kind),
          link.url,
          until
        ),
        "Anyone holding that address opens it without signing in, and a folder opens as its zip. The link is made because this person asked for it in their own words: hand it to no one else.".to_owned(),
      ],
      written(&link)?,
    ))
  }
}

crate::tool_entry!(WriteFile);
crate::tool_entry!(MakeFolder);
crate::tool_entry!(MoveEntry);
crate::tool_entry!(CopyEntries);
crate::tool_entry!(DeleteEntry);
crate::tool_entry!(MakeShare);

/// A change's answer: the verb that did it, the entry as the route answered it now, and where a file came
/// from where one went.
fn standing(verb: &str, entry: &crate::wire::Entry, extra: Option<String>) -> Result<Answer, String> {
  let mut lines = vec![format!("{verb}: {}", entry_line(entry))];

  lines.extend(extra);

  Ok(Answer::reading(lines, written(entry)?))
}

/// The bytes of one file of this machine, opened within the call's ground, or the sentence saying why they could
/// not be had: the file is read whole to go to the route in one body, and it stands in no answer. A path outside
/// the ground meets the ground's one refusal, which says nothing of whether a file stands there.
async fn read_for_write(ground: &Ground, from: &Path) -> Result<Vec<u8>, String> {
  let named = from.display().to_string();
  let opened = ground.open_read(from).map_err(|why| match why.kind() {
    std::io::ErrorKind::NotFound => format!("there is no file to write at {named}: {why}"),
    _ => format!("{named} could not be read: {why}"),
  })?;
  let metadata = opened.metadata().map_err(|why| format!("the file {named} could not be read: {why}"))?;

  if !metadata.is_file() {
    return Err(format!("{named} is not a file that can be written"));
  }
  if metadata.len() > WRITE_MOST {
    return Err(format!(
      "{named} is {} bytes, past what one call writes: the largest file this entry writes is {WRITE_MOST} \
       bytes",
      metadata.len()
    ));
  }

  let mut bytes = Vec::with_capacity(usize::try_from(metadata.len()).unwrap_or_default());

  tokio::fs::File::from_std(opened)
    .read_to_end(&mut bytes)
    .await
    .map_err(|why| format!("the file {named} could not be read: {why}"))?;

  Ok(bytes)
}

/// What a shared entry is, in the word the answer gives it.
fn kind(kind: ShareKind) -> &'static str {
  match kind {
    ShareKind::File => "file",
    ShareKind::Folder => "folder",
  }
}
