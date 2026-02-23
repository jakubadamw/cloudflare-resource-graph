use std::collections::HashSet;

use cloudflare::endpoints::workers::WorkersBinding;

use crate::commands::graph::ServiceGraph;

// Mermaid generation helpers.

/// Produce a Mermaid-safe node identifier from an arbitrary string.
pub(crate) fn sanitise_id(raw: &str) -> String {
    raw.chars()
        .map(|ch| {
            if ch.is_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

/// Escape a label for use inside Mermaid double-quoted strings.
fn escape_label(label: &str) -> String {
    label.replace('"', "#quot;")
}

/// Accumulator for Mermaid flowchart lines and already-emitted phantom nodes.
struct MermaidBuilder {
    lines: Vec<String>,
    phantom: HashSet<String>,
}

enum MermaidEdgeStyle {
    Arrow,
    Line,
    Dotted,
    Thick,
}

impl MermaidEdgeStyle {
    fn render(self, label: &str) -> String {
        let arrow = match self {
            Self::Arrow => "-->",
            Self::Line => "---",
            Self::Dotted => "-.->",
            Self::Thick => "==>",
        };
        format!("{arrow}|{label}|", label = escape_label(label))
    }
}

pub(crate) enum MermaidNodeStyle {
    Rectangle,
    Rounded,
    Circle,
    Diamond,
    Cylinder,
    Stadium,
    Hexagon,
}

impl MermaidNodeStyle {
    pub(crate) fn render(self, label: &str) -> String {
        match self {
            Self::Rectangle => format!("[{label}]"),
            Self::Rounded => format!("({label})"),
            Self::Circle => format!("(({label}))"),
            Self::Diamond => format!("{{{label}}}"),
            Self::Cylinder => format!("[({label})]"),
            Self::Stadium => format!("([{label}])"),
            Self::Hexagon => format!("{{{{{label}}}}}"),
        }
    }
}

impl MermaidBuilder {
    fn new() -> Self {
        Self {
            lines: vec!["flowchart LR".to_string()],
            phantom: HashSet::new(),
        }
    }

    fn write_line<W: std::fmt::Display>(&mut self, line: W) {
        self.lines.push(format!("    {line}"));
    }

    /// Emit a single Mermaid node definition if it has not been emitted before.
    fn emit_phantom(&mut self, node_id: &str, definition: String) {
        if self.phantom.insert(node_id.to_owned()) {
            self.write_line(definition);
        }
    }

    /// Emit a phantom node (unless the resource is already known) and an edge
    /// from the given worker to the target.
    fn emit_binding(
        &mut self,
        from: &str,
        to: &str,
        node_label: String,
        node_style: MermaidNodeStyle,
        edge_label: &str,
        edge_style: MermaidEdgeStyle,
    ) {
        self.emit_phantom(
            to,
            format!(
                "{to}{shape}",
                shape = node_style.render(&escape_label(&node_label))
            ),
        );
        self.write_line(format!(
            "{from} {edge} {to}",
            edge = edge_style.render(edge_label)
        ));
    }
}

// Build the Mermaid flowchart source from the collected service graph.

pub(crate) fn build_mermaid(graph: &ServiceGraph) -> String {
    let mut builder = MermaidBuilder::new();

    // Nodes.

    for node in &graph.nodes {
        let node_id = node.mermaid_id();
        let label = escape_label(&node.mermaid_label());
        let definition = format!("{node_id}{}", node.mermaid_style().render(&label));
        builder.emit_phantom(&node_id, definition);
    }

    // Edges from worker bindings.

    for (script_name, bindings) in &graph.worker_bindings {
        let worker_id = format!("worker_{}", sanitise_id(script_name));

        for binding in bindings {
            match binding {
                WorkersBinding::KvNamespace { name, namespace_id } => {
                    let target = format!("kv_{}", sanitise_id(namespace_id));
                    builder.emit_binding(
                        &worker_id,
                        &target,
                        format!("KV: {name}"),
                        MermaidNodeStyle::Cylinder,
                        name,
                        MermaidEdgeStyle::Arrow,
                    );
                }

                WorkersBinding::R2Bucket { name, bucket_name } => {
                    let target = format!("r2_{}", sanitise_id(bucket_name));
                    builder.emit_binding(
                        &worker_id,
                        &target,
                        format!("R2: {bucket_name}"),
                        MermaidNodeStyle::Cylinder,
                        name,
                        MermaidEdgeStyle::Arrow,
                    );
                }

                WorkersBinding::Service { name, service, .. } => {
                    let target = format!("worker_{}", sanitise_id(service));
                    builder.emit_binding(
                        &worker_id,
                        &target,
                        format!("Worker: {service}"),
                        MermaidNodeStyle::Rectangle,
                        name,
                        MermaidEdgeStyle::Arrow,
                    );
                }

                WorkersBinding::D1 { name, id } => {
                    let target = format!("d1_{}", sanitise_id(id));
                    builder.emit_binding(
                        &worker_id,
                        &target,
                        format!("D1: {name}"),
                        MermaidNodeStyle::Cylinder,
                        name,
                        MermaidEdgeStyle::Arrow,
                    );
                }

                WorkersBinding::Queue { name, queue_name } => {
                    let target = format!("queue_{}", sanitise_id(queue_name));
                    builder.emit_binding(
                        &worker_id,
                        &target,
                        format!("Queue: {queue_name}"),
                        MermaidNodeStyle::Stadium,
                        name,
                        MermaidEdgeStyle::Arrow,
                    );
                }

                WorkersBinding::DurableObjectNamespace { name, class_name } => {
                    let target = format!("do_{}", sanitise_id(class_name));
                    builder.emit_binding(
                        &worker_id,
                        &target,
                        format!("DO: {class_name}"),
                        MermaidNodeStyle::Hexagon,
                        name,
                        MermaidEdgeStyle::Arrow,
                    );
                }

                WorkersBinding::Ai { name } => {
                    let target = "ai_workers_ai";
                    builder.emit_binding(
                        &worker_id,
                        target,
                        "Workers AI".to_owned(),
                        MermaidNodeStyle::Stadium,
                        name,
                        MermaidEdgeStyle::Arrow,
                    );
                }

                WorkersBinding::AnalyticsEngine { name, dataset } => {
                    let target = format!("ae_{}", sanitise_id(dataset));
                    builder.emit_binding(
                        &worker_id,
                        &target,
                        format!("AE: {dataset}"),
                        MermaidNodeStyle::Stadium,
                        name,
                        MermaidEdgeStyle::Arrow,
                    );
                }

                WorkersBinding::Hyperdrive { name, id } => {
                    let target = format!("hd_{}", sanitise_id(id));
                    builder.emit_binding(
                        &worker_id,
                        &target,
                        format!("Hyperdrive: {name}"),
                        MermaidNodeStyle::Cylinder,
                        name,
                        MermaidEdgeStyle::Arrow,
                    );
                }

                WorkersBinding::Vectorize { name, index_name } => {
                    let target = format!("vec_{}", sanitise_id(index_name));
                    builder.emit_binding(
                        &worker_id,
                        &target,
                        format!("Vectorize: {index_name}"),
                        MermaidNodeStyle::Cylinder,
                        name,
                        MermaidEdgeStyle::Arrow,
                    );
                }

                WorkersBinding::TailConsumer { service } => {
                    let target = format!("worker_{}", sanitise_id(service));
                    builder.emit_binding(
                        &worker_id,
                        &target,
                        format!("Worker: {service}"),
                        MermaidNodeStyle::Rectangle,
                        "tail",
                        MermaidEdgeStyle::Dotted,
                    );
                }

                WorkersBinding::BrowserRendering { name } => {
                    let target = "browser_rendering";
                    builder.emit_binding(
                        &worker_id,
                        target,
                        "Browser Rendering".to_owned(),
                        MermaidNodeStyle::Stadium,
                        name,
                        MermaidEdgeStyle::Arrow,
                    );
                }

                WorkersBinding::Assets { name } => {
                    let target = "workers_assets";
                    builder.emit_binding(
                        &worker_id,
                        target,
                        "Workers Assets".to_owned(),
                        MermaidNodeStyle::Stadium,
                        name,
                        MermaidEdgeStyle::Arrow,
                    );
                }

                // Configuration-only bindings that do not represent a
                // service dependency.
                WorkersBinding::PlainText { .. }
                | WorkersBinding::SecretText { .. }
                | WorkersBinding::MtlsCertificate { .. }
                | WorkersBinding::VersionMetadata { .. } => {}
            }
        }
    }

    // Zones to workers.

    for (zone_name, worker_script) in &graph.routes {
        let zone_node = format!("zone_{}", sanitise_id(zone_name));
        let worker_node = format!("worker_{}", sanitise_id(worker_script));
        builder.write_line(format!(
            "{zone_node} {edge} {worker_node}",
            edge = MermaidEdgeStyle::Arrow.render("route")
        ));
    }

    builder.lines.join("\n")
}
