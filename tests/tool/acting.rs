//! Whose account a call acts for, and two people held apart.

use bmo_drive::tool::answer;
use bmo_drive::wire::{FolderRequest, WriteQuery};
use serde_json::{Value, json};

use super::standins::{
  ALL, FIRST, OTHER_PLAN, PLAN, Paths, RECEIVER_TOKEN, Turn, call, entry_calls, held_object, lines, paths,
  record, refusal_text, scratch_service, sorted, stand_ins, stand_ins_as,
};

#[tokio::test]
async fn every_entry_asks_the_receiver_first_and_the_service_as_that_person_alone() {
  // The first person reaches this machine, so the one entry reading a file of this machine is seen to read it.
  let (asked, root) = stand_ins_as("road", Turn::Own, Paths::Open).await;
  let calls = entry_calls(&root);

  assert_eq!(
    sorted(calls.iter().map(|(name, _)| *name)),
    sorted(ALL),
    "every entry of this stage is walked here"
  );

  for (name, arguments) in &calls {
    let result = answer(&call(&root, name, "u60", arguments.clone())).await;

    assert_eq!(result["isError"], json!(false), "{name}: {result}");
  }

  let seen = record(&asked);

  assert_eq!(
    seen.acting,
    vec![("u60".to_owned(), RECEIVER_TOKEN.to_owned()); calls.len()],
    "each call asks the receiver, under its own token, whose account it acts for, and only that one"
  );
  // The places' first page also asks what other owners share with the person, as the files screen does.
  let routes = [
    "GET /places",
    "GET /shared",
    "GET /places/drive/entries",
    "GET /places/drive/entries/notes%2Fplan.md/content",
    "PUT /places/drive/entries/notes%2Fplan.md/content",
    "POST /places/drive/folders",
    "PATCH /places/drive/entries/notes%2Fplan.md",
    "POST /places/drive/copies",
    "DELETE /places/drive/entries/notes%2Fweek.md",
    "POST /shares",
  ];

  assert_eq!(
    seen.service.iter().map(|call| call.owner.as_str()).collect::<Vec<_>>(),
    vec![FIRST; routes.len()],
    "every call of the service carries the acting account's key"
  );
  assert_eq!(
    seen.reach,
    vec![FIRST.to_owned(); calls.len()],
    "each call asks the service what the acting account reaches, for that account alone"
  );
  assert!(
    seen.service.len() == routes.len()
      && seen.service.iter().zip(routes).all(|(call, route)| call.line.starts_with(route)),
    "each entry calls its own routes alone, by their own methods: {:?}",
    seen.service.iter().map(|call| call.line.clone()).collect::<Vec<_>>()
  );
}

#[tokio::test]
async fn the_receiver_is_asked_of_the_room_the_session_record_names_and_of_none_where_it_names_none() {
  let (asked, root) = stand_ins("room", Turn::Own).await;
  let place = root.join("place");

  std::fs::create_dir_all(&place).expect("the run's folder is made");
  std::fs::write(
    place.join("run.json"),
    json!({ "person": false, "env": { "BMO_RUN_CHAT": "-910" } }).to_string(),
  )
  .expect("the run is written");

  let unplaced = call(&root, "drive_places", "u60", json!({}));
  let mut placed: Value = serde_json::from_str(&unplaced).expect("the call reads");

  placed["session"]["labels"] = json!({ "place": place.to_string_lossy() });

  for handed in [placed.to_string(), unplaced] {
    let result = answer(&handed).await;

    assert_eq!(result["isError"], json!(false), "{result}");
  }

  assert_eq!(record(&asked).rooms, [Some("-910".to_owned()), None]);
}

#[tokio::test]
async fn a_turn_whose_words_are_not_all_one_persons_is_refused_before_anything_is_touched() {
  let (asked, root) = stand_ins("mixed", Turn::Mixed).await;

  for (name, arguments) in entry_calls(&root) {
    let why = refusal_text(&answer(&call(&root, name, "u60", arguments)).await);

    assert!(
      why.contains("is answering a turn whose words are not all its own person's"),
      "{name}: {why}"
    );
  }

  let seen = record(&asked);

  assert_eq!(seen.acting.len(), ALL.len(), "each call asked the receiver");
  assert!(seen.service.is_empty(), "nothing of a place was read: {:?}", seen.service);
}

#[tokio::test]
async fn a_receiver_that_says_nothing_of_the_turn_acts_for_no_one() {
  let (asked, root) = stand_ins("unasked", Turn::Unasked).await;

  for (name, arguments) in entry_calls(&root) {
    let why = refusal_text(&answer(&call(&root, name, "u60", arguments)).await);

    assert!(why.contains("the receiver said nothing of whose words"), "{name}: {why}");
  }

  assert!(record(&asked).service.is_empty(), "an unstated turn reads nothing");
}

#[tokio::test]
async fn a_supervisor_standing_for_no_account_of_its_own_is_refused() {
  let (asked, root) = stand_ins("no-account", Turn::Own).await;

  // The three refusals the receiver gives: no such supervisor, one under an organisation unit, and the
  // platform's own BMO, registered with no owner account.
  for holder in ["nobody", "unit-12", "bmo"] {
    let why = refusal_text(&answer(&call(&root, "drive_places", holder, json!({}))).await);

    assert!(why.contains("has no account of its own to act as"), "{holder}: {why}");
  }

  assert_eq!(record(&asked).acting.len(), 3, "each holder was asked of once");
  assert!(record(&asked).service.is_empty(), "no account, no call");
}

