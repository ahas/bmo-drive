//! The deployment's settings file an earlier install wrote, settled before the flip (docs/api.md, 「Settings an
//! earlier install wrote」): a copy of a file holding no `[accounts]` gains the account service's address and its
//! token's file, by path, a table no release reads is taken out, every other one kept as written; a settled file is left as it stands; and a file that
//! cannot be settled is left untouched.

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use bmo_drive::settings::Settings;
use bmo_drive::settle::{SERVICE_FILE, TOKEN_FILE, answering, settle};

use crate::standins::{WEB_TOKEN, stand_relations};
use crate::support;

/// The shape an install written before `[accounts]` was read leaves: no `[accounts]`, keys no release reads any
/// longer, and `[receiver]` last, so a table appended carelessly would fall under it.
const EARLIER: &str = r#"[server]
listen = "127.0.0.1:13110"
token = "service-token"

[store]
path = "drive.db"

[share]
address = "http://localhost:3000/files/share"
actor = "tester"

[owners]
administrator = "1"

[storage]
kind = "local"
root = "spaces"
backup = ""

[console]
token = "console-token"

[agency]
address = "http://127.0.0.1:9"
token_file = "agency.token"

[receiver]
address = "http://127.0.0.1:9"
token = "receiver-token"
"#;

/// A folder of its own for one test, holding bmo-web's environment file and token file beside `drive.toml`, the
/// copy of an earlier install's settings, and the release's link to it.
fn scratch(name: &str, address: &str) -> PathBuf {
  let folder = support::scratch(&format!("settle-{name}"));
  std::fs::create_dir_all(folder.join("env")).expect("the scratch folder is made");
  std::fs::create_dir_all(folder.join("release")).expect("the release folder is made");

  let env = folder.join("env");
  std::fs::write(env.join("drive.toml"), EARLIER).expect("the settings are written");
  std::fs::set_permissions(env.join("drive.toml"), std::fs::Permissions::from_mode(0o600))
    .expect("the settings take their mode");
  std::fs::write(
    env.join(SERVICE_FILE),
    format!("PORT=3240\nWEB_ADDRESS={address}\nWEB_TOKEN={WEB_TOKEN}\n"),
  )
  .expect("the service file is written");
  std::fs::write(env.join(TOKEN_FILE), format!("{WEB_TOKEN}\n")).expect("the token file is written");
  symlink(env.join("drive.toml"), folder.join("release/settings.local.toml"))
    .expect("the release links it");

  folder
}

fn settled_in(folder: &Path) -> Result<bmo_drive::settle::Settled, String> {
  let env = folder.join("env");

  settle(
    &folder.join("release/settings.local.toml"),
    &env.join(SERVICE_FILE),
    &env.join(TOKEN_FILE),
  )
}

#[test]
fn a_file_with_no_accounts_gains_the_address_and_the_tokens_file_and_keeps_the_rest() {
  let folder = scratch("gains", "http://127.0.0.1:3240");
  let file = folder.join("env/drive.toml");

  let first = settled_in(&folder).expect("the file settles");
  assert_eq!(first.added, ["address", "token_file"]);

  let link =
    std::fs::symlink_metadata(folder.join("release/settings.local.toml")).expect("the link stands");
  assert!(
    link.file_type().is_symlink(),
    "the link is left a link and the file it names is written"
  );
  let mode = std::fs::metadata(&file).expect("the file stands").permissions().mode() & 0o777;
  assert_eq!(mode, 0o600, "the file keeps its mode");
  assert!(!folder.join("env/drive.toml.settled").exists(), "nothing is left beside it");

  let text = std::fs::read_to_string(&file).expect("the file reads");
  assert!(text.starts_with(EARLIER), "every table stands as written:\n{text}");
  assert!(!text.contains(WEB_TOKEN), "the token is named by its file, never copied:\n{text}");

  let read: toml::Table = text.parse().expect("the file is TOML");
  let accounts = read["accounts"].as_table().expect("accounts is a table of its own");
  let receiver = read["receiver"].as_table().expect("receiver stands");
  assert!(
    !receiver.contains_key("accounts") && receiver.len() == 2,
    "nothing fell under the last table"
  );
  let token_file =
    std::fs::canonicalize(folder.join("env").join(TOKEN_FILE)).expect("the token file stands");
  assert_eq!(accounts["token_file"].as_str(), Some(token_file.to_str().expect("a UTF-8 path")));

  let settings = Settings::of_file(&file).expect("the release reads it");
  assert_eq!(settings.accounts.address, "http://127.0.0.1:3240");
  assert_eq!(settings.accounts.bearer().expect("the token reads"), WEB_TOKEN);
  assert_eq!(settings.receiver.token, "receiver-token");

  let again = settled_in(&folder).expect("a settled file settles");
  assert!(again.added.is_empty(), "a settled file gains nothing");
  assert_eq!(
    std::fs::read_to_string(&file).expect("the file reads"),
    text,
    "and is left as it stands"
  );
}

