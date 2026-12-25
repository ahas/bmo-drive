//! This machine's places and the places a name reaches for an owner, with the routes that list places,
//! machines and nodes.

use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::http::{Method, StatusCode};
use axum::response::Response;

use super::drives::{self, Drive};
use super::garage::{self, Garage};
use super::guard::Guard;
use super::space::{SPACE, Space, space_place};
use super::{Place, Places, forget_place_prefix, no_place, node, page_of, reach};
use crate::http::{Call, Refused, Route, Standing, answer};
use crate::owner::Owner;
use crate::wire::{self, ListedNode, MachineQuery, NodePage, NodesQuery, PlacePage, PlacesQuery};

/// Everything there is to walk on this machine now.
struct Machine {
  drives: Vec<Drive>,
  garage: Option<Garage>,
}

// How long one reading of the machine serves the requests after it. A folder of pictures asks for
// many at once, and each would otherwise list the drives again.
const MACHINE_FOR: Duration = Duration::from_secs(5);

/// A reading of the machine and when it was made.
type Reading = (Instant, Arc<Machine>);

static MACHINE: LazyLock<Mutex<Option<Reading>>> = LazyLock::new(|| Mutex::new(None));

const HOSTNAME_FILE: &str = "/proc/sys/kernel/hostname";

/// This machine's host name, or a refusal naming the file it is read from.
fn host_name() -> Result<String, Refused> {
  let unread =
    |why: String| Refused::failed(format!("the host name could not be read from {HOSTNAME_FILE}: {why}"));
  let name = std::fs::read_to_string(HOSTNAME_FILE).map_err(|why| unread(why.to_string()))?;
  let name = name.trim();

  if name.is_empty() {
    return Err(unread("it is empty".to_owned()));
  }

  Ok(name.to_owned())
}

impl Machine {
  /// The machine as read a moment ago, or read now where that is older or `fresh` is asked.
  async fn current(fresh: bool, standing: &Standing) -> Result<Arc<Self>, Refused> {
    if !fresh {
      let kept = MACHINE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

      if let Some((at, machine)) = kept.as_ref()
        && at.elapsed() < MACHINE_FOR
      {
        return Ok(machine.clone());
      }
    }

    let read = Arc::new(Self::read(standing).await?);

    *MACHINE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((Instant::now(), read.clone()));

    Ok(read)
  }

  async fn read(standing: &Standing) -> Result<Self, Refused> {
    let mut drives = drives::this_machine().await.map_err(|why| {
      Refused::new(StatusCode::BAD_GATEWAY, "drives_unread", format!("the drives could not be read: {why}"))
    })?;
    let garage = garage::this_machine(&drives, &standing.settings).await;
    let own = garage.as_ref().map(|garage| garage.own.clone()).unwrap_or_default();
    let guard = Arc::new(Guard::this_machine(&standing.settings.protect, &own));

    for volume in drives.iter_mut().flat_map(|drive| drive.volumes.iter_mut()) {
      volume.guard = guard.clone();
    }

    Ok(Self { drives, garage })
  }

  /// The machine as a caller is told of it.
  fn machine(&self) -> Result<wire::Machine, Refused> {
    Ok(wire::Machine {
      name: host_name()?,
      node_name: None,
      drives: self
        .drives
        .iter()
        .map(|drive| {
          drive.wire(|volume| wire::DriveVolume {
            place_name: volume.place.clone(),
            mount: volume.mount.clone(),
            fs_type: volume.fs_type.clone(),
          })
        })
        .collect(),
    })
  }

  /// The machine's places as a caller is told of them: its volumes, each with its free space, then its
  /// Garage where it has one.
  async fn places(&self) -> Vec<wire::Place> {
    let mut places = Vec::new();

    for drive in &self.drives {
      for volume in &drive.volumes {
        places.push(wire::Place {
          name: volume.place.clone(),
          kind: wire::PlaceKind::Volume,
          label: volume.mount.clone(),
          free_bytes: free_bytes(&volume.mount).await,
          node_name: None,
          drive_key: Some(drive.key.clone()),
          mount: Some(volume.mount.clone()),
          reason: None,
          reason_code: None,
        });
      }
    }

    places.extend(self.garage.as_ref().map(Garage::place));
    places
  }
}

