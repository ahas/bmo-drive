//! The deployment's settings file an earlier install wrote, brought to what this release reads before the release
//! starts on it (`docs/api.md`, 「Settings an earlier install wrote」). Every relation this release asks goes to the
//! account service, and an install written before it was named leaves `[accounts]` out, so the deployment adds the
//! address and the token's file from what bmo-web's install writes for the units that ask it, and stops the flip
//! where they cannot be added or do not answer. The table of a peer now found by its slot is taken out.

use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Table, value};

use crate::clients::web::Web;
use crate::settings::Settings;

/// The table naming the account service.
pub const TABLE: &str = "accounts";
/// The key of the account service's address in bmo-web's environment file for the units that ask it.
pub const ADDRESS_VARIABLE: &str = "WEB_ADDRESS";
/// The environment file bmo-web's install writes for the units that ask it, beside the settings file.
pub const SERVICE_FILE: &str = "web.env";
/// The file bmo-web's install keeps its server's token in, beside the settings file.
pub const TOKEN_FILE: &str = "web.token";

/// The table no release reads any more.
const GONE: &str = "node";

/// What a settings file came to: the keys of `[accounts]` added, by name alone, and whether a retired table was
/// taken out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settled {
  pub added: Vec<&'static str>,
  pub dropped: bool,
}

/// Settles the settings file `file`, a link followed to the file it names: where `[accounts]` names no address,
/// adds the address `WEB_ADDRESS` holds in `service`, and where it holds neither a token nor a token's file, adds
/// `token_file`, the path of `token_file`, never the token itself. A changed file is written beside the old one
/// with its mode and read back as this release's settings before it replaces it; either way the result must name
/// the account service with a token that reads.
pub fn settle(file: &Path, service: &Path, token_file: &Path) -> Result<Settled, String> {
  let file =
    std::fs::canonicalize(file).map_err(|why| format!("{} could not be found: {why}", file.display()))?;
  let text =
    std::fs::read_to_string(&file).map_err(|why| format!("{} could not be read: {why}", file.display()))?;
  let mut document: DocumentMut =
    text.parse().map_err(|why| format!("{} does not read as TOML: {why}", file.display()))?;
  let dropped = document.remove(GONE).is_some();
  let accounts = document
    .entry(TABLE)
    .or_insert_with(|| Item::Table(Table::new()))
    .as_table_like_mut()
    .ok_or_else(|| format!("{} holds `{TABLE}` as no table; it is settled by hand", file.display()))?;
  let blank =
    |key: &str| accounts.get(key).and_then(Item::as_str).is_none_or(|held| held.trim().is_empty());
  let (no_address, no_token) = (blank("address"), blank("token") && blank("token_file"));
  let mut added = Vec::new();

  if no_address {
    accounts.insert("address", value(address_in(service)?));
    added.push("address");
  }
  if no_token {
    accounts.insert("token_file", value(token_path(token_file)?));
    added.push("token_file");
  }

  if added.is_empty() && !dropped {
    named(&file)?;
    return Ok(Settled::default());
  }

  replace(&file, &document.to_string())?;
  Ok(Settled { added, dropped })
}

/// The account service the settled file `file` names, asked once whether it answers its token: the settings it
/// reads as, its address and its bearer.
pub async fn answering(file: &Path) -> Result<(), String> {
  let (address, token) = named(file)?;

  Web::new(&address, &token).answers().await.map_err(|why| {
    format!("the account service {file} names does not answer: {why}", file = file.display())
  })
}

/// The address and the bearer `file` gives `[accounts]` once read as this release's settings, where both stand.
fn named(file: &Path) -> Result<(String, String), String> {
  let settings = Settings::of_file(file).map_err(|why| format!("{}: {why}", file.display()))?;
  let token = settings.accounts.bearer()?;

  if settings.accounts.address.trim().is_empty() || token.is_empty() {
    return Err(format!("{} names no account service with a token", file.display()));
  }
  Ok((settings.accounts.address, token))
}

