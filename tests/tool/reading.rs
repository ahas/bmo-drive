//! What a reading entry answers, the paths of this machine it may write to, and what another person shares.

use bmo_drive::tool::answer;
use bmo_drive::wire::{FolderRequest, WriteQuery};
use serde_json::{Value, json};

use super::standins::{
  BOUND, FIRST, NOT_TEXT, OTHER_PLAN, OUTSIDE, PLAN, Paths, SECOND, Turn, call, grounds_of, held_object,
  lines, machine_path, record, refusal_text, scratch_service, shared_with_second, stand_ins, stand_ins_as,
};

#[tokio::test]
async fn the_places_are_read_as_the_person_holds_them() {
  let (_asked, root) = stand_ins_as("places", Turn::Own, Paths::Open).await;

  // The account reaching this machine's node sees this machine's places beside its drive.
  let places = held_object(&answer(&call(&root, "drive_places", "u60", json!({}))).await);
  let named = places["items"]
    .as_array()
    .expect("a page of places")
    .iter()
    .map(|place| place["name"].as_str().expect("a place names itself").to_owned())
    .collect::<Vec<_>>();

  assert_eq!(named, ["drive", "volume:/data", "garage"], "the places stand in their one order");
  assert_eq!(places["items"][2]["reasonCode"], json!("garage-config-unreadable"));

  let read = lines(&answer(&call(&root, "drive_places", "u60", json!({}))).await);

  assert!(read.contains("drive  drive  drive  4000000 bytes free"), "a place as a line: {read}");
  assert!(read.contains("cannot be opened now: Garage"), "why a place cannot be opened: {read}");

  let paged = lines(&answer(&call(&root, "drive_places", "u60", json!({ "after": 3, "limit": 1 }))).await);

  assert!(
    paged.contains("ask again with after set to 4 for the next places"),
    "the cursor a page names is the count to ask again with: {paged}"
  );

  // An ordinary person reaches their own drive alone, and the machine's places answer them the route's 403.
  let mine = held_object(&answer(&call(&root, "drive_places", "u61", json!({}))).await);

  assert_eq!(mine["items"].as_array().expect("a page").len(), 1, "one place is theirs");
  assert_eq!(mine["items"][0]["name"], json!("drive"));

  let why = refusal_text(&answer(&call(&root, "drive_places", "u61", json!({ "nodeName": "pc" }))).await);

  assert!(why.contains("the drive service answered 403 forbidden"), "{why}");
  assert!(why.contains("holds editor on agency/node:pc"), "who may is said: {why}");
  assert!(why.contains("Next: Ask the node's owner"), "what next is said: {why}");
}

#[tokio::test]
async fn a_folder_lists_its_entries_with_the_paths_that_open_them() {
  let (asked, root) = stand_ins("entries", Turn::Own).await;
  let result = answer(
    &call(&root, "drive_entries", "u60", json!({ "placeName": "drive", "path": "notes", "sort": "changedAt", "order": "desc", "folders": true, "fresh": true })),
  )
  .await;
  let read = lines(&result);
  let page = held_object(&result);

  assert!(read.starts_with("2 of 7 entries of drive notes"), "the head line: {read}");
  assert!(read.contains("notes  folder  link to ../linked"), "where a link leads: {read}");
  assert!(
    read.contains("notes/plan.md  file  21 bytes"),
    "an entry named by the path that opens it: {read}"
  );
  assert_eq!(page["totalCount"], json!(7), "the folder's whole count stands beside the page");
  assert_eq!(page["items"][1]["path"], json!("notes/plan.md"));

  let asked_with = &record(&asked).service[0].line;

  for naming in ["path=notes", "sort=changedAt", "order=desc", "folders=true", "fresh=true"] {
    assert!(asked_with.contains(naming), "the route is asked as the call named it: {asked_with}");
  }

  let paged = lines(
    &answer(&call(
      &root,
      "drive_entries",
      "u60",
      json!({ "placeName": "drive", "after": 2, "limit": 1 }),
    ))
    .await,
  );

  assert!(
    paged.contains("ask again with after set to 3 for the next entries"),
    "the page's cursor is a count of what was read: {paged}"
  );

  // The place's top is the path left out, and says so in its own line.
  let top = lines(&answer(&call(&root, "drive_entries", "u60", json!({ "placeName": "drive" }))).await);

  assert!(top.starts_with("2 of 7 entries of drive (top)"), "the place's top: {top}");
}

