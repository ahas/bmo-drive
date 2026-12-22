//! A file's content answered: the bytes asked for, the headers they go to a browser with and the route that
//! reads them.

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use http_range_header::{EndPosition, StartPosition};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

use super::{Place, Within, is_folder, path_entry, places_of};
use crate::http::{Call, Refused, Route};
use crate::wire::ContentQuery;

/// Which of a file's bytes a reading asks for, said before the file's length is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Span {
  /// From `start` on, at most `most` bytes where that is given.
  From { start: u64, most: Option<u64> },
  /// The last so many bytes.
  Last(u64),
}

impl Span {
  pub(super) const WHOLE: Self = Self::From {
    start: 0,
    most: None,
  };

  /// The first `head` bytes.
  pub(super) fn head(head: u64) -> Self {
    Self::From {
      start: 0,
      most: Some(head),
    }
  }

  /// The one range a `Range` header asks for. Several ranges at once, or a header that reads as no
  /// range, ask for nothing in particular, and the file is read whole.
  fn ranged(header: &str) -> Option<Self> {
    let parsed = http_range_header::parse_range_header(header).ok()?;
    let [one] = parsed.ranges.as_slice() else {
      return None;
    };

    match (one.start, one.end) {
      (StartPosition::Index(start), EndPosition::LastByte) => Some(Self::From { start, most: None }),
      (StartPosition::Index(start), EndPosition::Index(end)) if end >= start => Some(Self::From {
        start,
        most: Some(end - start + 1),
      }),
      (StartPosition::FromLast(last), _) => Some(Self::Last(last)),
      (StartPosition::Index(_), EndPosition::Index(_)) => None,
    }
  }

  /// Where the bytes it names start in a file of `size` bytes, and how many there are: none where it
  /// names none of them.
  pub(super) fn within(self, size: u64) -> (u64, u64) {
    match self {
      Self::From { start, most } => {
        let start = start.min(size);
        let left = size - start;

        (start, most.map_or(left, |most| most.min(left)))
      }
      Self::Last(last) => {
        let length = last.min(size);

        (size - length, length)
      }
    }
  }
}

/// A file opened to be streamed.
pub(super) struct Opened {
  pub(super) name: String,
  /// The whole file's length.
  pub(super) size: u64,
  /// Where the body starts in the file.
  pub(super) start: u64,
  /// How many bytes the body carries: the whole, or the part asked for.
  pub(super) length: u64,
  pub(super) body: Body,
}

/// The type a file is handed over as, guessed from its name; text is said to be UTF-8.
fn content_type(name: &str) -> String {
  let guessed = mime_guess::from_path(name).first_or_octet_stream();

  if guessed.type_() == mime_guess::mime::TEXT
    || matches!(guessed.essence_str(), "application/json" | "application/javascript" | "application/xml")
  {
    format!("{}; charset=utf-8", guessed.essence_str())
  } else {
    guessed.essence_str().to_owned()
  }
}

/// How a file is handed over: shown where the browser can, or saved, under its own name. The plain
/// name is for a browser that reads no other; every other character it cannot carry is a `_`.
pub(super) fn disposition(name: &str, download: bool) -> String {
  let plain: String = name
    .chars()
    .map(|one| {
      if one.is_ascii_graphic() && one != '"' && one != '\\' || one == ' ' {
        one
      } else {
        '_'
      }
    })
    .collect();
  let how = if download { "attachment" } else { "inline" };

  format!(
    "{how}; filename=\"{plain}\"; filename*=UTF-8''{}",
    utf8_percent_encode(name, NON_ALPHANUMERIC)
  )
}

/// A header's value, refused where it holds what a header cannot carry.
pub(super) fn header_value(value: &str) -> Result<HeaderValue, Refused> {
  HeaderValue::from_str(value)
    .map_err(|why| Refused::failed(format!("a header cannot carry {value:?}: {why}")))
}

// The sandbox a file shown in the browser stands in: nothing on it runs, and it reaches nothing of the
// console it is served from.
const SANDBOX: &str =
  "sandbox; default-src 'none'; img-src 'self' data: blob:; media-src 'self'; style-src 'unsafe-inline'";

/// The headers every streamed answer goes to the browser with, beside its own type, length and name
/// (`docs/files.md`, 「Reading a file」): its type fixed, kept from any cache, and in a sandbox, but for a
/// PDF, which the browser's own viewer refuses to draw in one.
pub(super) fn shown(headers: &mut HeaderMap) {
  let pdf = headers
    .get(header::CONTENT_TYPE)
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.split(';').next())
    .is_some_and(|essence| essence.trim().eq_ignore_ascii_case("application/pdf"));

  headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
  headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));

  if !pdf {
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(SANDBOX));
  }
}

/// The status and the range headers a reading answers with: the whole file, the part a range asked
/// for, or a refusal where the range names no byte of it.
fn ranged_answer(opened: &Opened, ranged: bool) -> (StatusCode, Option<String>) {
  match (ranged, opened.length) {
    (false, _) => (StatusCode::OK, None),
    (true, 0) => (StatusCode::RANGE_NOT_SATISFIABLE, Some(format!("bytes */{}", opened.size))),
    (true, length) => (
      StatusCode::PARTIAL_CONTENT,
      Some(format!("bytes {}-{}/{}", opened.start, opened.start + length - 1, opened.size)),
    ),
  }
}

/// A file's bytes, streamed as they are read: the whole, its head, or the one range asked for.
pub struct ContentRead;

impl Route for ContentRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/places/{placeName}/entries/{entryPath}/content";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let owner = call.owner()?;
    let (id, within) = path_entry(&mut call).await?;
    let query: ContentQuery = call.query()?;
    let range = asked_range(&call);

    if within.last().is_none() {
      return Err(is_folder());
    }

    let span = range.or(query.head.map(Span::head)).unwrap_or(Span::WHOLE);
    let places = places_of(&id, &owner, call.standing(), false).await?;

    read_answer(places.place(&id)?, &within, span, range.is_some(), query.download == Some(true)).await
  }
}

crate::route!(ContentRead);

/// The one byte range the request's `Range` header asks for, where it asks for one.
pub(super) fn asked_range(call: &Call) -> Option<Span> {
  call.header(header::RANGE).as_deref().and_then(Span::ranged)
}

/// The file at `within` answered as a reading: the bytes `span` names, under the range headers where
/// `ranged` says a `Range` header asked for them, shown or saved as `download` says.
pub(super) async fn read_answer(
  place: &dyn Place,
  within: &Within,
  span: Span,
  ranged: bool,
  download: bool,
) -> Result<Response, Refused> {
  let opened = place.open(within, span).await?;
  let (status, content_range) = ranged_answer(&opened, ranged);
  let length = if status == StatusCode::RANGE_NOT_SATISFIABLE { 0 } else { opened.length };
  let mut response = Response::new(if length == 0 { Body::empty() } else { opened.body });

  *response.status_mut() = status;

  let headers = response.headers_mut();

  headers.insert(header::CONTENT_TYPE, header_value(&content_type(&opened.name))?);
  headers.insert(header::CONTENT_LENGTH, HeaderValue::from(length));
  headers.insert(header::CONTENT_DISPOSITION, header_value(&disposition(&opened.name, download))?);
  headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
  headers.insert("x-file-size", HeaderValue::from(opened.size));

  if let Some(content_range) = content_range {
    headers.insert(header::CONTENT_RANGE, header_value(&content_range)?);
  }

  shown(headers);

  Ok(response)
}
