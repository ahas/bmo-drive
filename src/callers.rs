//! A call under a unit's own key (`docs/api.md`, 「Who calls」): the account service answers what the unit holds, and
//! for a route of a person also whether it acts for them and they hold it. A key naming no person is let in only
//! where the unit holds the route's object itself, and is never the platform.

use axum::http::Method;

use crate::access::{self, EDITOR, VIEWER};
use crate::clients::web::account_subject;
use crate::http::{Class, Refused, Standing};

/// The routes of the screens and the tool.
pub const SCREENS: &str = "drive/screen:*";
/// The three reads of a project's source.
pub const SOURCES: &str = "drive/source:*";
/// The three reads of a linked entry, judged on the key alone.
pub const LINK_READS: &str = "drive/link-read:root";
/// The two reads a share link's holder makes.
pub const LINKS: &str = "drive/link:*";
/// The health route.
pub const HEALTH: &str = "drive/health:root";
/// The console's own standing: the key holding it is the console's, whose routes the face guards.
pub const CONSOLE: &str = "drive/console:root";

/// Nothing where the unit behind `key` may make this call: `owner` is what its `Owner-Key` names.
pub async fn admit(
  standing: &Standing,
  key: &str,
  class: Class,
  method: &Method,
  owner: Option<&str>,
) -> Result<(), Refused> {
  let changing = if matches!(*method, Method::GET | Method::HEAD) { VIEWER } else { EDITOR };
  let (relation, object, owner) = match class {
    Class::Screens => (changing, SCREENS, owner),
    Class::Source => (VIEWER, SOURCES, owner),
    Class::Linked => (VIEWER, LINK_READS, owner),
    Class::Link => (VIEWER, LINKS, None),
    Class::Health => (VIEWER, HEALTH, None),
  };
  let person = owner
    .filter(|owner| !owner.is_empty())
    .map(|owner| account_subject(owner).ok_or_else(|| refused("an owner key that is an account's id")))
    .transpose()?;
  // A linked read names its reader, whom the key neither acts for nor shares the line with.
  let person = if class == Class::Linked {
    person.ok_or_else(|| refused("the reader's account in Owner-Key"))?;
    None
  } else {
    person
  };
  let asked = |person| standing.web.caller_holds(key, relation, object, person);
  let held = match person.as_deref() {
    None => asked(None).await,
    // The person's own check never reads the unit's line, so the unit's is asked beside it.
    Some(person) => {
      let (own, theirs) = tokio::join!(asked(None), asked(Some(person)));

      own.and_then(|own| Ok(theirs? && own))
    }
  }
  .map_err(|why| access::unchecked(&why))?;

  if held { Ok(()) } else { Err(refused(&format!("{relation} on {object}"))) }
}

fn refused(what: &str) -> Refused {
  Refused::forbidden(format!("the call's key does not hold {what}"))
    .who_may("a unit whose design gives its key the relation, for a person it acts for")
    .next("Call with a key the account service holds the relation for.")
}