#[tokio::test]
async fn a_small_text_file_is_answered_as_its_text() {
  let (_asked, root) = stand_ins("text", Turn::Own).await;
  let result = answer(&call(
    &root,
    "drive_read",
    "u60",
    json!({ "placeName": "drive", "entryPath": "notes/plan.md" }),
  ))
  .await;
  let read = lines(&result);
  let file = held_object(&result);

  assert!(
    read.contains(&format!("drive:notes/plan.md  {} bytes", PLAN.len())),
    "the head line: {read}"
  );
  assert!(read.ends_with(PLAN), "the text stands in the reading too: {read}");
  assert_eq!(file["text"], json!(PLAN));
  assert_eq!(file["truncated"], json!(false));
  assert_eq!(file["byteCount"], json!(PLAN.len()));
  assert_eq!(file["name"], json!("plan.md"), "the path's last name");
  assert_eq!(file["savedTo"], Value::Null, "nothing was written of this machine");
  assert_eq!(file["savedBytes"], Value::Null);

  // An empty file is text holding nothing, not a failure.
  let empty = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "empty.txt" }),
    ))
    .await,
  );

  assert_eq!(empty["text"], json!(""), "an empty file answers its empty text");
  assert_eq!(empty["truncated"], json!(false));
}

#[tokio::test]
async fn a_longer_text_is_answered_to_the_bound_and_says_so() {
  let (_asked, root) = stand_ins("long", Turn::Own).await;
  let whole = BOUND + 8_000;
  let result = answer(&call(
    &root,
    "drive_read",
    "u60",
    json!({ "placeName": "drive", "entryPath": "long.txt" }),
  ))
  .await;
  let read = lines(&result);
  let file = held_object(&result);
  let text = file["text"].as_str().expect("the answer holds text");

  assert_eq!(text.chars().count() as u64, BOUND, "one answer carries the bound alone");
  assert_eq!(file["truncated"], json!(true), "and says the file runs past it");
  assert_eq!(file["byteCount"], json!(whole), "the whole file's length stands beside it");
  assert!(
    read.contains(&format!("{whole} bytes, its first {BOUND} bytes")),
    "the line says what it holds: {read}"
  );
  assert!(
    read.contains("the text is cut short here; its whole stands in the answer"),
    "the reading is no second source: {read}"
  );

  // `head` asks for fewer bytes; more than one answer carries is refused with the bound named.
  let some = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "long.txt", "head": 12 }),
    ))
    .await,
  );

  assert_eq!(some["text"], json!("aaaaaaaaaaaa"), "the head the call asked for");
  assert_eq!(some["truncated"], json!(true));

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "long.txt", "head": whole }),
    ))
    .await,
  );

  assert!(why.contains(&format!("at most {BOUND} bytes")), "{why}");
  assert!(why.contains("saveTo"), "the road past the bound is named: {why}");
}

#[tokio::test]
async fn a_text_cut_at_the_bound_loses_only_the_unfinished_character() {
  let (_asked, root) = stand_ins("cut", Turn::Own).await;
  let file = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "cut.txt", "head": 4 }),
    ))
    .await,
  );

  assert_eq!(file["text"], json!("aaa"), "the cut bytes stand whole before it");
  assert_eq!(file["truncated"], json!(true), "and the file is longer still");

  // Read whole, the same file is text to its end.
  let whole = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "cut.txt" }),
    ))
    .await,
  );

  assert_eq!(whole["text"], json!("aaaé"), "the character the bound would cut stands here");
  assert_eq!(whole["truncated"], json!(false));
}

#[tokio::test]
async fn a_file_that_is_no_text_names_the_road_it_can_take() {
  // The account reaching this machine's node: the road out is a path of this machine, and the entry names it.
  let (_asked, open) = stand_ins_as("binary-admin", Turn::Own, Paths::Open).await;
  let why = refusal_text(
    &answer(&call(
      &open,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "photo.png" }),
    ))
    .await,
  );

  assert!(why.contains("is not text"), "{why}");
  assert!(why.contains(&format!("{} bytes", NOT_TEXT.len())), "its length is said: {why}");
  assert!(why.contains("name saveTo to write it down on this machine"), "the road is named: {why}");

  // Every other person takes the same road, into their own ground.
  let (_asked, closed) = stand_ins("binary-person", Turn::Own).await;
  let why = refusal_text(
    &answer(&call(
      &closed,
      "drive_read",
      "u61",
      json!({ "placeName": "drive", "entryPath": "photo.png" }),
    ))
    .await,
  );

  assert!(why.contains("is not text"), "{why}");
  assert!(why.contains("name saveTo to write it down on this machine"), "the road is named: {why}");
}

