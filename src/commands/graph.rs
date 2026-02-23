use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use anyhow::Result;
use cloudflare::endpoints::workers::WorkersBinding;
use graphs_tui::{RenderOptions, render_mermaid_to_tui};
use indicatif::{ProgressBar, ProgressStyle};
use itertools::Itertools as _;

use futures::future::join_all;

use cloudflare::framework::client::async_api::Client;

use crate::cloudflare_ext::ClientExt as _;
use crate::mermaid::build_mermaid;
use crate::nodes::{D1Database, KeyValueNamespace, Node, NodeKey, Queue, R2Bucket, Zone};

// Intermediate representation collected from the Cloudflare API.

pub(crate) struct ServiceGraph {
    pub(crate) nodes: Vec<Box<dyn Node>>,
    /// `(worker_name, bindings)` for every worker whose bindings we managed
    /// to fetch.
    pub(crate) worker_bindings: Vec<(String, Vec<WorkersBinding>)>,
    /// Deduplicated `(zone_name, worker_name)` pairs from routes.
    pub(crate) routes: Vec<(String, String)>,
}

/// Extract the target [`NodeKey`] from a worker binding, if the binding
/// represents a service dependency (as opposed to a configuration-only
/// binding like `PlainText` or `SecretText`).
fn binding_target(binding: &WorkersBinding) -> Option<NodeKey> {
    match binding {
        WorkersBinding::KvNamespace { namespace_id, .. } => {
            Some(NodeKey::KvNamespace(namespace_id.clone()))
        }
        WorkersBinding::R2Bucket { bucket_name, .. } => {
            Some(NodeKey::R2Bucket(bucket_name.clone()))
        }
        WorkersBinding::Service { service, .. } | WorkersBinding::TailConsumer { service } => {
            Some(NodeKey::Worker(service.clone()))
        }
        WorkersBinding::D1 { id, .. } => Some(NodeKey::D1(id.clone())),
        WorkersBinding::Queue { queue_name, .. } => Some(NodeKey::Queue(queue_name.clone())),
        WorkersBinding::DurableObjectNamespace { class_name, .. } => {
            Some(NodeKey::DurableObject(class_name.clone()))
        }
        WorkersBinding::Ai { .. } => Some(NodeKey::WorkersAi),
        WorkersBinding::AnalyticsEngine { dataset, .. } => {
            Some(NodeKey::AnalyticsEngine(dataset.clone()))
        }
        WorkersBinding::Hyperdrive { id, .. } => Some(NodeKey::Hyperdrive(id.clone())),
        WorkersBinding::Vectorize { index_name, .. } => {
            Some(NodeKey::Vectorize(index_name.clone()))
        }
        WorkersBinding::BrowserRendering { .. } => Some(NodeKey::BrowserRendering),
        WorkersBinding::Assets { .. } => Some(NodeKey::WorkersAssets),
        WorkersBinding::PlainText { .. }
        | WorkersBinding::SecretText { .. }
        | WorkersBinding::MtlsCertificate { .. }
        | WorkersBinding::VersionMetadata { .. } => None,
    }
}

// Graph operations on the service graph.

impl ServiceGraph {
    /// Build a forward-adjacency map of the graph.
    fn adjacency(&self) -> HashMap<NodeKey, Vec<NodeKey>> {
        let mut adjacency_map: HashMap<NodeKey, Vec<NodeKey>> = HashMap::new();

        // Edges from worker bindings.
        for (worker_name, bindings) in &self.worker_bindings {
            let source = NodeKey::Worker(worker_name.clone());
            let targets: Vec<_> = bindings.iter().filter_map(binding_target).collect();
            adjacency_map.entry(source).or_default().extend(targets);
        }

        // Edges from zone routes.  Routes store (zone_name, worker_script).
        // Resolve the zone name to its canonical ID so that edges connect to
        // the same Zone node used in node definitions.
        let zone_name_to_id: HashMap<&str, &str> = self
            .nodes
            .iter()
            .filter(|node| matches!(node.node_key(), NodeKey::Zone(_)))
            .map(|node| (node.display_name(), node.canonical_id()))
            .collect();

        for (zone_name, worker_script) in &self.routes {
            let zone_key = zone_name_to_id.get(zone_name.as_str()).map_or_else(
                || NodeKey::Zone(zone_name.clone()),
                |zone_id| NodeKey::Zone((*zone_id).to_owned()),
            );
            adjacency_map
                .entry(zone_key)
                .or_default()
                .push(NodeKey::Worker(worker_script.clone()));
        }

        adjacency_map
    }

