//! The harness plugin's MCP server, `bmo-drive mcp` (`docs/api.md`, 「The harness plugin」): the tools over
//! the service one client reaches, each call made through that client.

mod tools;

use bmo_app_mcp::{About, Server};
use schemars::generate::Contract;

use crate::client::DriveClient;
pub use tools::{DriveTool, READ_MOST, ToolFailure, tools};

/// What the server tells a harness of itself when it starts.
const INSTRUCTIONS: &str = "Reads and changes files across places: a machine's volumes, an S3-compatible \
  store and the volumes of other machines. List the places with drive_places first and name a place by its \
  name in every other tool. List a folder with drive_entries; read a file with drive_read and write one with \
  drive_write, the bytes in base64 and a long file read a part at a time; make a folder with drive_folder, \
  copy with drive_copy, rename or move with drive_move and delete with drive_delete; hand someone a download \
  link with drive_share. A refusal comes back as a tool error carrying the service's status, code and \
  sentence.";

/// Serves the tools on standard input and output until the harness ends the session.
pub async fn serve(client: DriveClient) -> Result<(), String> {
  let about = About {
    name: "bmo-drive",
    version: crate::VERSION,
    instructions: INSTRUCTIONS,
    input: || Contract::Serialize,
    output: || Contract::Serialize,
    missing: |name| format!("There is no tool {name}."),
  };

  bmo_app_mcp::serve(Server::new(about, client, tools())).await
}
