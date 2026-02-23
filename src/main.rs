mod auth;
mod cloudflare_ext;
mod commands;
mod mermaid;
mod nodes;

use std::str::FromStr;

use structopt::StructOpt;

/// Output format for the `graph` command.
#[derive(Debug, Clone, Copy)]
pub(crate) enum OutputFormat {
    /// Rendered terminal graph (default).
    Graph,
    /// Raw Mermaid markup.
    Mermaid,
}

impl FromStr for OutputFormat {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "graph" => Ok(Self::Graph),
            "mermaid" => Ok(Self::Mermaid),
            other => Err(format!("unknown output format: {other}")),
        }
    }
}

/// Visualise Cloudflare service dependencies as a terminal graph.
#[derive(StructOpt, Debug)]
#[structopt()]
enum Cli {
    /// Log in to Cloudflare via OAuth 2.0 and store the token securely.
    Login,
    /// Revoke the stored OAuth token and remove local credentials.
    Logout,
    /// Print a dependency graph of all services in the account.
    Graph {
        /// Cloudflare account ID. If not provided, the first account found is used.
        #[structopt(long)]
        account_id: Option<String>,
        /// Only display the subgraph reachable from the resource with this ID.
        #[structopt(long)]
        root: Option<String>,
        /// Output format: "graph" for a rendered terminal graph, "mermaid" for raw Mermaid markup.
        #[structopt(long, default_value = "graph", possible_values = &["graph", "mermaid"])]
        output: OutputFormat,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::from_args();
    match cli {
        Cli::Login => commands::login::login().await,
        Cli::Logout => commands::logout::logout().await,
        Cli::Graph {
            account_id,
            root,
            output,
        } => commands::graph::print_graph(account_id, root, output).await,
    }
}
