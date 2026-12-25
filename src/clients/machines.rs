//! What fills `agency/machines` (`docs/api.md`, 「The machines slot」): the node list and a node's connection, as
//! the slot's document states them. Answers are camelCase JSON: a list is a page of
//! `items` and a `more` mark, and a refusal is a non-2xx status with a body of `code` and `error`.

use std::sync::{Arc, Mutex};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::slots::{Filled, MACHINES};

/// The machines service at one address, asked under the drive's own key.
#[derive(Clone, Debug)]
pub struct Node {
  http: reqwest::Client,
  address: String,
  key: String,
}

/// Whatever fills the slot of machines, asked where the list of attachments says it stands. With the slot empty
/// there is no node to list and no connection to hand.
#[derive(Debug)]
pub struct Machines {
  filled: Arc<Filled>,
  key: String,
  /// The client of the filler last asked, kept while it stands at the same address.
  kept: Mutex<Option<Node>>,
}

impl Machines {
  pub fn new(filled: Arc<Filled>, key: Option<String>) -> Self {
    Self {
      filled,
      key: key.unwrap_or_default(),
      kept: Mutex::default(),
    }
  }

  /// The client of the slot's filler; none where nothing fills it.
  pub async fn filler(&self) -> Result<Option<Node>, NodeError> {
    let filler = self.filled.first(MACHINES).await.map_err(NodeError::Unreachable)?;

    Ok(filler.map(|filler| {
      let mut kept = self.kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

      match kept.as_ref() {
        Some(node) if node.address == filler.address.trim_end_matches('/') => node.clone(),
        _ => kept.insert(Node::new(&filler.address, &self.key)).clone(),
      }
    }))
  }

  /// The node list of the filler, empty where nothing fills the slot.
  pub async fn nodes(&self) -> Result<Vec<NodeView>, NodeError> {
    match self.filler().await? {
      Some(node) => node.nodes().await,
      None => Ok(Vec::new()),
    }
  }

  /// One node's connection, refused where nothing fills the slot.
  pub async fn target(&self, name: &str) -> Result<Target, NodeError> {
    match self.filler().await? {
      Some(node) => node.target(name).await,
      None => Err(NodeError::Refused {
        code: "not-found".to_owned(),
        message: "nothing here reaches other machines".to_owned(),
      }),
    }
  }
}

/// One node of the list, as the machines service answers it; only what this service reads.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeView {
  pub name: String,
  pub label: String,
  /// Whether it is an ssh node whose host names this machine.
  #[serde(default)]
  pub this_machine: bool,
}

/// A node's connection, by its kind: `ssh` or `hub`. What the other kind answers is null and unread here.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Target {
  #[serde(rename_all = "camelCase")]
  Ssh {
    /// The batch login laid out for `ssh` ahead of the command: each option after `-o`, the key after
    /// `-i` with its home already expanded, the port after `-p`, and `user@host` last.
    #[serde(default)]
    ssh_args: Vec<String>,
    /// `posix` or `powershell`; none is `posix`.
    #[serde(default)]
    shell: Option<String>,
  },
  #[serde(rename_all = "camelCase")]
  Hub {
    /// The hub's control address.
    hub_address: String,
    /// The file the hub's control token is kept in, read for the one request that needs it.
    hub_token_file: String,
    /// The name the hub knows the node's agent by.
    agent_name: String,
  },
}

/// Why a call to the machines service gave no answer.
#[derive(Debug, thiserror::Error)]
pub enum NodeError {
  /// It did not answer, or not as its document says.
  #[error("the machines service did not answer: {0}")]
  Unreachable(String),
  /// It refused, under its own code.
  #[error("the machines service refused ({code}): {message}")]
  Refused { code: String, message: String },
}

/// One page of the node list.
#[derive(Deserialize)]
struct NodePage {
  items: Vec<NodeView>,
  more: bool,
}

impl Node {
  /// The service at its address, asked over the road the base gives that address: its socket beside its port
  /// where one answers on this machine, its address everywhere else.
  pub fn new(address: &str, key: &str) -> Self {
    Self {
      http: bmo_app_transport::apply(reqwest::Client::builder(), address)
        .build()
        .unwrap_or_default(),
      address: address.trim_end_matches('/').to_owned(),
      key: key.to_owned(),
    }
  }

  /// The address the service is asked at.
  pub fn address(&self) -> &str {
    &self.address
  }

  /// The whole node list, in its order: `GET /nodes`, read page after page until nothing stands past the
  /// last node. Where the service answers the list in one page, that is the one page asked for.
  pub async fn nodes(&self) -> Result<Vec<NodeView>, NodeError> {
    let mut listed: Vec<NodeView> = Vec::new();
    let mut page = self.page(None).await?;

    loop {
      let past = page.more;
      let last = page.items.last().map(|node| node.name.clone());

      listed.extend(page.items);

      // A page marking more past itself while naming nothing to ask with ends the reading: no next page
      // could be asked for.
      match (past, last) {
        (true, Some(last)) => page = self.page(Some(&last)).await?,
        _ => return Ok(listed),
      }
    }
  }

  /// One node's connection: `GET /nodes/{name}/target`.
  pub async fn target(&self, name: &str) -> Result<Target, NodeError> {
    self.answered(self.asked(&format!("/nodes/{}/target", encoded(name)))).await
  }

  /// The page of the node list after the node `after` names, or its first page.
  async fn page(&self, after: Option<&str>) -> Result<NodePage, NodeError> {
    let mut asked = self.asked("/nodes");

    if let Some(after) = after {
      asked = asked.query(&[("after", after)]);
    }

    self.answered(asked).await
  }

  fn asked(&self, path: &str) -> reqwest::RequestBuilder {
    self.http.get(format!("{}{path}", self.address))
  }

  /// What the service answered a request with: its body, or why there was none to read.
  async fn answered<T: DeserializeOwned>(&self, asked: reqwest::RequestBuilder) -> Result<T, NodeError> {
    let unreachable = |why: String| NodeError::Unreachable(why);
    let answer = asked.bearer_auth(&self.key).send().await.map_err(|why| unreachable(why.to_string()))?;
    let status = answer.status();
    let read: Value = answer.json().await.map_err(|why| unreachable(why.to_string()))?;

    if !status.is_success() {
      let code = read.get("code").and_then(Value::as_str).unwrap_or("failed");
      let error = read.get("error").and_then(Value::as_str).unwrap_or_default();

      return Err(NodeError::Refused {
        code: code.to_owned(),
        message: error.to_owned(),
      });
    }

    serde_json::from_value(read).map_err(|why| unreachable(why.to_string()))
  }
}

/// A node's name as one segment of a path.
fn encoded(name: &str) -> String {
  reqwest::Url::parse("http://node/")
    .ok()
    .and_then(|mut url| {
      url.path_segments_mut().ok()?.push(name);
      Some(url.path().trim_start_matches('/').to_owned())
    })
    .unwrap_or_else(|| name.to_owned())
}
