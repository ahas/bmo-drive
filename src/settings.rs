//! The settings (`docs/api.md`, 「Settings」): the defaults built in from `settings.toml`, then the
//! settings folder's `settings.toml` and `settings.local.toml` where they stand, then the environment.

use std::collections::HashMap;
use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use config::{Config, Environment, File, FileFormat};
use serde::Deserialize;

/// The defaults, as the repository's own settings file states them.
const DEFAULTS: &str = include_str!("../settings.toml");
/// The settings file a deployment may give.
pub const SETTINGS_FILE: &str = "settings.toml";
/// The file a deployment overrides it with.
pub const LOCAL_SETTINGS_FILE: &str = "settings.local.toml";
/// The environment variable naming the settings folder.
pub const SETTINGS_FOLDER: &str = "BMO_DRIVE_SETTINGS";
/// What every environment variable that sets a key begins with.
pub const ENVIRONMENT_PREFIX: &str = "BMO_DRIVE";
/// The folder under the data root a deployment keeps its settings in.
pub const DEPLOYED_FOLDER: &str = "env";
/// The file in it naming this service's own settings.
pub const DEPLOYED_FILE: &str = "drive.toml";

/// Everything the service and its command are started with.
#[derive(Clone, Debug, Deserialize)]
pub struct Settings {
  pub server: Server,
  pub store: Store,
  pub node: Node,
  pub receiver: Receiver,
  pub accounts: Accounts,
  pub garage: Garage,
  pub share: Share,
  pub owners: Owners,
  pub console: Console,
  pub storage: Storage,
  pub quota: Quota,
  pub protect: Protect,
  pub office: Office,
}

/// The office engine's road to this service (`docs/files.md`, 「Office files」).
#[derive(Clone, Debug, Deserialize)]
pub struct Office {
  /// The address the engine reaches the WOPI routes at; an empty one is the server's own.
  pub callback: String,
}

/// The HTTP server.
#[derive(Clone, Debug, Deserialize)]
pub struct Server {
  /// Where the service answers.
  pub listen: SocketAddr,
  /// The service's bearer token, taken beside each unit's own key; an empty one lets no token in.
  pub token: String,
  /// The deployment's data root, where the unit's key and the other units' files stand; where empty,
  /// `BMO_DATA_DIR`, else the conventional one under the home.
  pub data_root: PathBuf,
}

/// The store the share links and the kept events stand in.
#[derive(Clone, Debug, Deserialize)]
pub struct Store {
  /// The SQLite file; a relative one is read from where the process starts.
  pub path: PathBuf,
}

/// The node service.
#[derive(Clone, Debug, Deserialize)]
pub struct Node {
  pub address: String,
  pub token: String,
}

/// The account service, the platform's relation store, asked who reaches what this service keeps (`docs/api.md`,
/// 「The account service」).
#[derive(Clone, Debug, Deserialize)]
pub struct Accounts {
  pub address: String,
  /// The server's token, which the relation routes take as a bearer.
  pub token: String,
  /// The file holding that token, read where `token` stands empty; none where empty.
  pub token_file: PathBuf,
}

impl Accounts {
  /// The bearer the relation routes take: `token` where it stands, else what `token_file` holds, else none.
  pub fn bearer(&self) -> Result<String, String> {
    if !self.token.trim().is_empty() || self.token_file.as_os_str().is_empty() {
      return Ok(self.token.trim().to_owned());
    }

    std::fs::read_to_string(&self.token_file)
      .map(|held| held.trim().to_owned())
      .map_err(|why| format!("accounts.token_file {} could not be read: {why}", self.token_file.display()))
  }
}

/// The receiver, which the hosted tool asks for the account a supervisor acts as (`docs/api.md`,
/// 「The hosted tool」). Nothing else this service does reaches it.
#[derive(Clone, Debug, Deserialize)]
pub struct Receiver {
  pub address: String,
  pub token: String,
}

/// This machine's Garage.
#[derive(Clone, Debug, Deserialize)]
pub struct Garage {
  /// Garage's own configuration file.
  pub config: PathBuf,
  /// The AWS profile Garage is reached through.
  pub profile: String,
}

/// The share links.
#[derive(Clone, Debug, Deserialize)]
pub struct Share {
  /// The address a link's page stands under: a link's `url` is it, a `/` and the token.
  pub address: String,
  /// Who the command records as a link's maker; none where empty.
  pub actor: String,
}

/// The owners requests act for (`docs/api.md`, 「Owners」).
#[derive(Clone, Debug, Deserialize)]
pub struct Owners {
  /// The owner key the command, the harness plugin and the MCP server act for where none is given; none where
  /// empty. It reaches what the account service's relations give that key, as any other key does.
  pub command: String,
}

/// The console bundle the service serves (`docs/api.md`, 「The console bundle」).
#[derive(Clone, Debug, Deserialize)]
pub struct Console {
  /// The console's token, the console's credential; an empty one lets no console in.
  pub token: String,
  /// The bundle's built folder; a relative one is read from where the process starts.
  pub folder: PathBuf,
}

/// What kind of location the BMO drive stands in (`docs/files.md`, 「The BMO drive」).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StorageKind {
  /// A root folder on this machine.
  Local,
  /// A root folder on a node of the node list.
  Node,
  /// A key prefix in a bucket of an S3 store.
  S3,
}

/// Where the BMO drive stands and how it is kept.
#[derive(Clone, Debug, Deserialize)]
pub struct Storage {
  pub kind: StorageKind,
  /// The root folder of the spaces, or the key prefix in the bucket.
  pub root: String,
  /// The node a `node` location stands on.
  pub node: String,
  /// The bucket of an `s3` location.
  pub bucket: String,
  /// The AWS profile an `s3` location is reached through.
  pub profile: String,
  /// How the storage is backed up, as the owner decided it; none where empty.
  pub backup: String,
}

