//! Who reaches what this service keeps, as the account service's relations answer it (`docs/api.md`, 「Owners」):
//! each thing names its own relation object, and a route asks whether the owner key it acts for holds a relation
//! on it. The service keeps no permission rule of its own, and a check the account service does not answer
//! allows nothing.

use crate::clients::web::{RelationError, Tuple, Web};
use crate::http::{Refused, Standing};
use crate::owner::Owner;

/// Owning a thing: written for the owner key it is kept for.
pub const OWNER: &str = "owner";
/// Reading a thing; owning it, editing it and governing it are also reading it.
pub const VIEWER: &str = "viewer";
/// Changing a thing; owning it and governing it are also changing it.
pub const EDITOR: &str = "editor";
/// Governing a thing, as the relations answer it: never held by its owner for being one.
pub const ADMIN: &str = "admin";
/// Standing among those a thing is shared with: held only where it was written, never by governing.
pub const MEMBER: &str = "member";

/// The service as a whole, for what no owner's thing stands for, such as where the storage stands: its relations
/// are granted in the account service like any other object's.
pub const SERVICE: &str = "drive/service:root";

/// 503 `access-unchecked`: the account service did not answer, so nothing that needs it is allowed.
pub fn unchecked(why: &dyn std::fmt::Display) -> Refused {
  Refused::new(axum::http::StatusCode::SERVICE_UNAVAILABLE, "access-unchecked", why.to_string())
    .next("Ask again once the account service answers; until then nothing a relation decides is allowed.")
}

/// Whether `owner` holds each of `relations` on `object`, in the order asked; a key naming no account holds none.
pub async fn holds_each(
  standing: &Standing,
  owner: &Owner,
  asked: &[(&'static str, String)],
) -> Result<Vec<bool>, Refused> {
  let tuples: Vec<Option<Tuple>> = asked
    .iter()
    .map(|(relation, object)| Tuple::person(&owner.key, relation, object.clone()))
    .collect();
  let named: Vec<Tuple> = tuples.iter().flatten().cloned().collect();
  let mut answers = standing.web.checks(&named).await.map_err(|why| unchecked(&why))?.into_iter();

  Ok(tuples.iter().map(|tuple| tuple.is_some() && answers.next().unwrap_or(false)).collect())
}

/// Whether `owner` holds `relation` on `object`.
pub async fn holds(
  standing: &Standing,
  owner: &Owner,
  relation: &'static str,
  object: String,
) -> Result<bool, Refused> {
  Ok(
    holds_each(standing, owner, &[(relation, object)])
      .await?
      .first()
      .copied()
      .unwrap_or(false),
  )
}

/// Nothing where `owner` holds `relation` on `object`; to any other 403, naming `what` and who may.
pub async fn require(
  standing: &Standing,
  owner: &Owner,
  relation: &'static str,
  object: String,
  what: &str,
) -> Result<(), Refused> {
  if holds(standing, owner, relation, object.clone()).await? {
    return Ok(());
  }

  Err(
    Refused::forbidden(format!("{what} needs {relation} on {object}, which the owner key does not hold"))
      .who_may(format!("whoever holds {relation} on {object} in the account service's relations"))
      .next("Ask whoever governs it to grant the relation in the account service."),
  )
}

/// Writes that `key` owns `object`: false only where the account service did not take it, which `bmo-drive` says on
/// its error stream, so a later call writes it again. A key naming no account has nothing to write.
pub async fn own(web: &Web, key: &str, object: String) -> bool {
  let Some(tuple) = Tuple::person(key, OWNER, object) else { return true };

  match web.write(&tuple).await {
    // A deployment naming no account service keeps no relation to write.
    Ok(()) | Err(RelationError::Unnamed) => true,
    Err(why) => {
      eprintln!("bmo-drive: that {} owns {} was not written: {why}", tuple.subject, tuple.object);
      false
    }
  }
}

/// Writes each of `tuples`, one standing already changing nothing; one the account service does not take is said on
/// the error stream and left for the next start.
pub async fn settle(web: &Web, tuples: Vec<Tuple>) {
  for tuple in tuples {
    match web.write(&tuple).await {
      Ok(()) => {}
      Err(RelationError::Unnamed) => return,
      Err(why) => {
        eprintln!(
          "bmo-drive: that {} is {} of {} was not written: {why}",
          tuple.subject, tuple.relation, tuple.object
        )
      }
    }
  }
}
