//! The file viewer (`docs/files.md`): this machine's drives, its Garage and the nodes' volumes, reached by
//! the people whose records name each machine, and each owner's own BMO drive, each a place a caller walks
//! and changes as a file explorer does, and the routes that read them (`docs/api.md`, 「Places」 and
//! 「Entries」).

mod bookmarks;
mod change;
mod content;
mod drives;
mod garage;
mod guard;
mod listing;
mod machine;
pub mod members;
mod node;
mod office;
mod order;
mod reach;
mod refusals;
mod rows;
pub mod shares;
mod source;
mod space;
mod volume;
mod within;
mod zip;

/// The relations what the store and the storage hold asks the account service to stand: each space owned by its
/// key, and each member share read by its member (`docs/api.md`, 「Owners」).
pub async fn relations(
  settings: &crate::settings::Settings,
  store: &sqlx::SqlitePool,
) -> Result<Vec<crate::clients::web::Tuple>, Refused> {
  let spaces = space::space_keys(settings).into_iter().filter_map(|key| {
    crate::clients::web::Tuple::person(&key, crate::access::OWNER, space::space_object(&key))
  });

  Ok(spaces.chain(members::relations(store).await?).collect())
}

use std::future::Future;
use std::io;
use std::pin::Pin;

use axum::body::Bytes;
use futures_util::stream::BoxStream;
use sha2::{Digest, Sha256};

use crate::http::Refused;
pub(crate) use crate::wire::EntryKind as Kind;
use crate::wire::{self, ShareKind};
pub(crate) use content::Span;
use content::{Opened, asked_range, disposition, header_value, read_answer, shown};
use listing::{forget_place_prefix, listed_page, page_of};
use machine::{places_of, reaches};
use refusals::{
  LINK_LOOP, OUTSIDE_PLACE, cut_short, into_itself, io_kind_refusal, io_refusal, is_folder, looped,
  no_place, not_folder, not_found, outside, place_top, protected, taken,
};
use space::{Room, SPACE};
use within::{Within, fair_name, path_entry, path_place};

/// What a share or a bookmark calls an entry of `kind`; none where it is neither a file nor a folder.
fn share_kind(kind: Kind) -> Option<ShareKind> {
  match kind {
    Kind::File => Some(ShareKind::File),
    Kind::Folder => Some(ShareKind::Folder),
    Kind::Other => None,
  }
}

/// What one of a place's answers is still waiting on.
type Pending<'a, T> = Pin<Box<dyn Future<Output = Result<T, Refused>> + Send + 'a>>;

/// A file arriving to be written: its bytes as they stream in, and how many there are to be.
pub struct Upload {
  pub body: BoxStream<'static, io::Result<Bytes>>,
  pub length: u64,
}

/// One root the viewer walks under, and nothing above it. Each kind answers in its own way what stands
/// in a folder and what a file holds, and makes each change a file explorer makes. A change is given
/// paths already fenced by name, settles no conflict — the caller has — and refuses a name already
/// taken.
trait Place: Send + Sync {
  fn id(&self) -> &str;
  /// Every entry of the folder at `within`, read whole.
  fn read_folder<'a>(&'a self, within: &'a Within) -> Pending<'a, Vec<Entry>>;
  /// The file at `within`, opened to be streamed: the bytes `span` names of it.
  fn open<'a>(&'a self, within: &'a Within, span: Span) -> Pending<'a, Opened>;
  /// A new folder at `within`.
  fn make_folder<'a>(&'a self, within: &'a Within) -> Pending<'a, ()>;
  /// A file at `within` written from `upload`, in place only once all of it has arrived.
  fn write<'a>(&'a self, within: &'a Within, upload: Upload) -> Pending<'a, ()>;
  /// The entry at `within` given `name` in its own folder.
  fn rename<'a>(&'a self, within: &'a Within, name: &'a str) -> Pending<'a, ()>;
  /// The entry at `within` taken away, a folder with everything in it.
  fn remove<'a>(&'a self, within: &'a Within) -> Pending<'a, ()>;
  /// The entry at `from` copied, or moved, to `to` inside this same place, by the place itself.
  fn copy_here<'a>(&'a self, from: &'a Within, to: &'a Within, moving: bool) -> Pending<'a, ()>;
  /// This place cut down to the folder at `top`, which becomes its top: the fence stands there, so
  /// nothing above or beside the folder is reached through it, a link leading out of it included.
  fn beneath<'a>(&'a self, top: &'a Within) -> Pending<'a, Box<dyn Place + 'a>>;
}

