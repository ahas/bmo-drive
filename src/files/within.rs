//! Paths inside a place: their names, fenced before any place is asked, and the path a route names.

use super::{Refused, outside};
use crate::http::Call;

/// A path inside a place: names that each stay where they are, the empty list being the place's top.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Within {
  pub(super) names: Vec<String>,
}

impl Within {
  /// The names of a path joined by `/`. A name that would climb out or stand for nothing is refused
  /// here, before any place is asked.
  pub(super) fn read(path: &str) -> Result<Self, Refused> {
    if path.is_empty() {
      return Ok(Self::default());
    }

    let names: Vec<String> = path.split('/').map(str::to_owned).collect();

    if names.iter().any(|name| !fair_name(name)) {
      return Err(outside());
    }

    Ok(Self { names })
  }

  pub(super) fn joined(&self) -> String {
    self.names.join("/")
  }

  pub(super) fn last(&self) -> Option<&str> {
    self.names.last().map(String::as_str)
  }

  /// The folder a path stands in and its own name; none at a place's top.
  pub(super) fn split(&self) -> Option<(Self, &str)> {
    let (last, folder) = self.names.split_last()?;

    Some((
      Self {
        names: folder.to_vec(),
      },
      last,
    ))
  }

  /// The entry `name` inside this folder.
  pub(super) fn child(&self, name: &str) -> Self {
    let mut names = self.names.clone();

    names.push(name.to_owned());
    Self { names }
  }

  /// This path read from inside the folder at `top`.
  pub(super) fn under(&self, top: &Self) -> Self {
    Self {
      names: top.names.iter().chain(&self.names).cloned().collect(),
    }
  }

  /// The entry `name` beside this one, in the same folder.
  pub(super) fn sibling(&self, name: &str) -> Self {
    let mut names = self.names.clone();

    names.pop();
    names.push(name.to_owned());
    Self { names }
  }
}

/// Whether a name may stand in a path at all: never one that climbs out or stands for nothing.
pub(super) fn fair_name(name: &str) -> bool {
  !(name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']))
}

/// The place a route's path names.
pub(super) async fn path_place(call: &mut Call) -> Result<String, Refused> {
  call.path_param("placeName").await
}

/// The place and the entry a route's path names.
pub(super) async fn path_entry(call: &mut Call) -> Result<(String, Within), Refused> {
  let mut params = call.path_params().await?;
  let id = params.remove("placeName").unwrap_or_default();
  let within = Within::read(&params.remove("entryPath").unwrap_or_default())?;

  Ok((id, within))
}