/// The bytes free on the volume mounted at `mount`, where it says, waited for until it answers.
async fn free_bytes(mount: &str) -> Option<u64> {
  let mount = mount.to_owned();
  let asked = tokio::task::spawn_blocking(move || {
    rustix::fs::statvfs(mount.as_str())
      .ok()
      .map(|stat| stat.f_bavail.saturating_mul(stat.f_frsize))
  });

  asked.await.ok()?
}

impl Places for Machine {
  fn place(&self, id: &str) -> Result<&dyn Place, Refused> {
    self
      .drives
      .iter()
      .flat_map(|drive| drive.volumes.iter())
      .map(|one| one as &dyn Place)
      .chain(self.garage.iter().map(|one| one as &dyn Place))
      .find(|place| place.id() == id)
      .ok_or_else(no_place)
  }
}

/// Nothing where `reach` reaches the place `id`: the owner's own space always, a node's volumes where the
/// owner reaches that node, and this machine's places where the owner reaches this machine.
pub(super) fn reaches(id: &str, reach: &reach::Reach) -> Result<(), Refused> {
  if id == SPACE {
    return Ok(());
  }

  match node::node_of(id) {
    Some(name) => reach.node(name),
    None => reach.here(),
  }
}

/// The places a place name reaches for `owner`: its own space, or the reading of the machine the place
/// stands on, which the owner must reach. The space asks no reach read at all.
pub(super) async fn places_of(
  id: &str,
  owner: &Owner,
  standing: &Standing,
  fresh: bool,
) -> Result<Arc<dyn Places>, Refused> {
  if id == SPACE {
    return Ok(Arc::new(Space::of(owner, standing).await?));
  }

  let reach = reach::of(owner, standing).await?;

  reaches(id, &reach)?;

  match node::node_of(id) {
    Some(name) => Ok(node::machine(standing, name, fresh).await?),
    None => Ok(Machine::current(fresh, standing).await?),
  }
}

/// The node a query names, where it names one.
fn named_node(node_name: Option<String>) -> Option<String> {
  node_name.filter(|name| !name.is_empty())
}

// The most places a page carries, and the number it carries where none is asked.
const PLACES_MOST: u64 = 1000;

/// The places files live in: this machine's, read now, or a node's volumes.
pub struct PlacesList;

impl Route for PlacesList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/places";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let standing = call.standing();
    let query: PlacesQuery = call.query()?;
    let all = match named_node(query.node_name) {
      Some(name) => {
        reach::of(&owner, standing).await?.node(&name)?;
        node::machine(standing, &name, false).await?.places()?
      }
      None => {
        let mut all = vec![space_place(&owner, standing).await?];

        // Where the reach cannot be read the listing answers the drive alone; a machine asked for by name is
        // refused with what could not be read.
        let reached = reach::of(&owner, standing).await.ok();

        if reached.is_some_and(|reach| reach.here().is_ok()) {
          all.extend(Machine::current(true, standing).await?.places().await);
        }

        all
      }
    };
    let (items, more) = page_of(all, query.after, query.limit.unwrap_or(PLACES_MOST).clamp(1, PLACES_MOST));

    Ok(answer(StatusCode::OK, PlacePage { items, more }))
  }
}

crate::route!(PlacesList);

/// This machine and its drives, or a node and its drives, read now.
pub struct MachineRead;

impl Route for MachineRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/machine";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let reach = reach::of(&owner, call.standing()).await?;

    let query: MachineQuery = call.query()?;
    let machine = match named_node(query.node_name) {
      Some(name) => {
        reach.node(&name)?;
        let machine = node::machine(call.standing(), &name, true).await?.machine()?;

        forget_place_prefix(&format!("node:{name}:"));
        machine
      }
      None => {
        reach.here()?;

        Machine::current(true, call.standing()).await?.machine()?
      }
    };

    Ok(answer(StatusCode::OK, machine))
  }
}

crate::route!(MachineRead);

/// The node list as the machines service answers it now, kept to the nodes the asking owner reaches.
pub struct NodesList;

impl Route for NodesList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/nodes";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let reach = reach::of(&owner, call.standing()).await?;

    let query: NodesQuery = call.query()?;
    let all = node::listed(call.standing())
      .await?
      .into_iter()
      .filter(|node| reach.holds(&node.name))
      .map(|node| ListedNode {
        name: node.name,
        label: node.label,
      })
      .collect();
    let (items, more) = page_of(all, query.after, query.limit.unwrap_or(PLACES_MOST).clamp(1, PLACES_MOST));

    Ok(answer(StatusCode::OK, NodePage { items, more }))
  }
}

crate::route!(NodesList);
