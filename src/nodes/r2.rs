use crate::mermaid::{MermaidNodeStyle, sanitise_id};

use super::{Node, NodeKey};

pub(crate) struct R2Bucket {
    pub(crate) name: String,
}

impl Node for R2Bucket {
    fn node_key(&self) -> NodeKey {
        NodeKey::R2Bucket(self.name.clone())
    }

    fn canonical_id(&self) -> &str {
        &self.name
    }

    fn lookup_strings(&self) -> Vec<&str> {
        vec![&self.name]
    }

    fn mermaid_id(&self) -> String {
        format!("r2_{}", sanitise_id(&self.name))
    }

    fn mermaid_label(&self) -> String {
        format!("R2: {}", self.name)
    }

    fn mermaid_style(&self) -> MermaidNodeStyle {
        MermaidNodeStyle::Cylinder
    }
}
