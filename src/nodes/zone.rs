use crate::mermaid::{MermaidNodeStyle, sanitise_id};

use super::{Node, NodeKey};

pub(crate) struct Zone {
    pub(crate) id: String,
    pub(crate) name: String,
}

impl Node for Zone {
    fn node_key(&self) -> NodeKey {
        NodeKey::Zone(self.id.clone())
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
            format!("Zone: {}", self.name)
        } else {
            format!("Zone: {} ({})", self.name, self.id)
        }
    }

    fn mermaid_id(&self) -> String {
        format!("zone_{}", sanitise_id(&self.id))
    }

    fn mermaid_label(&self) -> String {
        format!("Zone: {}", self.name)
    }

    fn mermaid_style(&self) -> MermaidNodeStyle {
        MermaidNodeStyle::Rounded
    }
}
