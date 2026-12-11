//! The settings folder: where neither the environment nor the binary's place names one, the start is refused
//! naming `BMO_DRIVE_SETTINGS`.

use std::ffi::OsString;
use std::path::PathBuf;

use bmo_drive::settings::{SETTINGS_FOLDER, SettingsError, folder_of};

#[test]
fn no_settings_folder_is_refused_naming_the_variable() {
  for named in [None, Some(OsString::new())] {
    let refused = folder_of(named, None).unwrap_err();

    assert!(matches!(refused, SettingsError::Folder));
    assert!(refused.to_string().contains(SETTINGS_FOLDER), "{refused}");
  }

  let root = Some(PathBuf::from("/"));

  assert!(matches!(folder_of(None, root), Err(SettingsError::Folder)));
}

#[test]
fn the_named_folder_stands_before_the_binarys_place() {
  let binary = Some(PathBuf::from("/deploy/bin/bmo-drive"));

  assert_eq!(
    folder_of(Some(OsString::from("/named")), binary.clone()).unwrap(),
    PathBuf::from("/named")
  );
  assert_eq!(folder_of(None, binary).unwrap(), PathBuf::from("/deploy"));
}