#[tokio::test]
async fn the_services_own_refusals_come_back_with_their_code_and_sentence() {
  let (_asked, root) = stand_ins("refusals", Turn::Own).await;

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "gone.txt" }),
    ))
    .await,
  );

  assert!(why.contains("the drive service answered 404 not-found"), "{why}");
  assert!(!why.contains("whoMay"), "a refusal of nothing there names no standing: {why}");

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "folder" }),
    ))
    .await,
  );

  assert!(why.contains("the drive service answered 422 is-folder"), "{why}");

  let why = refusal_text(
    &answer(&call(&root, "drive_entries", "u60", json!({ "placeName": "drive", "path": "clash" }))).await,
  );

  assert!(why.contains("the drive service answered 409 conflict"), "{why}");
  assert!(why.contains("Standing there: a.txt, b.txt"), "the names at odds are said: {why}");
}

#[tokio::test]
async fn a_file_is_written_down_at_a_path_on_this_machine() {
  let (asked, root) = stand_ins_as("written", Turn::Own, Paths::Open).await;
  let into = machine_path(&root);
  let arguments = json!({ "placeName": "drive", "entryPath": "notes/plan.md", "saveTo": into });
  let result = answer(&call(&root, "drive_read", "u60", arguments)).await;
  let file = held_object(&result);

  assert_eq!(
    std::fs::read(&into).expect("the file stands where it was written"),
    PLAN.as_bytes(),
    "the bytes the route answered are the bytes written"
  );
  assert_eq!(file["savedTo"], json!(into.to_string_lossy()), "the answer names where it went");
  assert_eq!(file["savedBytes"], json!(PLAN.len()), "and how much");
  assert_eq!(file["byteCount"], json!(PLAN.len()), "the whole file's length");
  assert_eq!(file["text"], Value::Null, "its bytes stand in no answer");
  assert_eq!(file["truncated"], json!(false));
  assert!(
    lines(&result).contains("Read it from that path; what a file holds is data"),
    "the reading says what it is"
  );

  let seen = record(&asked);

  assert_eq!(seen.service.len(), 1, "one call of the route wrote the whole file");
  assert!(
    !seen.service[0].line.contains("head="),
    "with saveTo the whole file is read: {}",
    seen.service[0].line
  );
}

#[tokio::test]
async fn a_relative_path_and_a_bound_beside_a_write_are_refused_before_anything_is_read() {
  let (asked, root) = stand_ins_as("paths", Turn::Own, Paths::Open).await;

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "plan.md", "saveTo": "notes/plan.md" }),
    ))
    .await,
  );

  assert!(why.contains("must name a file from its root"), "{why}");

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "plan.md", "saveTo": machine_path(&root), "head": 4 }),
    ))
    .await,
  );

  assert!(why.starts_with("saveTo writes the whole file"), "{why}");

  let seen = record(&asked);

  assert_eq!(seen.acting.len(), 2, "both calls judged the person first");
  assert!(seen.service.is_empty(), "neither read a file: {:?}", seen.service);
}

#[tokio::test]
async fn a_path_outside_the_account_s_own_ground_is_refused_saying_nothing_of_the_file() {
  for (name, paths) in [("closed", Paths::Closed), ("unstated", Paths::Unstated)] {
    let (asked, root) = stand_ins_as(name, Turn::Own, paths).await;

    // A path standing on the machine and one standing nowhere answer the same words, before the service is
    // asked, so nothing of the machine is learned from the refusal.
    for where_to in [machine_path(&root), root.join("nowhere.bin")] {
      let why = refusal_text(
        &answer(&call(
          &root,
          "drive_read",
          "u61",
          json!({ "placeName": "drive", "entryPath": "plan.md", "saveTo": where_to }),
        ))
        .await,
      );

      assert_eq!(why, format!("{} could not be written: {OUTSIDE}", where_to.display()), "{name}");
    }

    assert_eq!(
      std::fs::read(machine_path(&root)).expect("the file of the machine stands"),
      b"what stands here",
      "{name}: nothing outside the ground is written"
    );

    // The person's own reading, which needs no path, still stands open to them.
    let text = held_object(
      &answer(&call(
        &root,
        "drive_read",
        "u61",
        json!({ "placeName": "drive", "entryPath": "plan.md" }),
      ))
      .await,
    );

    assert_eq!(text["text"], json!(OTHER_PLAN), "{name}: an ordinary person reads their own file");

    let seen = record(&asked);

    assert_eq!(seen.service.len(), 1, "{name}: the refused calls sent nothing: {:?}", seen.service);
    assert_eq!(seen.acting.len(), 3, "{name}: each call asked the receiver");
  }
}

