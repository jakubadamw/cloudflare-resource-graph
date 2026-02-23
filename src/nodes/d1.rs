use crate::mermaid::{MermaidNodeStyle, sanitise_id};

use super::{Node, NodeKey};

pub(crate) struct D1Database {
    pub(crate) id: String,
    pub(crate) name: String,
}

impl Node for D1Database {
    fn node_key(&self) -> NodeKey {
        NodeKey::D1(self.id.clone())
    }

    fn canonical_id(&self) -> &str {
        &self.id
    }

    fn display_name(&self) -> &str {
        &self.name
    }

    fn lookup_strings(&self) -> Vec<&str> {
        vec![&self.id, &self.name]
    }

    fn describe(&self) -> String {
        if self.name == self.id {
            format!("D1 database: {}", self.name)
        } else {
            format!("D1 database: {} ({})", self.name, self.id)
        }
    }

    fn mermaid_id(&self) -> String {
        format!("d1_{}", sanitise_id(&self.id))
    }

    fn mermaid_label(&self) -> String {
        format!("D1: {}", self.name)
    }

    fn mermaid_style(&self) -> MermaidNodeStyle {
        MermaidNodeStyle::Cylinder
    }
}
