//! The service's OpenAPI document (`docs/api.md`): every route with its parameters, its body, its answers
//! and the codes it can refuse with, its body schemas generated from the types of `wire`, and the harness
//! tools from the table the MCP server lists. `bmo-drive openapi` prints it, and the repository keeps it as
//! `docs/openapi.json`.

mod operations;

use schemars::JsonSchema;
use schemars::generate::{SchemaGenerator, SchemaSettings};
use serde_json::{Map, Value, json};

use self::operations::operations;
use crate::events::KINDS;
use crate::http::{Admission, routes};
use crate::mcp::tools;
use crate::wire::WireError;

/// Where the schemas the routes refer to stand in the document.
const SCHEMAS: &str = "/components/schemas";

const DESCRIPTION: &str = "Files across places: each machine's drives and S3-compatible store, reached by \
  the people whose node records name them, and each owner's own drive with its quota, read, written, moved, \
  shared by link and shared with members to read. The paths carry no prefix; whatever serves the service to \
  a browser mounts it under its own.";

/// What a route takes as its body.
enum Body {
  Json(Value),
  Bytes,
}

/// One route of the document.
struct Operation {
  method: &'static str,
  path: &'static str,
  id: &'static str,
  /// Whether the route acts for the owner `Owner-Key` names; such a route can also refuse with `forbidden`.
  owned: bool,
  tag: &'static str,
  summary: &'static str,
  parameters: Vec<Value>,
  body: Option<Body>,
  /// The success answers, each by its status: the content by media type, or none for no body.
  answers: Vec<(u16, Option<Value>)>,
  /// Every code the route can answer.
  codes: &'static [&'static str],
}

impl Operation {
  fn value(self) -> Value {
    let mut responses = Map::new();

    for (status, content) in self.answers {
      let mut answer = json!({ "description": self.summary });

      if let Some(content) = content {
        answer["content"] = content;
      }

      responses.insert(status.to_string(), answer);
    }

    responses.insert("default".into(), json!({ "$ref": "#/components/responses/Error" }));

    let codes: Vec<&str> = self
      .codes
      .iter()
      .flat_map(|&code| match code {
        "unauthorized" if self.owned => vec![code, "forbidden"],
        _ => vec![code],
      })
      .collect();
    let mut operation = json!({
      "operationId": self.id,
      "tags": [self.tag],
      "summary": self.summary,
      "responses": responses,
      "x-codes": codes,
    });

    let owner = if self.owned { vec![owner_key()] } else { Vec::new() };
    let parameters: Vec<Value> = owner.into_iter().chain(self.parameters).collect();

    if !parameters.is_empty() {
      operation["parameters"] = parameters.into();
    }

    match self.body {
      Some(Body::Json(schema)) => {
        operation["requestBody"] =
          json!({ "required": true, "content": { "application/json": { "schema": schema } } });
      }
      Some(Body::Bytes) => {
        operation["requestBody"] = json!({
          "required": true,
          "content": { "application/octet-stream": { "schema": { "type": "string", "contentEncoding": "binary" } } },
        });
      }
      None => {}
    }

    operation
  }
}

/// A JSON answer of this type.
fn json_answer<Answer: JsonSchema>(generator: &mut SchemaGenerator) -> Option<Value> {
  Some(json!({ "application/json": { "schema": generator.subschema_for::<Answer>() } }))
}

/// An answer of bytes.
fn bytes_answer(media: &str) -> Option<Value> {
  Some(json!({ media: { "schema": { "type": "string", "contentEncoding": "binary" } } }))
}

/// A JSON body of this type.
fn json_body<Sent: JsonSchema>(generator: &mut SchemaGenerator) -> Option<Body> {
  Some(Body::Json(generator.subschema_for::<Sent>().to_value()))
}

/// One path parameter: one segment, a `/` or a `:` in it written percent-encoded.
fn segment(name: &str, description: &str) -> Value {
  json!({
    "name": name,
    "in": "path",
    "required": true,
    "description": description,
    "schema": { "type": "string" },
  })
}

fn place_name() -> Value {
  segment("placeName", "The place's name, as GET /places answers it.")
}

fn entry_path() -> Value {
  segment("entryPath", "The entry's path from the place's top, names joined by `/`.")
}

fn token() -> Value {
  segment("token", "The share link's token.")
}

fn member_share_id() -> Value {
  segment("id", "The member share's number.")
}

fn bookmark_id() -> Value {
  segment("id", "The bookmark's number.")
}