/// A place reached through a folder of another by its path alone, for a place where a path can lead
/// nowhere but where it names — object storage, whose prefixes hold no links.
struct Prefixed<'a> {
  place: &'a dyn Place,
  top: Within,
}

impl Place for Prefixed<'_> {
  fn id(&self) -> &str {
    self.place.id()
  }

  fn read_folder<'a>(&'a self, within: &'a Within) -> Pending<'a, Vec<Entry>> {
    Box::pin(async move { self.place.read_folder(&within.under(&self.top)).await })
  }

  fn open<'a>(&'a self, within: &'a Within, span: Span) -> Pending<'a, Opened> {
    Box::pin(async move { self.place.open(&within.under(&self.top), span).await })
  }

  fn make_folder<'a>(&'a self, within: &'a Within) -> Pending<'a, ()> {
    Box::pin(async move { self.place.make_folder(&within.under(&self.top)).await })
  }

  fn write<'a>(&'a self, within: &'a Within, upload: Upload) -> Pending<'a, ()> {
    Box::pin(async move { self.place.write(&within.under(&self.top), upload).await })
  }

  fn rename<'a>(&'a self, within: &'a Within, name: &'a str) -> Pending<'a, ()> {
    Box::pin(async move { self.place.rename(&within.under(&self.top), name).await })
  }

  fn remove<'a>(&'a self, within: &'a Within) -> Pending<'a, ()> {
    Box::pin(async move { self.place.remove(&within.under(&self.top)).await })
  }

  fn copy_here<'a>(&'a self, from: &'a Within, to: &'a Within, moving: bool) -> Pending<'a, ()> {
    Box::pin(
      async move { self.place.copy_here(&from.under(&self.top), &to.under(&self.top), moving).await },
    )
  }

  fn beneath<'a>(&'a self, top: &'a Within) -> Pending<'a, Box<dyn Place + 'a>> {
    Box::pin(async move {
      Ok(Box::new(Prefixed {
        place: self.place,
        top: top.under(&self.top),
      }) as Box<dyn Place + 'a>)
    })
  }
}

/// A machine's places as one reading of it lists them, or an owner's space.
trait Places: Send + Sync {
  /// The place a request names, where the reading lists it; anything else is no place.
  fn place(&self, id: &str) -> Result<&dyn Place, Refused>;

  /// What a place with a quota still takes; none where bytes arrive with no quota judged.
  fn room(&self) -> Option<&Room> {
    None
  }
}

/// The name a file is written under beside its final one until all of it has arrived.
fn scratch_name() -> String {
  format!(".bmo-upload-{:016x}", rand::random::<u64>())
}

/// The SHA-256 of a text in lowercase hex, as a token is known by where it is not kept itself.
fn sha256_hex(text: &str) -> String {
  Sha256::digest(text.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// One entry of a folder, as a place reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
  name: String,
  kind: Kind,
  /// A file's length in bytes; a folder has none.
  size: Option<u64>,
  /// When it last changed, in epoch milliseconds.
  modified: Option<i64>,
  /// A link's target as the link writes it; none for anything that is no link.
  link: Option<String>,
}

impl Entry {
  /// The entry as a caller is told of it, standing in the folder at `folder` of the place `place_name`.
  fn wire(&self, place_name: &str, folder: &Within) -> wire::Entry {
    wire::Entry {
      place_name: place_name.to_owned(),
      path: folder.child(&self.name).joined(),
      name: self.name.clone(),
      kind: self.kind,
      byte_count: self.size,
      changed_at: self.modified,
      link_target: self.link.clone(),
    }
  }
}

/// The top of a place, as an entry: a folder with no name, size or time.
fn top_entry(place_name: &str) -> wire::Entry {
  wire::Entry {
    place_name: place_name.to_owned(),
    path: String::new(),
    name: String::new(),
    kind: Kind::Folder,
    byte_count: None,
    changed_at: None,
    link_target: None,
  }
}

/// The entry at `within` as it stands now, read from its folder.
async fn entry_at(place: &dyn Place, within: &Within) -> Result<wire::Entry, Refused> {
  let Some((folder, name)) = within.split() else {
    place.read_folder(within).await?;

    return Ok(top_entry(place.id()));
  };

  place
    .read_folder(&folder)
    .await?
    .into_iter()
    .find(|entry| entry.name == name)
    .map(|entry| entry.wire(place.id(), &folder))
    .ok_or_else(not_found)
}