#[test]
fn a_retired_table_goes_from_a_file_that_is_otherwise_settled() {
  let folder = scratch("retired", "http://127.0.0.1:3240");
  let file = folder.join("env/drive.toml");
  let named =
    format!("{EARLIER}\n[accounts]\naddress = \"http://127.0.0.1:4000\"\ntoken = \"{WEB_TOKEN}\"\n");
  std::fs::write(&file, format!("{named}\n[node]\naddress = \"a\"\ntoken = \"t\"\n"))
    .expect("the settings are written");

  let settled = settled_in(&folder).expect("the file settles");

  assert!(settled.dropped && settled.added.is_empty());
  assert_eq!(std::fs::read_to_string(&file).expect("the file reads"), named);
}

#[test]
fn a_file_naming_the_account_service_keeps_its_own_token() {
  let folder = scratch("named", "http://127.0.0.1:3240");
  let file = folder.join("env/drive.toml");
  let named =
    format!("{EARLIER}\n[accounts]\naddress = \"http://127.0.0.1:4000\"\ntoken = \"{WEB_TOKEN}\"\n");
  std::fs::write(&file, &named).expect("the settings are written");

  assert!(settled_in(&folder).expect("the file settles").added.is_empty());
  assert_eq!(std::fs::read_to_string(&file).expect("the file reads"), named);
}

/// What a case does to bmo-web's files beside the settings.
type Spoil = fn(&Path);

#[test]
fn a_file_that_cannot_be_settled_is_left_untouched() {
  let cases: [(&str, Spoil); 3] = [
    ("no-address", |env| {
      std::fs::write(env.join(SERVICE_FILE), "PORT=3240\n").expect("the service file is written");
    }),
    ("no-token-file", |env| {
      std::fs::remove_file(env.join(TOKEN_FILE)).expect("the token file goes");
    }),
    ("empty-token-file", |env| {
      std::fs::write(env.join(TOKEN_FILE), "\n").expect("the token file is emptied");
    }),
  ];

  for (name, spoil) in cases {
    let folder = scratch(name, "http://127.0.0.1:3240");
    spoil(&folder.join("env"));

    assert!(settled_in(&folder).is_err(), "{name}");
    assert_eq!(
      std::fs::read_to_string(folder.join("env/drive.toml")).expect("the file reads"),
      EARLIER,
      "{name}"
    );
  }
}

#[tokio::test]
async fn the_settled_file_is_asked_whether_the_account_service_answers_its_token() {
  let (address, _) = stand_relations(&[]).await;
  let folder = scratch("answers", &address);
  settled_in(&folder).expect("the file settles");

  answering(&folder.join("env/drive.toml"))
    .await
    .expect("the account service answers the token");

  std::fs::write(folder.join("env").join(TOKEN_FILE), "another-token\n")
    .expect("the token file is written");
  assert!(
    answering(&folder.join("env/drive.toml")).await.is_err(),
    "a token it refuses stops the flip"
  );
}

#[tokio::test]
async fn the_command_names_the_keys_it_added_and_never_a_value() {
  let (address, _) = stand_relations(&[]).await;
  let folder = scratch("command", &address);

  let ran = tokio::process::Command::new(env!("CARGO_BIN_EXE_bmo-drive"))
    .args(["settle-settings", "--file"])
    .arg(folder.join("release/settings.local.toml"))
    .env("BMO_DATA_DIR", &folder)
    .kill_on_drop(true)
    .output()
    .await
    .expect("the command runs");
  let said = format!("{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));

  assert!(ran.status.success(), "{said}");
  assert!(said.contains("accounts.address, accounts.token_file"), "{said}");
  assert!(
    !said.contains(WEB_TOKEN) && !said.contains("receiver-token"),
    "no value is said:\n{said}"
  );
}
