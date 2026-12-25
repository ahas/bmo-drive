//! The hosted tool (`docs/api.md`, 「The hosted tool」): the service's verbs as entries of one tool of the tool
//! host, protocol 1, a process per call, in this service's own binary. Each entry registers itself beside its
//! own answer and its own schemas with `bmo_drive::tool_entry!`, so adding one changes no file but its own, and
//! the plumbing here knows none of them by name.
//!
//! Every call acts for one person, decided here once before an entry runs: the session record's holder, asked
//! of the receiver for its own account, for whose words the turn it is answering holds in the room the record
//! says the call comes from, and for the standing that account holds on the machine (`person`). An entry takes
//! no argument naming a person, an account, a room or an owner key, and none of its schemas offers one.

pub mod person;
pub mod reading;
pub mod showing;
pub mod writing;

use std::path::Path;

use bmo_app_tool::entry;
pub use bmo_app_tool::entry::{Answer, Entry, Held, Schemas, input_schema_of, schemas_of};
use bmo_app_tool::entry::{failure, refusal};
pub use bmo_app_tool::{DATA_ROOT_VARIABLE, PROTOCOL};
use receiver_client::calling_room;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::client::{ClientFailure, DriveClient};
use crate::declared;
use crate::settings::Settings;

pub use inventory;

/// The namespace every entry of this tool stands under, as its manifest declares it.
pub const NAMESPACE: &str = "bmo";
/// The tool's name, the name its folder and its registration go by.
pub const TOOL: &str = "drive";
/// The answer as a program reads it, beside the lines a person reads.
pub fn written<T: serde::Serialize>(answer: &T) -> Result<Value, String> {
  serde_json::to_value(answer).map_err(|why| format!("the answer does not read: {why}"))
}

/// What an entry is called with: the person it acts for, the service as that person, and the arguments the
/// host already checked against the entry's schema.
pub struct Calling {
  settings: Settings,
  person: person::Person,
  arguments: Value,
}

impl Calling {
  /// The arguments as the entry's own `ask` shape, refused in the sentence its manual tables.
  pub fn ask<Ask: DeserializeOwned>(&self) -> Result<Ask, String> {
    serde_json::from_value(self.arguments.clone())
      .map_err(|why| format!("The arguments are not the tool's: {why}"))
  }

  /// The drive service, acting for the person this call answers for.
  pub fn drive(&self) -> DriveClient {
    DriveClient::new(format!("http://{}", self.settings.server.listen), &self.settings.server.token)
      .with_key(declared::unit_key(&self.settings, "agency").ok())
      .with_owner(self.person.account.clone())
  }

  /// The deployment's settings, for an entry that reaches past the service.
  pub fn settings(&self) -> &Settings {
    &self.settings
  }

  /// The drive owner key of the person this call acts for.
  pub fn account(&self) -> &str {
    &self.person.account
  }

  /// How far a path this call names reaches on the machine it runs on (`person`): an entry taking a path opens
  /// it through this ground and no other way, so a path outside the acting account's own ground meets the one
  /// refusal that tells nothing of the file.
  pub fn ground(&self) -> &bmo_app_transport::Ground {
    &self.person.ground
  }
}

/// One registered entry.
pub struct Registered(pub &'static dyn Held<Calling>);

inventory::collect!(Registered);

/// The entry this tool answers, beside its own schemas: `bmo_drive::tool_entry!(DrivePlaces);`
#[macro_export]
macro_rules! tool_entry {
  ($entry:expr) => {
    $crate::tool::inventory::submit! { $crate::tool::Registered(&$entry) }
  };
}

/// Every entry linked into this binary.
pub fn entries() -> impl Iterator<Item = &'static dyn Held<Calling>> {
  inventory::iter::<Registered>.into_iter().map(|entry| entry.0)
}

/// An entry's full name, as the host and the manifest write it.
pub fn full_name(name: &str) -> String {
  entry::full_name(NAMESPACE, name)
}

/// The entry of this tool the host called `full` for, none where it names another.
pub fn held(full: &str) -> Option<&'static dyn Held<Calling>> {
  entry::held(entries(), NAMESPACE, full)
}

/// What is wrong with the entries linked in: one full name held twice would leave which answers to the order
/// they were linked.
pub fn entry_faults() -> Vec<String> {
  entry::entry_faults(entries(), NAMESPACE)
}

/// A path of this machine as a call named it, refused in the one sentence where it is not one from its root,
/// before the call's ground opens it (`Calling::ground`).
pub fn machine_path(named: &str) -> Result<&Path, String> {
  let path = Path::new(named);

  if path.is_absolute() {
    return Ok(path);
  }

  Err(format!(
    "the path {named} must name a file from its root on the machine this call runs on"
  ))
}

/// The drive service's refusal as the caller reads it: its code and sentence, and who may and what next and
/// the names at odds where it named them.
pub fn refused(fault: ClientFailure) -> String {
  let ClientFailure::Answered {
    status,
    answer: Some(refusal),
    ..
  } = fault
  else {
    return fault.to_string();
  };
  let mut why = format!("the drive service answered {status} {}: {}", refusal.code, refusal.error);

  if let Some(who) = refusal.who_may {
    why.push_str(&format!(" Only {who} may do this."));
  }
  if let Some(next) = refusal.next {
    why.push_str(&format!(" Next: {next}."));
  }
  if let Some(names) = refusal.names.filter(|names| !names.is_empty()) {
    why.push_str(&format!(" Standing there: {}.", names.join(", ")));
  }

  why
}

/// The tool's answer to one call as the host hands it.
pub async fn answer(input: &str) -> Value {
  let handed = match entry::handed(input) {
    Ok(handed) => handed,
    Err(result) => return result,
  };

  let full = handed.entry.unwrap_or_default();
  let Some(entry) = held(&full) else {
    return failure(&format!("no entry of this tool is named {full}"));
  };
  let Some(data_root) = handed.session.variables.get(DATA_ROOT_VARIABLE) else {
    return failure(&format!("the session record names no data root in {DATA_ROOT_VARIABLE}"));
  };
  let settings = match Settings::deployed(Path::new(data_root)) {
    Ok(settings) => settings,
    Err(why) => return failure(&format!("{why}")),
  };
  let room = calling_room(&handed.session.variables, &handed.session.labels);
  let person = match person::decide(&settings, &handed.session.holder_name, room).await {
    Ok(person) => person,
    Err(why) => return refusal(&why),
  };
  let call = Calling {
    settings,
    person,
    arguments: handed.arguments.unwrap_or_else(|| json!({})),
  };

  entry::result(entry.answer(call).await)
}
