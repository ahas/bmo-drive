//! The console face the service serves (`docs/api.md`, 「The console face」), through bmo-chat's
//! `bmo-console-face`: the drive's declaration of the manifest fields it decides, over the bundle build's folder,
//! guarded by the console's credential or the key of the console the account service answers for.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use bmo_console_face::{BundleFolder, Call, Console, ConsoleCredential, ConsoleFace, ConsoleFaceError};
use serde_json::{Value, json};

use crate::access::EDITOR;
use crate::callers::CONSOLE;
use crate::clients::web::Web;
use crate::settings::Settings;

/// The manifest fields the drive decides, as bmo-ui's console plugin contract names them.
pub const DECLARATION: &str = include_str!("console.json");

// What the bundle's build writes into its folder.
const MODULE_FILE: &str = "bundle.js";
const STYLESHEET_FILE: &str = "bundle.css";
const WORDS_FILE: &str = "words.json";

/// The console calling under a key of its own: the unit whose key holds `editor` on the console's standing.
struct KeyedConsole {
  web: Web,
  /// The service's own token, which is no unit's key and is never asked about.
  token: String,
}

#[async_trait]
impl Console for KeyedConsole {
  async fn admits(&self, key: &str, _call: &Call<'_>) -> bool {
    key != self.token && self.web.caller_holds(key, EDITOR, CONSOLE, None).await.unwrap_or(false)
  }
}

/// The face over the bundle built into `folder`, guarded by `credential`, or why it cannot be served.
pub fn face(folder: &Path, credential: ConsoleCredential) -> Result<ConsoleFace, ConsoleFaceError> {
  let bundle = BundleFolder::new(folder, MODULE_FILE, WORDS_FILE).with_stylesheet(STYLESHEET_FILE);

  ConsoleFace::new(DECLARATION, &bundle, credential)
}

/// The face the settings stand, or why none stands: no console credential set, or a bundle the face refuses.
pub fn face_of(settings: &Settings, web: &Web) -> Result<ConsoleFace, String> {
  if settings.console.token.is_empty() {
    return Err("no console credential is set".to_owned());
  }

  let keyed = KeyedConsole {
    web: web.clone(),
    token: settings.server.token.clone(),
  };
  let credential = ConsoleCredential::new(&settings.console.token).with_console(Arc::new(keyed));

  face(&settings.console.folder, credential).map_err(|why| why.to_string())
}

/// How a console reaches the service, as a deployment's console probe asks for it (`docs/api.md`, 「The command」):
/// the base address the settings name, the console's credential and the service token, which the face refuses.
pub fn reach(settings: &Settings) -> Value {
  json!({
    "address": format!("http://{}", settings.server.listen),
    "consoleToken": settings.console.token,
    "token": settings.server.token,
  })
}