fn file_id() -> Value {
  segment("fileId", "The id the office engine knows the file by, as a session's source ends.")
}

/// The owner a route acts for (`docs/api.md`, 「Owners」).
fn owner_key() -> Value {
  json!({
    "name": "Owner-Key",
    "in": "header",
    "required": true,
    "description": "The opaque key of the owner the caller acts for, 1 to 200 characters.",
    "schema": { "type": "string", "minLength": 1, "maxLength": 200 },
  })
}

fn owner_key_segment() -> Value {
  segment("ownerKey", "The owner key whose quota is read or set.")
}

/// A header parameter.
fn header(name: &str, description: &str) -> Value {
  json!({ "name": name, "in": "header", "required": false, "description": description, "schema": { "type": "string" } })
}

/// The query parameters of a query type, each property one parameter, required where the type requires it.
fn query<Query: JsonSchema>(generator: &mut SchemaGenerator) -> Vec<Value> {
  let schema = Query::json_schema(generator).to_value();
  let Some(properties) = schema["properties"].as_object() else {
    return Vec::new();
  };
  let required = schema["required"].as_array().cloned().unwrap_or_default();

  properties
    .iter()
    .map(|(name, property)| {
      let needed = required.iter().any(|one| one.as_str() == Some(name));
      let mut parameter = json!({ "name": name, "in": "query", "required": needed, "schema": property });

      if let Some(description) = property.get("description") {
        parameter["description"] = description.clone();
      }

      parameter
    })
    .collect()
}

/// The service's OpenAPI document.
pub fn openapi() -> Value {
  let mut generator = SchemaSettings::draft2020_12()
    .for_serialize()
    .with(|settings| {
      settings.definitions_path = SCHEMAS.into();
      settings.meta_schema = None;
    })
    .into_generator();
  let error = generator.subschema_for::<WireError>();
  let mut tags: Vec<&str> = Vec::new();
  let mut paths = Map::new();

  for operation in operations(&mut generator) {
    if !tags.contains(&operation.tag) {
      tags.push(operation.tag);
    }

    let (path, method) = (operation.path, operation.method);
    let own = routes().any(|route| {
      route.admission() == Admission::Own
        && route.path() == path
        && route.method().as_str().eq_ignore_ascii_case(method)
    });
    let mut value = operation.value();

    // A route reading a token of its own asks no bearer.
    if own {
      value["security"] = json!([]);
    }

    paths.entry(path).or_insert_with(|| json!({}))[method] = value;
  }

  let x_tools: Vec<Value> = tools()
    .iter()
    .map(|tool| {
      json!({
        "name": tool.name,
        "description": tool.description,
        "input": tool.input(&mut generator),
        "output": tool.output(&mut generator),
        "route": tool.route,
      })
    })
    .collect();

  json!({
    "openapi": "3.1.0",
    "info": { "title": "bmo-drive", "version": env!("CARGO_PKG_VERSION"), "description": DESCRIPTION },
    "servers": [{ "url": "/", "description": "the drive service" }],
    "security": [{ "bearer": [] }],
    "x-layer": "upstream",
    "x-stage": 2,
    "x-calls": ["node"],
    "x-harness": {
      "plugin": "bmo-drive",
      "mcp": "bmo-drive mcp",
      "entry": "A harness lists the places with drive_places, a folder with drive_entries, reads and writes \
        files with drive_read and drive_write, and hands someone a link with drive_share.",
    },
    "tags": tags.iter().map(|tag| json!({ "name": tag })).collect::<Vec<_>>(),
    "paths": paths,
    "components": {
      "schemas": generator.take_definitions(true),
      "responses": {
        "Error": {
          "description": "A refusal, in the common error shape.",
          "content": { "application/json": { "schema": error } },
        },
      },
      "securitySchemes": {
        "bearer": {
          "type": "http",
          "scheme": "bearer",
          "description": "The service's token or the console's, both of its settings, or a unit's key the account service holds the route's relation for (docs/api.md, Who calls); the console face's routes, which bmo-ui's console plugin contract states, take the console's credential or its key.",
        },
      },
    },
    "x-events": KINDS,
    "x-tools": x_tools,
  })
}

/// The document as the repository keeps it: two-space indented JSON with a closing newline.
pub fn openapi_json() -> String {
  let mut text = serde_json::to_string_pretty(&openapi()).unwrap_or_default();

  text.push('\n');
  text
}
