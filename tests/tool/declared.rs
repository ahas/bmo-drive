//! The tool as it is set up: the manifest, the schemas, the manual and the entries held to one another.

use std::path::Path;

use bmo_drive::tool::{answer, entries, entry_faults, full_name, held};
use serde_json::json;

use super::standins::{ENDING, READING, Turn, sorted, stand_ins};

#[tokio::test]
async fn a_call_for_an_entry_this_tool_does_not_answer_says_so() {
  let (_asked, root) = stand_ins("unknown", Turn::Own).await;
  let mut handed = json!({ "holderName": "u60" });

  handed["variables"] = json!({ "BMO_DATA_DIR": root.to_string_lossy() });

  let result = answer(
    &json!({ "protocol": 1, "kind": "call", "entry": "bmo/not_here", "session": handed }).to_string(),
  )
  .await;

  assert_eq!(result["isError"], json!(true));
  assert_eq!(
    result["content"][0]["text"],
    json!("ERROR: no entry of this tool is named bmo/not_here"),
    "a name the tool answers nothing under is the tool's own failure, not the caller's"
  );

  // A call of another kind, or of another protocol, answers the same way.
  for wrong in [
    json!({ "protocol": 2, "kind": "call", "entry": "bmo/drive_places", "session": handed }),
    json!({ "protocol": 1, "kind": "describe", "entry": "bmo/drive_places", "session": handed }),
  ] {
    let result = answer(&wrong.to_string()).await;

    assert!(
      result["content"][0]["text"]
        .as_str()
        .expect("a sentence")
        .starts_with("ERROR: this tool answers a protocol 1 call"),
      "{wrong}"
    );
  }
}

#[tokio::test]
async fn a_call_handed_no_data_root_says_the_tool_is_not_set_up() {
  let result = answer(
    &json!({
      "protocol": 1, "kind": "call", "entry": "bmo/drive_places",
      "session": { "holderName": "u60", "variables": {} },
    })
    .to_string(),
  )
  .await;

  assert_eq!(result["isError"], json!(true));
  assert!(
    result["content"][0]["text"]
      .as_str()
      .expect("a sentence")
      .contains("names no data root"),
    "the tool's own failure is named as such: {}",
    result["content"][0]["text"]
  );
}

#[test]
fn every_entry_the_manifest_declares_is_answered_and_its_schemas_stand_beside_it() {
  let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools").join(bmo_drive::tool::TOOL);
  let kept =
    |file: &str| std::fs::read_to_string(folder.join(file)).unwrap_or_else(|why| panic!("{file}: {why}"));
  let manifest: toml::Value = toml::from_str(&kept("tool.toml")).expect("the manifest reads");
  let tool = manifest["tool"].as_table().expect("the manifest names its tool");

  assert_eq!(tool["name"].as_str(), Some(bmo_drive::tool::TOOL), "the tool is named for its folder");
  assert_eq!(tool["protocol"].as_integer(), Some(1), "the host's call protocol");

  let declared = manifest["entry"].as_array().expect("the manifest declares its entries");

  assert!(entry_faults().is_empty(), "no entry is registered twice");
  assert_eq!(
    sorted(
      declared
        .iter()
        .map(|entry| entry["name"].as_str().expect("an entry names itself").to_owned())
    ),
    sorted(entries().map(|entry| entry.name().to_owned())),
    "the manifest declares every entry the executable answers, and no other"
  );

  for declared in declared {
    let name = declared["name"].as_str().expect("an entry names itself");
    let entry = held(&full_name(name)).unwrap_or_else(|| panic!("{name}: declared and answering nothing"));

    assert_eq!(
      declared["namespace"].as_str(),
      Some(bmo_drive::tool::NAMESPACE),
      "{name}: its namespace"
    );
    assert!(
      declared["capabilities"].as_array().is_some_and(|held| held.len() == 1),
      "{name}: a supervisor's record holds the one capability it asks"
    );
    assert!(
      declared["description"].as_str().is_some_and(|line| !line.is_empty()),
      "{name} says what it does"
    );

    let hint = |key: &str| {
      declared
        .get("hints")
        .and_then(toml::Value::as_table)
        .and_then(|hints| hints.get(key))
        .and_then(toml::Value::as_bool)
    };

    assert_eq!(
      hint("read_only").unwrap_or(false),
      READING.contains(&name),
      "{name}: a reading entry marks `read_only` for `call`, a changing one leaves it out for `act`"
    );
    assert_eq!(
      hint("destructive").unwrap_or(false),
      ENDING.contains(&name),
      "{name}: only ending an entry for good, or handing it out under a link, carries the destructive hint"
    );
    assert_eq!(
      hint("open_world"),
      Some(true),
      "{name}: a place may stand on a node or in an object store, off this machine"
    );

    let schemas = entry.schemas();
    let input = declared["input"].as_str().expect("an entry names its input schema");

    assert_eq!(
      kept(input),
      schemas.input,
      "cargo run --example tool_schemas writes {name}'s input again"
    );
    assert!(
      schemas.input.contains("\"additionalProperties\": false"),
      "{name}: an argument the entry does not name is refused, so none can name a person"
    );

    match (declared.get("output").and_then(toml::Value::as_str), schemas.output) {
      (Some(file), Some(written)) => assert_eq!(kept(file), written, "{name}'s output schema"),
      (None, None) => {}
      (Some(file), None) => panic!("{name}: the manifest names {file}, the entry answers no object"),
      (None, Some(_)) => panic!("{name}: the entry answers an object the manifest does not name"),
    }

    let manual = declared["manual"].as_str().expect("an entry names its manual");

    assert!(!manual.contains(".."), "{manual}: a manual stands inside the tool's folder");
    assert!(folder.join(manual).is_file(), "{name}: the manual it names stands beside the manifest");
    assert!(
      kept("manual.md").contains(&format!("`{name}`")),
      "{name}: the manual says what the entry takes and answers"
    );
  }
}
