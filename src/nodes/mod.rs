mod d1;
mod kv;
mod queue;
mod r2;
mod tunnel;
mod worker;
mod zone;

use std::fmt;

use crate::mermaid::MermaidNodeStyle;

pub(crate) use d1::D1Database;
pub(crate) use kv::KeyValueNamespace;
pub(crate) use queue::Queue;
pub(crate) use r2::R2Bucket;
pub(crate) use zone::Zone;

/// Abstraction over the different resource types that appear as nodes in the
/// service graph.
pub(crate) trait Node {
    /// The canonical [`NodeKey`] identifying this node.
    fn node_key(&self) -> NodeKey;

    /// The canonical identifier string (e.g. zone UUID, script name).
    fn canonical_id(&self) -> &str;

    /// The human-readable display name. Defaults to [`canonical_id`].
    fn display_name(&self) -> &str {
        self.canonical_id()
    }

    /// All strings this node is searchable/lookupable by.
    fn lookup_strings(&self) -> Vec<&str>;

    /// Human-readable description for interactive prompts.
    fn describe(&self) -> String {
        self.node_key().to_string()
    }

    /// The Mermaid node identifier (e.g. `"worker_my_script"`).
    fn mermaid_id(&self) -> String;

    /// The Mermaid node label (e.g. `"Worker: my-script"`).
    fn mermaid_label(&self) -> String;

    /// The Mermaid node shape style.
    fn mermaid_style(&self) -> MermaidNodeStyle;
}

/// A typed reference to a node in the service graph.
///
/// Each variant corresponds to a resource type in the Cloudflare account.
/// The inner string (where present) is the canonical identifier used in graph
/// operations—the same value that feeds into the Mermaid node-ID generation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NodeKey {
    Worker(String),
    KvNamespace(String),
    R2Bucket(String),
    Tunnel(String),
    Zone(String),
    D1(String),
    Queue(String),
    DurableObject(String),
    WorkersAi,
    AnalyticsEngine(String),
    Hyperdrive(String),
    Vectorize(String),
    BrowserRendering,
    WorkersAssets,
}

impl fmt::Display for NodeKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Worker(id) => write!(formatter, "Worker: {id}"),
            Self::KvNamespace(id) => write!(formatter, "KV namespace: {id}"),
            Self::R2Bucket(name) => write!(formatter, "R2 bucket: {name}"),
            Self::Tunnel(id) => write!(formatter, "Tunnel: {id}"),
            Self::Zone(id) => write!(formatter, "Zone: {id}"),
            Self::D1(id) => write!(formatter, "D1 database: {id}"),
            Self::Queue(name) => write!(formatter, "Queue: {name}"),
            Self::DurableObject(name) => write!(formatter, "Durable Object: {name}"),
            Self::WorkersAi => write!(formatter, "Workers AI"),
            Self::AnalyticsEngine(dataset) => write!(formatter, "Analytics Engine: {dataset}"),
            Self::Hyperdrive(id) => write!(formatter, "Hyperdrive: {id}"),
            Self::Vectorize(name) => write!(formatter, "Vectorize: {name}"),
            Self::BrowserRendering => write!(formatter, "Browser Rendering"),
            Self::WorkersAssets => write!(formatter, "Workers Assets"),
        }
    }
}
