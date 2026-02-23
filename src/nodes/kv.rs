use crate::mermaid::{MermaidNodeStyle, sanitise_id};

use super::{Node, NodeKey};

pub(crate) struct KeyValueNamespace {
    pub(crate) id: String,
    pub(crate) title: String,
}

impl Node for KeyValueNamespace {
    fn node_key(&self) -> NodeKey {
        NodeKey::KvNamespace(self.id.clone())
    }

    fn canonical_id(&self) -> &str {
        &self.id
    }

    fn display_name(&self) -> &str {
        &self.title
    }

    fn lookup_strings(&self) -> Vec<&str> {
        vec![&self.id, &self.title]
    }

    fn describe(&self) -> String {
        if self.title == self.id {
            format!("KV namespace: {}", self.title)
        } else {
            format!("KV namespace: {} ({})", self.title, self.id)
        }
    }

    fn mermaid_id(&self) -> String {
        format!("kv_{}", sanitise_id(&self.id))
    }

    fn mermaid_label(&self) -> String {
        format!("KV: {}", self.title)
    }

    fn mermaid_style(&self) -> MermaidNodeStyle {
        MermaidNodeStyle::Cylinder
    }
}