#[tokio::test]
async fn a_session_naming_no_holder_is_refused_without_asking_anyone() {
  let (asked, root) = stand_ins("no-holder", Turn::Own).await;

  for (name, arguments) in entry_calls(&root) {
    let why = refusal_text(&answer(&call(&root, name, "", arguments)).await);

    assert!(
      why.contains("the session names no one holding it"),
      "{name}: {why} is the sentence for a record naming no holder"
    );
  }

  let seen = record(&asked);

  assert!(seen.acting.is_empty(), "a record naming no holder asks nobody");
  assert!(seen.service.is_empty(), "and reaches nothing");
}

#[tokio::test]
async fn an_argument_naming_an_owner_or_a_standing_is_refused_and_reaches_nothing() {
  let (asked, root) = stand_ins("arguments", Turn::Own).await;

  for (name, arguments) in entry_calls(&root) {
    for injected in [
      json!({ "ownerKey": "1" }),
      json!({ "owner": "1" }),
      json!({ "administrator": true }),
      json!({ "account": FIRST }),
    ] {
      let mut asked_with = arguments.clone();

      asked_with
        .as_object_mut()
        .expect("the arguments are an object")
        .extend(injected.as_object().expect("the injection is an object").clone());

      let why = refusal_text(&answer(&call(&root, name, "u60", asked_with)).await);

      assert!(why.starts_with("The arguments are not the tool's"), "{name}: {why}");
    }
  }

  assert!(record(&asked).service.is_empty(), "a name the entry does not offer reaches nothing");
}

#[tokio::test]
async fn two_people_of_one_scratch_service_are_answered_their_own_spaces_alone() {
  let (root, first, second) = scratch_service("people").await;

  first
    .write_content("drive", "plan.md", &WriteQuery::default(), PLAN.as_bytes().to_vec())
    .await
    .expect("the first writes their own file");
  first
    .create_folder(
      "drive",
      &FolderRequest {
        path: "notes".to_owned(),
        conflict: None,
      },
    )
    .await
    .expect("the first makes a folder");
  first
    .write_content("drive", "notes/only-mine.md", &WriteQuery::default(), b"mine".to_vec())
    .await
    .expect("the first writes inside it");
  second
    .write_content("drive", "plan.md", &WriteQuery::default(), OTHER_PLAN.as_bytes().to_vec())
    .await
    .expect("the second writes a file of the same name");

  assert_eq!(paths(&first).await, ["notes", "plan.md"], "what the first holds");
  assert_eq!(paths(&second).await, ["plan.md"], "what the second holds");

  // The same path read by each answers that one's own file, and nothing of the other's.
  let mine = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u60",
      json!({ "placeName": "drive", "entryPath": "plan.md" }),
    ))
    .await,
  );

  assert_eq!(mine["text"], json!(PLAN), "the first reads their own");

  let theirs = held_object(
    &answer(&call(
      &root,
      "drive_read",
      "u61",
      json!({ "placeName": "drive", "entryPath": "plan.md" }),
    ))
    .await,
  );

  assert_eq!(theirs["text"], json!(OTHER_PLAN), "the second reads their own, at the same path");

  let why = refusal_text(
    &answer(&call(
      &root,
      "drive_read",
      "u61",
      json!({ "placeName": "drive", "entryPath": "notes/only-mine.md" }),
    ))
    .await,
  );

  assert!(
    why.contains("the drive service answered 404 not-found"),
    "a name standing in another owner's space is answered as it does not stand: {why}"
  );

  // A person whose drive holds nothing is answered an empty folder, not a failure.
  let nothing = answer(&call(&root, "drive_entries", "u62", json!({ "placeName": "drive" }))).await;

  assert!(
    lines(&nothing).starts_with("0 of 0 entries of drive (top)"),
    "an empty space is answered empty, not refused: {}",
    lines(&nothing)
  );
  assert_eq!(held_object(&nothing)["items"], json!([]), "and the object says so too");

  // A folder of the machine branch answers an ordinary person the route's own refusal.
  let why = refusal_text(
    &answer(&call(&root, "drive_entries", "u61", json!({ "placeName": "volume:/data" }))).await,
  );

  assert!(why.contains("the drive service answered 403 forbidden"), "{why}");

  // And the account reaching this machine's node has this machine's places beside its drive.
  let places = held_object(&answer(&call(&root, "drive_places", "u60", json!({}))).await);
  let kinds = places["items"]
    .as_array()
    .expect("a page")
    .iter()
    .map(|place| place["kind"].as_str().expect("a place names its kind").to_owned())
    .collect::<Vec<_>>();

  assert_eq!(kinds.first().map(String::as_str), Some("drive"), "their own drive stands first");
  assert!(
    kinds.iter().skip(1).all(|kind| kind == "volume" || kind == "store"),
    "beside this machine's places: {kinds:?}"
  );
  assert_eq!(
    held_object(&answer(&call(&root, "drive_places", "u61", json!({}))).await)["items"]
      .as_array()
      .expect("a page")
      .len(),
    1,
    "and an ordinary person holds one place alone"
  );
}
