use anyhow::{Context as _, Result};
use cloudflare::endpoints::account::list_accounts::ListAccountsParams;
use cloudflare::endpoints::account::{Account, ListAccounts};
use cloudflare::endpoints::cfd_tunnel::Tunnel;
use cloudflare::endpoints::cfd_tunnel::list_tunnels::{ListTunnels, Params as ListTunnelsParams};
use cloudflare::endpoints::r2::r2::{Bucket, ListBuckets};
use cloudflare::endpoints::workers::{ListBindings, ListRoutes, WorkersBinding, WorkersRoute};
use cloudflare::endpoints::workerskv::WorkersKvNamespace;
use cloudflare::endpoints::workerskv::list_namespaces::{ListNamespaces, ListNamespacesParams};
use cloudflare::endpoints::zones::zone::{ListZones, ListZonesParams, Zone};
use cloudflare::framework::Environment;
use cloudflare::framework::auth::Credentials;
use cloudflare::framework::client::ClientConfig;
use cloudflare::framework::client::async_api::Client;
use cloudflare::framework::endpoint::Method;
use cloudflare::framework::endpoint::spec::EndpointSpec;
use cloudflare::framework::response::{ApiResult, ApiSuccess};
use serde::Deserialize;

// Custom endpoints for resources the `cloudflare` crate does not ship.

// Workers.

#[derive(Debug)]
pub struct ListWorkers<'a> {
    pub account_identifier: &'a str,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Worker {
    pub id: String,
}

impl ApiResult for Worker {}

/// Transparent wrapper so we can implement `ApiResult` for a `Vec<Worker>`
/// without hitting orphan-rule restrictions.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct WorkerList(pub Vec<Worker>);

impl ApiResult for WorkerList {}

impl EndpointSpec for ListWorkers<'_> {
    type JsonResponse = WorkerList;
    type ResponseType = ApiSuccess<Self::JsonResponse>;

    fn method(&self) -> Method {
        Method::GET
    }

    fn path(&self) -> String {
        format!("accounts/{}/workers/scripts", self.account_identifier)
    }
}

// D1 databases.

#[derive(Debug)]
pub struct ListD1Databases<'a> {
    pub account_identifier: &'a str,
}

#[derive(Debug, Deserialize, Clone)]
pub struct D1Database {
    pub uuid: String,
    pub name: String,
}

impl ApiResult for D1Database {}

#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct D1DatabaseList(pub Vec<D1Database>);

impl ApiResult for D1DatabaseList {}

impl EndpointSpec for ListD1Databases<'_> {
    type JsonResponse = D1DatabaseList;
    type ResponseType = ApiSuccess<Self::JsonResponse>;

    fn method(&self) -> Method {
        Method::GET
    }

    fn path(&self) -> String {
        format!("accounts/{}/d1/database", self.account_identifier)
    }
}

// Queues.

#[derive(Debug)]
pub struct ListQueues<'a> {
    pub account_identifier: &'a str,
}

#[derive(Debug, Deserialize, Clone)]
pub struct QueueConsumer {
    pub script: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct QueueProducer {
    pub script: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Queue {
    pub queue_id: String,
    pub queue_name: String,
    pub consumers: Vec<QueueConsumer>,
    pub producers: Vec<QueueProducer>,
}

impl ApiResult for Queue {}

#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct QueueList(pub Vec<Queue>);

impl ApiResult for QueueList {}

impl EndpointSpec for ListQueues<'_> {
    type JsonResponse = QueueList;
    type ResponseType = ApiSuccess<Self::JsonResponse>;

    fn method(&self) -> Method {
        Method::GET
    }

    fn path(&self) -> String {
        format!("accounts/{}/queues", self.account_identifier)
    }
}

// Extension trait for the Cloudflare API client.

pub trait ClientExt: Sized {
    fn from_token(token: &str) -> Result<Self>;
    async fn list_accounts(&self) -> Result<Vec<Account>>;
    async fn list_workers(&self, account_id: &str) -> Result<Vec<Worker>>;
    async fn list_bindings(
        &self,
        account_id: &str,
        worker_name: &str,
    ) -> Result<Vec<WorkersBinding>>;
    async fn list_kv_namespaces(&self, account_id: &str) -> Result<Vec<WorkersKvNamespace>>;
    async fn list_r2_buckets(&self, account_id: &str) -> Result<Vec<Bucket>>;
    async fn list_d1_databases(&self, account_id: &str) -> Result<Vec<D1Database>>;
    async fn list_queues(&self, account_id: &str) -> Result<Vec<Queue>>;
    async fn list_tunnels(&self, account_id: &str) -> Result<Vec<Tunnel>>;
    async fn list_routes_for_zone(&self, zone_id: &str) -> Result<Vec<WorkersRoute>>;
    async fn list_zones(&self) -> Result<Vec<Zone>>;
}

impl ClientExt for Client {
    fn from_token(token: &str) -> Result<Self> {
        let credentials = Credentials::UserAuthToken {
            token: token.to_string(),
        };
        Client::new(
            credentials,
            ClientConfig::default(),
            Environment::Production,
        )
        .context("Failed to create Cloudflare API client")
    }

