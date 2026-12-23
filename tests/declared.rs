//! What the drive declares to the account service: its own `relations.toml` read, the lines held to the drive's
//! own namespace and to the subjects a declaration may name, the declaration made under the drive's key, asked
//! again while the account service fails and given up where it refuses (`docs/api.md`, 「Who calls」).

use std::time::Duration;

use bmo_drive::declared::{declare, lines};

use crate::support::{KEY_OWN, Stand, keep_key, scratch, settings, stand_accounts};

#[test]
fn every_line_stands_in_the_drives_own_namespace_with_a_subject_a_declaration_may_name() {
  let lines = lines().expect("relations.toml reads");

  assert!(!lines.is_empty());

  for line in &lines {
    // What it asks on another's object the account service judges (bmo-app-sdk's docs/attach.md).
    if !line.object.starts_with("drive/") {
      assert_eq!(line.subject, "service:drive", "{}", line.object);
      continue;
    }
    let (namespace, rest) = line.object.split_once('/').expect("an object is <namespace>/<kind>:<id>");
    let (_, id) = rest.split_once(':').expect("an object is <namespace>/<kind>:<id>");
    let subject = line.subject.as_str();
    let service = subject.strip_prefix("service:").is_some_and(|name| !name.is_empty());

    assert_eq!(namespace, "drive", "{}", line.object);
    assert!(!line.why.trim().is_empty(), "{} has no why", line.object);
    assert!(service || ["public:anyone", "user:*", "system:root"].contains(&subject), "{subject}");

    if id == "*" {
      assert!(
        ["viewer", "editor", "member", "act_for"].contains(&line.relation.as_str()),
        "{}",
        line.object
      );
    }
    if line.relation == "act_for" {
      assert!(service && line.object == "drive/user:*", "{subject} {}", line.object);
    }
  }
}

#[tokio::test]
async fn the_drive_declares_its_lines_under_its_key_asking_again_while_the_account_service_fails() {
  let folder = scratch("declared-declare");
  let (accounts, stood) = stand_accounts().await;

  keep_key(&folder, KEY_OWN);
  stood.lock().unwrap().declare_answers.extend([503, 500]);

  declare(
    &settings(
      &folder,
      Stand {
        accounts: &accounts,
        node: "http://[::1]:9",
        ..Default::default()
      },
    ),
    Duration::ZERO,
  )
  .await
  .expect("the third ask is taken");

  let stood = stood.lock().unwrap();

  assert_eq!((stood.declare_calls, stood.declared.len()), (3, 1));
  assert_eq!(stood.declared[0].0, "drive");
  assert_eq!(stood.declared[0].1.len(), lines().unwrap().len());
}

#[tokio::test]
async fn a_refused_declaration_and_a_drive_with_no_key_ask_no_further() {
  let folder = scratch("declared-refused");
  let (accounts, stood) = stand_accounts().await;
  let settings = settings(
    &folder,
    Stand {
      accounts: &accounts,
      node: "http://[::1]:9",
      ..Default::default()
    },
  );

  assert!(declare(&settings, Duration::ZERO).await.is_err_and(|why| why.contains("key")));
  assert_eq!(stood.lock().unwrap().declare_calls, 0);

  keep_key(&folder, KEY_OWN);
  stood.lock().unwrap().declare_answers.push_back(400);

  assert!(declare(&settings, Duration::ZERO).await.is_err_and(|why| why.contains("400")));
  assert_eq!(stood.lock().unwrap().declare_calls, 1);
}
