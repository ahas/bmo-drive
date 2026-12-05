//! Who reaches which machine (`docs/api.md`, 「Owners」): agency's reach read names the nodes an owner holds,
//! and this machine stands among them by its own entry of the node list. One owner's answer is kept a short
//! while, so one folder walked over many pages asks agency once.

use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::clients::agency::ReachError;
use crate::http::{Refused, Standing};
use crate::owner::Owner;

// How long one owner's reach stands for the calls after the one that read it, and how many owners are kept.
const KEPT_FOR: Duration = Duration::from_secs(15);
const KEPT_MOST: usize = 64;

/// One reading of whose machines an owner reaches.
#[derive(Debug)]
pub struct Reach {
  /// The nodes the owner reaches.
  nodes: Nodes,
  /// Whether this machine's volumes and Garage are the owner's to walk.
  this_machine: bool,
}

/// Which nodes an owner reaches.
#[derive(Debug)]
enum Nodes {
  /// Those agency's read names.
  Named(BTreeSet<String>),
  /// Every node of the list: the administrator's where no record can be read.
  Every,
}

impl Reach {
  /// Whether `name` stands among the nodes the owner reaches.
  pub fn holds(&self, name: &str) -> bool {
    match &self.nodes {
      Nodes::Named(names) => names.contains(name),
      Nodes::Every => true,
    }
  }

  /// Nothing where the owner reaches the node `name`; to any other its places are refused 403, saying whose
  /// they are and what the caller may do instead.
  pub fn node(&self, name: &str) -> Result<(), Refused> {
    if self.holds(name) {
      return Ok(());
    }

    Err(
      Refused::forbidden(format!("the places of node {name} are reached only by the node's own people"))
        .who_may(
          "an account whose node record names it on the node, and for the platform's shared nodes the drive's \
           administrator",
        )
        .next("Ask the node's owner to share what you need, or work in your own BMO drive, the place drive."),
    )
  }

  /// Nothing where this machine's places are the owner's; to any other they are refused 403.
  pub fn here(&self) -> Result<(), Refused> {
    if self.this_machine {
      return Ok(());
    }

    Err(
      Refused::forbidden("this machine's places are reached only by the machine's own people")
        .who_may(
          "an account whose node record names this machine, and for a machine the platform shares its own, the \
           drive's administrator",
        )
        .next("Ask this machine's owner to share what you need, or work in your own BMO drive, the place drive."),
    )
  }
}

/// One owner's reach, kept with the moment it was read.
struct Kept {
  key: String,
  at: Instant,
  reach: Arc<Reach>,
}

static KEPT: LazyLock<Mutex<Vec<Kept>>> = LazyLock::new(Mutex::default);

/// The machines `owner` reaches: agency's read of the nodes it holds, kept a short while for the calls after.
/// Where the settings name no agency, no record is read and machines stand as the administrator's alone.
pub async fn of(owner: &Owner, standing: &Standing) -> Result<Arc<Reach>, Refused> {
  // The reading belongs to the agency it was read from as much as to the owner, so one kept answer is never
  // handed to a service started against another address.
  let key = format!("{}|{}", standing.settings.agency.address, owner.key);

  if let Some(kept) = kept(&key) {
    return Ok(kept);
  }

  let reach = resolve(owner, standing).await?;

  keep(&key, reach.clone());

  Ok(reach)
}

/// The reach read now: agency's node names, and this machine judged by its entry of the node list.
async fn resolve(owner: &Owner, standing: &Standing) -> Result<Arc<Reach>, Refused> {
  // Where no agency is named, or it answers no reach read at all, no record can be had: machines then stand
  // as the administrator's alone, as they did before the read landed.
  if !standing.agency.asked() {
    return Ok(unrecorded(owner));
  }

  let read = match standing.agency.reached(&owner.key).await {
    Ok(names) => names,
    // An owner key agency will not read as an account reaches no machine; its own space is its own regardless.
    Err(ReachError::NoAccount) => Vec::new(),
    Err(ReachError::NoRoute) => return Ok(unrecorded(owner)),
    Err(why) => {
      return Err(Refused::upstream(format!("who reaches the machines could not be read: {why}")));
    }
  };

  let reached: BTreeSet<String> = read.into_iter().collect();

  // This machine is a node of the list like any other where the list names one as itself; where the list
  // holds no such entry, the platform's own machine stands with its administrator. Where the list cannot be
  // read at all, the same judgement holds, so an outage never lets a stranger in.
  let this_machine = match standing.node.nodes().await {
    Ok(views) => match views.into_iter().find(|view| view.this_machine) {
      Some(entry) => reached.contains(&entry.name),
      None => owner.administrator,
    },
    Err(_) => owner.administrator,
  };

  Ok(Arc::new(Reach {
    nodes: Nodes::Named(reached),
    this_machine,
  }))
}

/// The reach of a deployment that keeps no node records to read: every machine the administrator's, this
/// machine and each node alike, and none another owner's.
fn unrecorded(owner: &Owner) -> Arc<Reach> {
  Arc::new(Reach {
    nodes: if owner.administrator { Nodes::Every } else { Nodes::Named(BTreeSet::new()) },
    this_machine: owner.administrator,
  })
}

fn kept(key: &str) -> Option<Arc<Reach>> {
  let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

  kept.retain(|one| one.at.elapsed() < KEPT_FOR);
  kept.iter().find(|one| one.key == key).map(|one| one.reach.clone())
}

fn keep(key: &str, reach: Arc<Reach>) {
  let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

  kept.retain(|one| one.key != key);

  if kept.len() >= KEPT_MOST {
    kept.remove(0);
  }

  kept.push(Kept {
    key: key.to_owned(),
    at: Instant::now(),
    reach,
  });
}
