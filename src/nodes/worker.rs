use crate::cloudflare_ext::Worker;
use crate::mermaid::{MermaidNodeStyle, sanitise_id};

use super::{Node, NodeKey};

impl Node for Worker {
    fn node_key(&self) -> NodeKey {
        NodeKey::Worker(self.id.clone())
    }

    fn canonical_id(&self) -> &str {
        &self.id
    }

    fn lookup_strings(&self) -> Vec<&str> {
        vec![&self.id]
    }

    fn mermaid_id(&self) -> String {
        format!("worker_{}", sanitise_id(&self.id))
    }

    fn mermaid_label(&self) -> String {
        format!("Worker: {}", self.id)
    }

    fn mermaid_style(&self) -> MermaidNodeStyle {
        MermaidNodeStyle::Rectangle
    }
}
