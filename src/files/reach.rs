//! Who reaches which machine (`docs/api.md`, 「Owners」): the account service's relations, one check for each node
//! of the node list, `editor` on the node's object, and this machine stands among them by its own entry of the
//! list. Where nothing fills the slot of machines, or the relations cannot be asked, or the list cannot be read, no
//! machine is reached. One owner's
//! answer is kept a short while, so one folder walked over many pages asks once.

use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::access;
use crate::clients::machines::{Node, NodeError};
use crate::http::{Refused, Standing};
use crate::owner::Owner;

// How long one owner's reach stands for the calls after the one that read it, and how many owners are kept.
const KEPT_FOR: Duration = Duration::from_secs(15);
const KEPT_MOST: usize = 64;

/// The relation reaching a machine asks on its node: walking its places and changing them.
const REACHING: &str = access::EDITOR;

/// The relation object of the node `name`, as the account service names a node (its `docs/accounts.md`,
/// 「Relations」): its owners and the units holding it are written there by whoever keeps the node's records.
pub fn node_object(name: &str) -> String {
  format!("agency/node:{name}")
}

/// One reading of whose machines an owner reaches.
#[derive(Debug)]
pub struct Reach {
  /// The names of the nodes the owner reaches.
  nodes: BTreeSet<String>,
  /// Whether this machine's volumes and Garage are the owner's to walk.
  this_machine: bool,
}

impl Reach {
  /// Whether `name` stands among the nodes the owner reaches.
  pub fn holds(&self, name: &str) -> bool {
    self.nodes.contains(name)
  }

  /// Nothing where the owner reaches the node `name`; to any other its places are refused 403, saying who
  /// reaches them and what the caller may do instead.
  pub fn node(&self, name: &str) -> Result<(), Refused> {
    if self.holds(name) {
      return Ok(());
    }

    Err(
      Refused::forbidden(format!("the places of node {name} are reached only by the node's own people"))
        .who_may(format!(
          "whoever holds {REACHING} on {} in the account service's relations",
          node_object(name)
        ))
        .next(
          "Ask the node's owner to share what you need, or work in your own BMO drive, the place drive.",
        ),
    )
  }

  /// Nothing where this machine's places are the owner's; to any other they are refused 403.
  pub fn here(&self) -> Result<(), Refused> {
    if self.this_machine {
      return Ok(());
    }

    Err(
      Refused::forbidden("this machine's places are reached only by the machine's own people")
        .who_may(format!(
          "whoever holds {REACHING} on this machine's node in the account service's relations"
        ))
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

/// The machines `owner` reaches: the relations asked for every node of the list, kept a short while for the calls
/// after.
pub async fn of(owner: &Owner, standing: &Standing) -> Result<Arc<Reach>, Refused> {
  // The reading belongs to the services it was read from as much as to the owner, so one kept answer is never
  // handed to a service started against other addresses.
  let settings = &standing.settings;
  // Who fills the slot is the account service's to say, so an unread answer is an unchecked one.
  let machines = standing.node.filler().await.map_err(|why| access::unchecked(&why))?;
  let address = machines.as_ref().map_or("", Node::address);
  let key = format!("{}|{address}|{}", settings.accounts.address, owner.key);

  if let Some(kept) = kept(&key) {
    return Ok(kept);
  }

  let reach = resolve(owner, standing, machines).await?;

  keep(&key, reach.clone());

  Ok(reach)
}

/// The reach read now: every node of the list asked in one batch, and this machine judged by the entry the list
/// names as itself. A key naming no account holds no relation and reaches no machine.
async fn resolve(
  owner: &Owner,
  standing: &Standing,
  machines: Option<Node>,
) -> Result<Arc<Reach>, Refused> {
  let listed = match machines {
    Some(machines) => machines.nodes().await.map_err(|why| list_unread(&why))?,
    None => Vec::new(),
  };
  let asked: Vec<(&'static str, String)> =
    listed.iter().map(|view| (REACHING, node_object(&view.name))).collect();
  let held = access::holds_each(standing, owner, &asked).await?;
  let reached: Vec<_> =
    listed.into_iter().zip(held).filter(|(_, held)| *held).map(|(view, _)| view).collect();

  Ok(Arc::new(Reach {
    this_machine: reached.iter().any(|view| view.this_machine),
    nodes: reached.into_iter().map(|view| view.name).collect(),
  }))
}

fn list_unread(why: &NodeError) -> Refused {
  Refused::upstream(format!("the node list could not be read: {why}"))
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
