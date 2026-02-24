use anyhow::{Context as _, Result};
use url::Url;

use cloudflare::framework::client::async_api::Client;

use crate::auth::{KEYRING_USERNAME, SERVICE_NAME, TOKEN_MANAGEMENT_URL};
use crate::cloudflare_ext::ClientExt as _;

/// Permission keys pre-filled on the Cloudflare dashboard token creation page.
/// Each entry is `(key, access_type)`.  All read-only because this tool only
/// inspects resources.
const PERMISSION_KEYS: &[(&str, &str)] = &[
    ("account_settings", "read"),
    ("argotunnel", "read"),
    ("d1", "read"),
    ("queues", "read"),
    ("workers_kv_storage", "read"),
    ("workers_r2", "read"),
    ("workers_routes", "read"),
    ("workers_scripts", "read"),
    ("zone", "read"),
];

/// Token name suggested in the pre-filled creation URL.
const SUGGESTED_TOKEN_NAME: &str = "cloudflare-resource-graph (read-only)";

/// Build a Cloudflare dashboard URL that pre-fills the API token creation form
/// with the permissions this tool requires.
fn build_token_creation_url() -> String {
    let mut url = Url::parse(TOKEN_MANAGEMENT_URL).unwrap();

    // The dashboard accepts a JSON array of `{key, type}` objects.
    let permissions_json: Vec<String> = PERMISSION_KEYS
        .iter()
        .map(|(key, access_type)| format!(r#"{{"key":"{key}","type":"{access_type}"}}"#))
        .collect();
    let permissions_param = format!("[{}]", permissions_json.join(","));

    url.query_pairs_mut()
        .append_pair("permissionGroupKeys", &permissions_param)
        .append_pair("name", SUGGESTED_TOKEN_NAME)
        .append_pair("accountId", "*")
        .append_pair("zoneId", "all");

    url.to_string()
}

/// Interactive login flow: opens the Cloudflare dashboard to create an API
/// token with the right permissions, then asks the user to paste it.
pub(crate) async fn login() -> Result<()> {
    let creation_url = build_token_creation_url();

    eprintln!("Opening the Cloudflare API token creation page in your browser...");
    eprintln!("The form is pre-filled with the permissions this tool needs (all read-only).");
    eprintln!();
    eprintln!("If the browser did not open, visit this URL manually:");
    eprintln!("  {creation_url}");
    eprintln!();

    // Best-effort browser open; the URL is printed above as a fallback.
    let _ = open::that(&creation_url);

    eprintln!("After creating the token, paste it below.");

    let token: String = dialoguer::Password::new()
        .with_prompt("API token")
        .interact()
        .context("Failed to read token from terminal.")?;

    let token = token.trim().to_string();
    if token.is_empty() {
        anyhow::bail!("No token provided.");
    }

    // Verify the token by listing accounts.
    let client = Client::from_token(&token)?;
    let accounts = client.list_accounts().await?;

    eprintln!();
    eprintln!("Token verified. Found {} account(s):", accounts.len());
    for account in &accounts {
        eprintln!("  - {} ({})", account.name, account.id);
    }

    // Persist in the OS keyring.
    let entry = keyring::Entry::new(SERVICE_NAME, KEYRING_USERNAME)
        .context("Failed to access the keyring.")?;
    entry
        .set_password(&token)
        .context("Failed to store token in keyring.")?;

    eprintln!("API token stored securely.");
    Ok(())
}