    async fn list_accounts(&self) -> Result<Vec<Account>> {
        let response = self
            .request(&ListAccounts {
                params: Some(ListAccountsParams {
                    per_page: Some(50),
                    ..ListAccountsParams::default()
                }),
            })
            .await
            .map_err(|error| anyhow::anyhow!("Failed to list accounts: {error}"))?;
        Ok(response.result)
    }

    async fn list_workers(&self, account_id: &str) -> Result<Vec<Worker>> {
        let response = self
            .request(&ListWorkers {
                account_identifier: account_id,
            })
            .await
            .map_err(|error| anyhow::anyhow!("Failed to list worker scripts: {error}"))?;
        Ok(response.result.0)
    }

    async fn list_bindings(
        &self,
        account_id: &str,
        worker_name: &str,
    ) -> Result<Vec<WorkersBinding>> {
        let response = self
            .request(&ListBindings {
                account_id,
                script_name: worker_name,
            })
            .await
            .map_err(|error| {
                anyhow::anyhow!("Failed to list bindings for {worker_name}: {error}")
            })?;
        Ok(response.result)
    }

    async fn list_kv_namespaces(&self, account_id: &str) -> Result<Vec<WorkersKvNamespace>> {
        let response = self
            .request(&ListNamespaces {
                account_identifier: account_id,
                params: ListNamespacesParams::default(),
            })
            .await
            .map_err(|error| anyhow::anyhow!("Failed to list KV namespaces: {error}"))?;
        Ok(response.result)
    }

    async fn list_r2_buckets(&self, account_id: &str) -> Result<Vec<Bucket>> {
        let response = self
            .request(&ListBuckets {
                account_identifier: account_id,
            })
            .await
            .map_err(|error| anyhow::anyhow!("Failed to list R2 buckets: {error}"))?;
        Ok(response.result.buckets)
    }

    async fn list_d1_databases(&self, account_id: &str) -> Result<Vec<D1Database>> {
        let response = self
            .request(&ListD1Databases {
                account_identifier: account_id,
            })
            .await
            .map_err(|error| anyhow::anyhow!("Failed to list D1 databases: {error}"))?;
        Ok(response.result.0)
    }

    async fn list_queues(&self, account_id: &str) -> Result<Vec<Queue>> {
        let response = self
            .request(&ListQueues {
                account_identifier: account_id,
            })
            .await
            .map_err(|error| anyhow::anyhow!("Failed to list queues: {error}"))?;
        Ok(response.result.0)
    }

    async fn list_tunnels(&self, account_id: &str) -> Result<Vec<Tunnel>> {
        let response = self
            .request(&ListTunnels {
                account_identifier: account_id,
                params: ListTunnelsParams {
                    is_deleted: Some(false),
                    ..ListTunnelsParams::default()
                },
            })
            .await
            .map_err(|error| anyhow::anyhow!("Failed to list tunnels: {error}"))?;
        Ok(response.result)
    }

    async fn list_routes_for_zone(&self, zone_id: &str) -> Result<Vec<WorkersRoute>> {
        let response = self
            .request(&ListRoutes {
                zone_identifier: zone_id,
            })
            .await
            .map_err(|error| {
                anyhow::anyhow!("Failed to list routes for zone {zone_id}: {error}")
            })?;
        Ok(response.result)
    }

    async fn list_zones(&self) -> Result<Vec<Zone>> {
        let response = self
            .request(&ListZones {
                params: ListZonesParams::default(),
            })
            .await
            .map_err(|error| anyhow::anyhow!("Failed to list zones: {error}"))?;
        Ok(response.result)
    }
}
