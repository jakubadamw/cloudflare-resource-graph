use crate::mermaid::{MermaidNodeStyle, sanitise_id};

use super::{Node, NodeKey};

pub(crate) struct Queue {
    pub(crate) id: String,
    pub(crate) name: String,
}

impl Node for Queue {
    fn node_key(&self) -> NodeKey {
        NodeKey::Queue(self.name.clone())
    }

    fn canonical_id(&self) -> &str {
        &self.name
    }

    fn lookup_strings(&self) -> Vec<&str> {
        vec![&self.id, &self.name]
    }

    fn describe(&self) -> String {
        if self.name == self.id {
            format!("Queue: {}", self.name)
        } else {
            format!("Queue: {} ({})", self.name, self.id)
        }
    }

    fn mermaid_id(&self) -> String {
        format!("queue_{}", sanitise_id(&self.name))
    }

    fn mermaid_label(&self) -> String {
        format!("Queue: {}", self.name)
    }

    fn mermaid_style(&self) -> MermaidNodeStyle {
        MermaidNodeStyle::Stadium
    }
}
