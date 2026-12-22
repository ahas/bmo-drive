//! What the file viewer refuses with, one reason each, whichever place was asked.

use std::io;

use crate::http::Refused;

/// The code of a path that would leave its place.
pub(super) const OUTSIDE_PLACE: &str = "outside-place";

pub(super) fn outside() -> Refused {
  Refused::rule(OUTSIDE_PLACE, "the path would leave its place")
}

/// The code of a path walking back into a folder it already stood in.
pub(super) const LINK_LOOP: &str = "link-loop";

pub(super) fn looped() -> Refused {
  Refused::rule(LINK_LOOP, "the path walks back into a folder it already stood in")
}

pub(super) fn taken() -> Refused {
  Refused::conflict("the name is already taken")
}

pub(super) fn protected() -> Refused {
  Refused::rule("protected", "a protected location cannot be changed")
}

pub(super) fn into_itself() -> Refused {
  Refused::rule("into-itself", "a folder cannot be copied or moved into itself")
}

pub(super) fn cut_short() -> Refused {
  Refused::bad_request("the file did not arrive whole")
}

pub(super) fn not_found() -> Refused {
  Refused::not_found("nothing stands at that path")
}

pub(super) fn no_place() -> Refused {
  Refused::not_found("no such place")
}

pub(super) fn is_folder() -> Refused {
  Refused::rule("is-folder", "a folder cannot be read as a file")
}

pub(super) fn not_folder() -> Refused {
  Refused::rule("not-folder", "it is not a folder")
}

pub(super) fn place_top() -> Refused {
  Refused::rule("place-top", "the top of a place cannot be changed")
}

/// What a refused reading or change of a file system says, by the kind of what went wrong.
pub(super) fn io_kind_refusal(kind: io::ErrorKind) -> Refused {
  match kind {
    io::ErrorKind::NotFound => not_found(),
    io::ErrorKind::PermissionDenied => {
      Refused::rule("no-permission", "the account may not read or change it")
    }
    io::ErrorKind::AlreadyExists => taken(),
    other => Refused::rule("failed-io", format!("it could not be done: {other}")),
  }
}

/// What a refused reading of the file system says, by what went wrong.
pub(super) fn io_refusal(error: &io::Error) -> Refused {
  match error.kind() {
    io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied | io::ErrorKind::AlreadyExists => {
      io_kind_refusal(error.kind())
    }
    _ => Refused::rule("failed-io", format!("it could not be done: {error}")),
  }
}