/// The address `WEB_ADDRESS` holds in the environment file `service`.
fn address_in(service: &Path) -> Result<String, String> {
  let unread = |why: dotenvy::Error| format!("{} does not read: {why}", service.display());
  let mut address = None;

  for entry in dotenvy::from_path_iter(service).map_err(unread)? {
    let (key, held) = entry.map_err(unread)?;
    if key == ADDRESS_VARIABLE {
      address = Some(held);
    }
  }

  address
    .filter(|held| !held.trim().is_empty())
    .ok_or_else(|| format!("{} holds no {ADDRESS_VARIABLE}", service.display()))
}

/// The path of the token file `token_file`, where it holds a token.
fn token_path(token_file: &Path) -> Result<String, String> {
  let path = std::fs::canonicalize(token_file)
    .map_err(|why| format!("{} could not be found: {why}", token_file.display()))?;
  let held =
    std::fs::read_to_string(&path).map_err(|why| format!("{} could not be read: {why}", path.display()))?;

  if held.trim().is_empty() {
    return Err(format!("{} holds no token", path.display()));
  }
  path
    .to_str()
    .map(str::to_owned)
    .ok_or_else(|| format!("{} is no UTF-8 path", path.display()))
}

/// `text` written over `file`: beside it first with its mode, read back as settings naming the account service,
/// then renamed over it.
fn replace(file: &Path, text: &str) -> Result<(), String> {
  let fresh = beside(file, ".settled");
  let permissions = std::fs::metadata(file)
    .map_err(|why| format!("{} could not be read: {why}", file.display()))?
    .permissions();

  std::fs::write(&fresh, text).map_err(|why| format!("{} could not be written: {why}", fresh.display()))?;
  let done = std::fs::set_permissions(&fresh, permissions)
    .map_err(|why| format!("{} could not take the file's mode: {why}", fresh.display()))
    .and_then(|()| named(&fresh).map(drop))
    .and_then(|()| {
      std::fs::rename(&fresh, file)
        .map_err(|why| format!("{} could not be replaced: {why}", file.display()))
    });

  if done.is_err() {
    let _ = std::fs::remove_file(&fresh);
  }
  done
}

/// `file` with `suffix` added to its name.
fn beside(file: &Path, suffix: &str) -> PathBuf {
  let mut name = file.file_name().unwrap_or_default().to_os_string();

  name.push(suffix);
  file.with_file_name(name)
}

/// Takes out of the web console's environment the lines an earlier install wrote for this service, which the
/// console finds by its attachment; true where the file was written.
pub fn retire_console_lines() -> Result<bool, String> {
  let named = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
  let Some(data_root) =
    named("BMO_DATA_DIR").or_else(|| named("HOME").map(|home| home.join(".local/share/bmo/data")))
  else {
    return Err("neither BMO_DATA_DIR nor HOME is set".to_owned());
  };
  let link = data_root.join("env/web-console.env");
  let file = match std::fs::canonicalize(&link) {
    Ok(file) => file,
    Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(false),
    Err(why) => return Err(format!("{} cannot be found: {why}", link.display())),
  };
  let text =
    std::fs::read_to_string(&file).map_err(|why| format!("{} cannot be read: {why}", file.display()))?;
  let kept: String = text
    .split_inclusive('\n')
    .filter(|line| !line.starts_with("DRIVE_ADDRESS=") && !line.starts_with("DRIVE_TOKEN="))
    .collect();
  if kept == text {
    return Ok(false);
  }
  // Written beside it with its mode and put in its place, so the file is never read half written.
  let writing = file.with_extension("env.drive-writing");
  std::fs::copy(&file, &writing)
    .and_then(|_| std::fs::write(&writing, kept))
    .and_then(|()| std::fs::rename(&writing, &file))
    .map_err(|why| format!("{} cannot be written: {why}", file.display()))?;
  Ok(true)
}