    /// Find all nodes whose ID or human-readable name matches the given string.
    pub(crate) fn lookup_nodes_by_id(&self, id: &str) -> Vec<NodeKey> {
        let mut matches: Vec<NodeKey> = self
            .nodes
            .iter()
            .filter(|node| node.lookup_strings().contains(&id))
            .map(|node| node.node_key())
            .collect();

        // Phantom nodes that only appear through bindings (D1, Queue,
        // Durable Object, Workers AI, Analytics Engine, Hyperdrive,
        // Vectorize, Browser Rendering, Workers Assets).
        let binding_matches: HashSet<_> = self
            .worker_bindings
            .iter()
            .flat_map(|(_, bindings)| bindings)
            .filter_map(|binding| {
                let key = binding_target(binding)?;
                let is_match = match binding {
                    WorkersBinding::D1 { name, id: d1_id } => d1_id == id || name == id,
                    WorkersBinding::Queue { name, queue_name } => queue_name == id || name == id,
                    WorkersBinding::DurableObjectNamespace { name, class_name } => {
                        class_name == id || name == id
                    }
                    WorkersBinding::Ai { name } => name == id || id == "workers-ai",
                    WorkersBinding::AnalyticsEngine { name, dataset } => {
                        dataset == id || name == id
                    }
                    WorkersBinding::Hyperdrive { name, id: hd_id } => hd_id == id || name == id,
                    WorkersBinding::Vectorize { name, index_name } => {
                        index_name == id || name == id
                    }
                    WorkersBinding::BrowserRendering { name } => {
                        name == id || id == "browser-rendering"
                    }
                    WorkersBinding::Assets { name } => name == id || id == "workers-assets",
                    // Workers, KV, R2 are already covered by the nodes collection.
                    _ => false,
                };
                is_match.then_some(key)
            })
            .collect();

        matches.extend(binding_matches);

        // Deduplicate: a node might match via multiple paths.
        matches.into_iter().unique().collect()
    }

    /// Return a human-readable description of a node, suitable for display in
    /// interactive selection prompts.
    pub(crate) fn describe_node(&self, key: &NodeKey) -> String {
        self.nodes
            .iter()
            .find(|node| node.node_key() == *key)
            .map_or_else(|| key.to_string(), |node| node.describe())
    }

    /// Compute the set of nodes reachable from `root` by following directed
    /// edges (breadth-first).
    fn reachable_from(&self, root: &NodeKey) -> HashSet<NodeKey> {
        let adjacency = self.adjacency();
        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();

        visited.insert(root.clone());
        queue.push_back(root.clone());

        while let Some(node) = queue.pop_front() {
            if let Some(neighbours) = adjacency.get(&node) {
                for neighbour in neighbours {
                    if visited.insert(neighbour.clone()) {
                        queue.push_back(neighbour.clone());
                    }
                }
            }
        }

        visited
    }

    /// Retain only the nodes (and their edges) that appear in `keep`.
    fn filter_to(&mut self, keep: &HashSet<NodeKey>) {
        // Pre-compute which zone names survive before mutating self.nodes.
        let kept_zone_names: HashSet<String> = self
            .nodes
            .iter()
            .filter(|node| {
                matches!(node.node_key(), NodeKey::Zone(_)) && keep.contains(&node.node_key())
            })
            .map(|node| node.display_name().to_owned())
            .collect();

        self.nodes.retain(|node| keep.contains(&node.node_key()));
        self.worker_bindings
            .retain(|(name, _)| keep.contains(&NodeKey::Worker(name.clone())));
        self.routes.retain(|(zone_name, worker)| {
            kept_zone_names.contains(zone_name) && keep.contains(&NodeKey::Worker(worker.clone()))
        });
    }
}