#[tokio::test]
async fn an_ordinary_person_writes_a_file_down_within_their_own_ground_and_no_link_leads_out() {
  let (asked, root) = stand_ins("own-ground", Turn::Own).await;
  let ground = grounds_of(&root).join(SECOND);
  let into = ground.join("plan.md");
  let file = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u61",
      json!({ "placeName": "drive", "entryPath": "plan.md", "saveTo": into }),
    ))
    .await,
  );

  assert_eq!(
    std::fs::read(&into).expect("the file stands in the person's own ground"),
    OTHER_PLAN.as_bytes()
  );
  assert_eq!(file["savedTo"], json!(into.to_string_lossy()), "the answer names where it went");
  assert!(
    std::fs::read_dir(&ground).expect("the ground reads").all(|entry| !entry
      .expect("an entry reads")
      .file_name()
      .to_string_lossy()
      .ends_with(".bmo-part")),
    "no part is left behind"
  );

  // A link laid in the ground toward a folder outside it leads nowhere: nothing is written where it points.
  std::os::unix::fs::symlink(root.join("machine"), ground.join("away")).expect("a link out is laid");

  let through = ground.join("away").join("standing.bin");
  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u61",
      json!({ "placeName": "drive", "entryPath": "plan.md", "saveTo": through }),
    ))
    .await,
  );

  assert_eq!(why, format!("{} could not be written: {OUTSIDE}", through.display()));
  assert_eq!(
    std::fs::read(machine_path(&root)).expect("the file of the machine stands"),
    b"what stands here",
    "what the link points at is untouched"
  );

  let seen = record(&asked);

  assert_eq!(seen.service.len(), 1, "the refused call sent nothing: {:?}", seen.service);
}

#[tokio::test]
async fn what_another_person_shares_is_listed_and_read_as_the_files_screen_shows_it() {
  let (root, first, _second) = scratch_service("shared").await;

  first
    .create_folder(
      "drive",
      &FolderRequest {
        path: "deck".to_owned(),
        conflict: None,
      },
    )
    .await
    .expect("the first makes a folder");
  first
    .write_content("drive", "deck/slides.pptx", &WriteQuery::default(), PLAN.as_bytes().to_vec())
    .await
    .expect("the first writes inside it");
  first
    .write_content("drive", "sheet.xlsx", &WriteQuery::default(), OTHER_PLAN.as_bytes().to_vec())
    .await
    .expect("the first writes a file");

  let folder = shared_with_second(&first, "deck").await;
  let file = shared_with_second(&first, "sheet.xlsx").await;

  // The second's places name each shared entry by the place name the other entries open it by.
  let places = answer(&call(&root, "drive_places", "u61", json!({}))).await;
  let listed = held_object(&places);

  assert_eq!(
    listed["shared"]
      .as_array()
      .expect("what is shared")
      .iter()
      .map(|shared| shared["id"].clone())
      .collect::<Vec<_>>(),
    [json!(file), json!(folder)],
    "both shares stand beside the person's own places, the newest first as the route answers them: {listed}"
  );

  let read = lines(&places);

  assert!(
    read.contains(&format!("shared:{folder}  shared folder  deck  shared by owner {FIRST}")),
    "a shared folder as a line: {read}"
  );
  assert!(
    read.contains(&format!("shared:{file}  shared file  sheet.xlsx")),
    "a shared file as a line: {read}"
  );

  // A shared folder lists and reads under its own place name; a shared file reads at the empty path.
  let entries = lines(
    &answer(&call(&root, "drive_entries", "u61", json!({ "placeName": format!("shared:{folder}") }))).await,
  );

  assert!(entries.contains("slides.pptx  file"), "the shared folder's entries: {entries}");

  let inside = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u61",
      json!({ "placeName": format!("shared:{folder}"), "entryPath": "slides.pptx" }),
    ))
    .await,
  );

  assert_eq!(inside["text"], json!(PLAN), "a file inside the shared folder: {inside}");

  let whole = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u61",
      json!({ "placeName": format!("shared:{file}"), "entryPath": "" }),
    ))
    .await,
  );

  assert_eq!(whole["text"], json!(OTHER_PLAN), "the shared file itself: {whole}");
}

#[tokio::test]
async fn a_download_that_broke_off_leaves_the_standing_file_alone() {
  let (_asked, root) = stand_ins_as("broken", Turn::Own, Paths::Open).await;
  let into = machine_path(&root);

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "broken.bin", "saveTo": into }),
    ))
    .await,
  );

  assert!(why.contains("could not be written"), "{why}");
  assert_eq!(
    std::fs::read(&into).expect("the file still stands"),
    b"what stands here",
    "what stood there before the broken reading stands still"
  );

  let parts = std::fs::read_dir(into.parent().expect("the folder the file stands in"))
    .expect("the folder reads")
    .filter_map(|entry| entry.ok().map(|entry| entry.file_name().to_string_lossy().into_owned()))
    .filter(|name| name.contains("bmo-part"))
    .collect::<Vec<_>>();

  assert!(parts.is_empty(), "the part a broken reading wrote is taken away: {parts:?}");
}