/// The spaces' quotas.
#[derive(Clone, Debug, Deserialize)]
pub struct Quota {
  /// The quota of a space no quota was set for.
  pub default_bytes: u64,
}

/// Where the file viewer never changes anything (`docs/files.md`, 「Protected locations」).
#[derive(Clone, Debug, Deserialize)]
pub struct Protect {
  pub posix: PosixProtect,
  pub windows: WindowsProtect,
  pub garage: GarageProtect,
  pub local: LocalProtect,
}

/// A machine read by a POSIX shell.
#[derive(Clone, Debug, Deserialize)]
pub struct PosixProtect {
  /// The operating system's own folders.
  pub system: Vec<String>,
  /// Folders whose own entries are never changed.
  pub top: Vec<String>,
  /// Folders under the login's home.
  pub home: Vec<String>,
  /// Every entry of a folder under the home whose name begins with a word.
  pub home_named: Vec<HomeNamed>,
}

/// The entries of one folder under the home whose name begins with a word.
#[derive(Clone, Debug, Deserialize)]
pub struct HomeNamed {
  pub under: String,
  pub starting: String,
}

/// A Windows machine.
#[derive(Clone, Debug, Deserialize)]
pub struct WindowsProtect {
  /// The environment variables naming its protected folders.
  pub system: Vec<String>,
  /// Folders under the user's profile.
  pub home: Vec<String>,
}

/// This machine's Garage.
#[derive(Clone, Debug, Deserialize)]
pub struct GarageProtect {
  /// The words a protected bucket's name begins with.
  pub buckets_starting: Vec<String>,
}

/// This machine besides.
#[derive(Clone, Debug, Deserialize)]
pub struct LocalProtect {
  /// Further folders protected with everything in them.
  pub extra: Vec<PathBuf>,
}

impl Settings {
  /// The settings of this process: its settings folder, then its environment.
  pub fn load() -> Result<Self, SettingsError> {
    Self::read(&folder()?, None)
  }

  /// The settings read from `dir`, then from `environment` where it is given and from the process's own
  /// environment where it is not.
  pub fn read(dir: &Path, environment: Option<HashMap<String, String>>) -> Result<Self, SettingsError> {
    Self::layered(&[dir.join(SETTINGS_FILE), dir.join(LOCAL_SETTINGS_FILE)], environment)
  }

  /// The settings the hosted tool reads (`docs/api.md`, 「The hosted tool」): the defaults, then the data
  /// root's `env/drive.toml`, the deployment's own local settings, with the process's environment passed
  /// over: the host starts a tool with a clean one, and only the session record's variable names the data
  /// root.
  pub fn deployed(data_root: &Path) -> Result<Self, SettingsError> {
    let mut settings =
      Self::layered(&[data_root.join(DEPLOYED_FOLDER).join(DEPLOYED_FILE)], Some(HashMap::new()))?;

    settings.server.data_root = data_root.to_path_buf();

    Ok(settings)
  }

  /// The settings `file` alone gives over the defaults, the environment passed over: how a deployment's own
  /// settings file reads before a release starts on it.
  pub fn of_file(file: &Path) -> Result<Self, SettingsError> {
    Self::layered(&[file.to_path_buf()], Some(HashMap::new()))
  }

  /// The defaults, then each of `files` that stands, in order, then the environment.
  fn layered(
    files: &[PathBuf],
    environment: Option<HashMap<String, String>>,
  ) -> Result<Self, SettingsError> {
    // What the data root is read from: the environment given, else the process's own.
    let named = |name: &str| {
      match &environment {
        Some(given) => given.get(name).cloned(),
        None => std::env::var(name).ok(),
      }
      .filter(|value| !value.is_empty())
    };
    let data_root = named("BMO_DATA_DIR")
      .map(PathBuf::from)
      .or_else(|| named("HOME").map(|home| PathBuf::from(home).join(".local/share/bmo/data")));
    let environment = Environment::with_prefix(ENVIRONMENT_PREFIX)
      .prefix_separator("_")
      .separator("__")
      .try_parsing(true)
      .source(environment);
    let layers = files.iter().fold(
      Config::builder().add_source(File::from_str(DEFAULTS, FileFormat::Toml)),
      |layers, file| layers.add_source(File::from(file.as_path()).format(FileFormat::Toml).required(false)),
    );

    let mut settings: Self = layers.add_source(environment).build()?.try_deserialize()?;

    if settings.server.data_root.as_os_str().is_empty() {
      settings.server.data_root = data_root.unwrap_or_default();
    }

    Ok(settings)
  }
}

/// The settings folder: the one the environment names, else the folder above the one holding the binary,
/// a deployment's root; a refusal naming `BMO_DRIVE_SETTINGS` where neither is found.
pub fn folder() -> Result<PathBuf, SettingsError> {
  folder_of(std::env::var_os(SETTINGS_FOLDER), std::env::current_exe().ok())
}

/// The settings folder `named` gives where it is not empty, else the folder above the one holding `binary`.
pub fn folder_of(named: Option<OsString>, binary: Option<PathBuf>) -> Result<PathBuf, SettingsError> {
  if let Some(named) = named.filter(|named| !named.is_empty()) {
    return Ok(PathBuf::from(named));
  }

  binary
    .and_then(|binary| Some(binary.parent()?.parent()?.to_path_buf()))
    .ok_or(SettingsError::Folder)
}

/// Why the settings could not be read.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
  #[error("the settings could not be read: {0}")]
  Read(#[from] config::ConfigError),
  #[error(
    "no settings folder: {SETTINGS_FOLDER} is not set and the binary's own folder could not be found"
  )]
  Folder,
}
