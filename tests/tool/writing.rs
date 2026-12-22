//! What a writing entry reads of this machine, and one person's changes over the real routes.

use bmo_drive::tool::answer;
use serde_json::json;

use super::standins::{
  OUTSIDE, OWN, PLAN, Paths, SECOND, Turn, WRITE_MOST, asked, call, held_object, lines, machine_path,
  own_file, paths, record, refusal_text, scratch_service, stand_ins, stand_ins_as,
};

#[tokio::test]
async fn a_write_refuses_a_relative_path_a_folder_and_a_file_past_one_call() {
  let (asked, root) = stand_ins_as("write-refusals", Turn::Own, Paths::Open).await;

  std::fs::create_dir_all(root.join("machine").join("afolder")).expect("a folder stands to be named");

  let big = root.join("machine").join("big.bin");

  std::fs::File::create(&big)
    .expect("a large file is made")
    .set_len(WRITE_MOST + 1)
    .expect("and holds its length");

  for (where_from, says) in [
    ("machine/standing.bin", "must name a file from its root"),
    ("nowhere.bin", "must name a file from its root"),
  ] {
    let why = refusal_text(
      &answer(&call(
        &root,
        "drive_write",
        "u60",
        json!({ "placeName": "drive", "entryPath": "a.md", "readFrom": where_from }),
      ))
      .await,
    );

    assert!(why.contains(says), "{where_from}: {why}");
  }

  let absent = root.join("nowhere.bin");
  let folder = root.join("machine").join("afolder");

  for (where_from, says) in [
    (absent.clone(), "there is no file to write at"),
    (folder.clone(), "is not a file that can be written"),
    (big.clone(), "past what one call writes"),
  ] {
    let why = refusal_text(
      &answer(&call(
        &root,
        "drive_write",
        "u60",
        json!({ "placeName": "drive", "entryPath": "a.md", "readFrom": where_from }),
      ))
      .await,
    );

    assert!(why.contains(says), "{says}: {why}");
  }

  let seen = record(&asked);

  assert_eq!(seen.acting.len(), 5, "each call judged the person first");
  assert!(seen.service.is_empty(), "no refusal sent a change: {:?}", seen.service);
}

#[tokio::test]
async fn a_write_reads_its_file_within_the_account_s_own_ground_alone() {
  for (name, paths) in [("write-closed", Paths::Closed), ("write-unstated", Paths::Unstated)] {
    let (asked, root) = stand_ins_as(name, Turn::Own, paths).await;

    // A file standing on the machine and one standing nowhere answer the same words, and nothing is sent.
    for read_from in [machine_path(&root), root.join("nowhere.bin")] {
      let why = refusal_text(
        &answer(&call(
          &root,
          "drive_write",
          "u61",
          json!({ "placeName": "drive", "entryPath": "a.md", "readFrom": read_from }),
        ))
        .await,
      );

      assert_eq!(why, format!("{} could not be read: {OUTSIDE}", read_from.display()), "{name}");
    }

    let seen = record(&asked);

    assert_eq!(seen.acting.len(), 2, "{name}: each call asked the receiver");
    assert!(seen.service.is_empty(), "{name}: a refused path sent nothing: {:?}", seen.service);
  }

  // A file of the person's own ground goes into their place, carried as their own.
  let (asked, root) = stand_ins("write-own", Turn::Own).await;
  let file = held_object(
    &answer(&call(
      &root,
      "drive_write",
      "u61",
      json!({ "placeName": "drive", "entryPath": "own.md", "readFrom": own_file(&root) }),
    ))
    .await,
  );

  assert!(file["path"].as_str().expect("an entry names its path").contains("own.md"), "{file}");

  let seen = record(&asked);

  assert_eq!(seen.service.len(), 1, "one call of the route wrote the file");
  assert_eq!(seen.service[0].body, OWN.as_bytes(), "the bytes of the person's own file");
  assert_eq!(seen.service[0].owner, SECOND, "carried as that person's own");
}

#[tokio::test]
async fn one_person_makes_writes_moves_copies_shares_and_deletes_their_own_files() {
  let (root, first, second) = scratch_service("writing").await;

  // The file the person has their supervisor write into their drive.
  let from = machine_path(&root);

  std::fs::write(&from, PLAN.as_bytes()).expect("a file stands to be written");

  let made = held_object(
    &asked(&root, "drive_folder", "u60", json!({ "placeName": "drive", "path": "notes" })).await,
  );

  assert_eq!(made["kind"], json!("folder"), "the folder as the service answered it");
  assert_eq!(made["path"], json!("notes"));

  let wrote = held_object(
    &asked(
      &root,
      "drive_write",
      "u60",
      json!({ "placeName": "drive", "entryPath": "notes/plan.md", "readFrom": from }),
    )
    .await,
  );

  assert_eq!(wrote["byteCount"], json!(PLAN.len()), "the service kept what the file held");

  let opened = first
    .content("drive", "notes/plan.md", &bmo_drive::wire::ContentQuery::default(), None)
    .await
    .expect("the written file reads back");

  assert_eq!(opened.bytes().await.expect("its bytes"), PLAN.as_bytes());

  let moved = held_object(
    &asked(
      &root,
      "drive_move",
      "u60",
      json!({ "placeName": "drive", "entryPath": "notes/plan.md", "path": "notes/week.md" }),
    )
    .await,
  );

  assert_eq!(moved["path"], json!("notes/week.md"), "the entry stands where it was moved to");

  // The folder the entries arrive in stands first: a copy does not make one.
  held_object(
    &asked(&root, "drive_folder", "u60", json!({ "placeName": "drive", "path": "archive" })).await,
  );

  let copied = held_object(
    &asked(
      &root,
      "drive_copy",
      "u60",
      json!({ "placeName": "drive", "paths": ["notes/week.md"], "to": "archive" }),
    )
    .await,
  );

  assert_eq!(copied["items"].as_array().expect("what arrived").len(), 1, "one entry arrived");

  let shared = held_object(
    &asked(&root, "drive_share", "u60", json!({ "placeName": "drive", "path": "notes/week.md" })).await,
  );

  assert!(
    shared["url"]
      .as_str()
      .expect("a link address")
      .ends_with(&format!("/{}", shared["token"].as_str().expect("its own token"))),
    "the link's address holds its token: {shared}"
  );
  assert_eq!(
    first
      .shares(&bmo_drive::wire::SharesQuery::default())
      .await
      .expect("the person's links")
      .items
      .len(),
    1,
    "the standing link is the person's own"
  );

  let deleted = lines(
    &asked(
      &root,
      "drive_delete",
      "u60",
      json!({ "placeName": "drive", "entryPath": "notes/week.md" }),
    )
    .await,
  );

  assert!(deleted.contains("is deleted"), "the lines say it is gone: {deleted}");

  let stood = paths(&first).await;

  assert!(stood.iter().any(|path| path == "archive"), "what was copied stands: {stood:?}");

  let gone = first
    .entry("drive", "notes/week.md")
    .await
    .expect_err("the deleted entry answers nothing");

  assert_eq!(gone.code(), Some("not-found"), "nothing of it is kept");

  // Another person's write from a file outside their own ground is refused outright, and their own space stays
  // empty.
  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_write",
      "u61",
      json!({ "placeName": "drive", "entryPath": "a.md", "readFrom": from }),
    ))
    .await,
  );

  assert!(why.ends_with(OUTSIDE), "the ground's one refusal: {why}");
  assert!(paths(&second).await.is_empty(), "and nothing of theirs was written");
}