/// Look up a resource in the service graph by ID and interactively
/// disambiguate if more than one resource matches.
///
/// This is a reusable routine: the same logic applies whenever a user-supplied
/// identifier needs to be resolved to a single graph node (e.g. for the
/// `--root` flag, for deletion, etc.).
pub(crate) fn resolve_node_by_id(graph: &ServiceGraph, id: &str) -> Result<NodeKey> {
    let matches = graph.lookup_nodes_by_id(id);
    match matches.len() {
        0 => anyhow::bail!("No resource found matching \"{id}\"."),
        1 => Ok(matches.into_iter().next().unwrap()),
        _ => {
            let labels: Vec<String> = matches.iter().map(|key| graph.describe_node(key)).collect();
            eprintln!("Multiple resources match \"{id}\".");
            let selection =
                dialoguer::Select::with_theme(&dialoguer::theme::ColorfulTheme::default())
                    .with_prompt("Select one")
                    .items(&labels)
                    .default(0)
                    .interact()?;
            Ok(matches.into_iter().nth(selection).unwrap())
        }
    }
}

// Fetch everything and render.
pub(crate) async fn print_graph(
    account_id: Option<String>,
    root: Option<String>,
    output_format: crate::OutputFormat,
) -> Result<()> {
    let token = crate::auth::get_api_token().await?;
    let client = Client::from_token(&token)?;

    // Phase 1 has two steps: resolve account ID and list zones.
    let progress_bar = Arc::new(ProgressBar::new(2));
    progress_bar.set_style(
        ProgressStyle::with_template(
            "{spinner:.green} [{elapsed_precise}] [{bar:30.cyan/blue}] {pos}/{len} {msg}",
        )
        .unwrap()
        .progress_chars("=>-"),
    );
    progress_bar.set_message("Loading account data...");

    // Resolve the account ID and list zones concurrently (zones don't need the account ID).
    let progress_bar_for_account = Arc::clone(&progress_bar);
    let progress_bar_for_zones = Arc::clone(&progress_bar);
    let (account_id, zones_result) = tokio::join!(
        async {
            let result = match account_id {
                Some(id) => Ok(id),
                None => {
                    let accounts = client.list_accounts().await?;
                    match accounts.len() {
                        0 => anyhow::bail!("No accounts found for the given API token."),
                        1 => {
                            progress_bar_for_account.println(format!(
                                "Using account: {} ({})",
                                accounts[0].name, accounts[0].id
                            ));
                            Ok(accounts[0].id.clone())
                        }
                        _ => {
                            progress_bar_for_account.println(
                                "Multiple accounts found. Please specify --account-id:".to_string(),
                            );
                            for account in &accounts {
                                progress_bar_for_account
                                    .println(format!("  {} ({})", account.name, account.id));
                            }
                            anyhow::bail!("Multiple accounts found.");
                        }
                    }
                }
            };
            progress_bar_for_account.inc(1);
            result
        },
        async {
            let result = client.list_zones().await;
            progress_bar_for_zones.inc(1);
            result
        },
    );
    let account_id = account_id?;

    // Only keep zones belonging to this account.
    let zones: Vec<_> = zones_result?
        .into_iter()
        .filter(|zone| zone.account.id == account_id)
        .collect();

    // Grow the progress bar to account for Phase 2 tasks:
    // 1 (list_workers) + 1 (list_kv_namespaces) + 1 (list_r2_buckets)
    // + 1 (list_d1_databases) + 1 (list_queues) + zone_count (routes).
    let phase_two_base_steps = 5 + zones.len() as u64;
    progress_bar.set_length(2 + phase_two_base_steps);
    progress_bar.set_message("Fetching resources...");

    // Fetch everything else concurrently. Workers chain into bindings, zones chain into routes.
    let progress_bar_for_workers = Arc::clone(&progress_bar);
    let progress_bar_for_kv = Arc::clone(&progress_bar);
    let progress_bar_for_r2 = Arc::clone(&progress_bar);
    let progress_bar_for_d1 = Arc::clone(&progress_bar);
    let progress_bar_for_queues = Arc::clone(&progress_bar);
    let progress_bar_for_routes = Arc::clone(&progress_bar);
    let (workers_result, kv_namespaces, r2_buckets, d1_databases, queues, routes) = tokio::join!(
        async {
            let workers = client.list_workers(&account_id).await?;
            progress_bar_for_workers.inc(1);
            progress_bar_for_workers.set_message("Fetching worker bindings...");

            // Now we know how many workers there are — grow the bar.
            progress_bar_for_workers.inc_length(workers.len() as u64);

            let worker_bindings: Vec<_> = join_all(workers.iter().map(|worker| {
                let client = &client;
                let account_id = &account_id;
                let progress_bar_inner = Arc::clone(&progress_bar_for_workers);
                async move {
                    let result = client.list_bindings(account_id, &worker.id).await;
                    progress_bar_inner.inc(1);
                    (worker.id.clone(), result)
                }
            }))
            .await
            .into_iter()
            .filter_map(|(worker_id, result)| match result {
                Ok(bindings) => Some((worker_id, bindings)),
                Err(error) => {
                    progress_bar_for_workers.println(format!(
                        "Warning: failed to fetch bindings for {worker_id}: {error}"
                    ));
                    None
                }
            })
            .collect();
            Ok::<_, anyhow::Error>((workers, worker_bindings))
        },
        async {
            let result = client.list_kv_namespaces(&account_id).await;
            progress_bar_for_kv.inc(1);
            result
        },
        async {
            let result = client.list_r2_buckets(&account_id).await;
            progress_bar_for_r2.inc(1);
            result
        },
        async {
            let result = client.list_d1_databases(&account_id).await;
            progress_bar_for_d1.inc(1);
            result
        },
        async {
            let result = client.list_queues(&account_id).await;
            progress_bar_for_queues.inc(1);
            result
        },
        async {
            join_all(zones.iter().map(|zone| {
                let client = &client;
                let progress_bar_inner = Arc::clone(&progress_bar_for_routes);
                async move {
                    let result = client.list_routes_for_zone(&zone.id).await;
                    progress_bar_inner.inc(1);
                    (zone.name.clone(), zone.id.clone(), result)
                }
            }))
            .await
            .into_iter()
            .flat_map(|(zone_name, zone_id, result)| match result {
                Ok(zone_routes) => zone_routes
                    .into_iter()
                    .filter_map(|route| route.script.map(|script| (zone_name.clone(), script)))
                    .collect::<Vec<_>>(),
                Err(error) => {
                    progress_bar_for_routes.println(format!(
                        "Warning: failed to fetch routes for zone {zone_id}: {error}"
                    ));
                    Vec::new()
                }
            })
            .unique()
            .collect::<Vec<(String, String)>>()
        },
    );
    let (workers, worker_bindings) = workers_result?;
    let kv_namespaces = kv_namespaces?;
    let r2_buckets = r2_buckets?;
    let d1_databases = d1_databases?;
    let queues = queues?;

    progress_bar.finish_and_clear();

    // Assemble the service graph.
    let mut nodes: Vec<Box<dyn Node>> = Vec::new();
    nodes.extend(
        workers
            .into_iter()
            .map(|worker| Box::new(worker) as Box<dyn Node>),
    );
    nodes.extend(kv_namespaces.into_iter().map(|kv| {
        Box::new(KeyValueNamespace {
            id: kv.id,
            title: kv.title,
        }) as Box<dyn Node>
    }));
    nodes.extend(
        r2_buckets
            .into_iter()
            .map(|bucket| Box::new(R2Bucket { name: bucket.name }) as Box<dyn Node>),
    );
    nodes.extend(d1_databases.into_iter().map(|database| {
        Box::new(D1Database {
            id: database.uuid,
            name: database.name,
        }) as Box<dyn Node>
    }));
    nodes.extend(queues.into_iter().map(|queue| {
        Box::new(Queue {
            id: queue.queue_id,
            name: queue.queue_name,
        }) as Box<dyn Node>
    }));
    nodes.extend(zones.into_iter().map(|zone| {
        Box::new(Zone {
            id: zone.id,
            name: zone.name,
        }) as Box<dyn Node>
    }));

    let mut service_graph = ServiceGraph {
        nodes,
        worker_bindings,
        routes,
    };

    if service_graph.nodes.is_empty() {
        eprintln!("No services found in the account.");
        return Ok(());
    }

    // If --root was specified, filter to only the root node and its reachable
    // subgraph.
    if let Some(root_id) = root {
        let root_key = resolve_node_by_id(&service_graph, &root_id)?;
        let reachable = service_graph.reachable_from(&root_key);
        service_graph.filter_to(&reachable);
    }

    let mermaid = build_mermaid(&service_graph);

    match output_format {
        crate::OutputFormat::Mermaid => {
            println!("{mermaid}");
        }
        crate::OutputFormat::Graph => {
            let options = RenderOptions {
                ascii: false,
                ..RenderOptions::default()
            };
            let rendered = render_mermaid_to_tui(&mermaid, options)
                .map_err(|error| anyhow::anyhow!("Failed to render graph: {error:?}"))?;
            println!("{}", rendered.output);
        }
    }

    Ok(())
}
