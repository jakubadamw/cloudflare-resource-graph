use anyhow::{Context as _, Result};

pub(crate) const SERVICE_NAME: &str = env!("CARGO_PKG_NAME");
pub(crate) const KEYRING_USERNAME: &str = "api-token";

/// Cloudflare dashboard page for managing API tokens.
pub(crate) const TOKEN_MANAGEMENT_URL: &str = "https://dash.cloudflare.com/profile/api-tokens";

/// Retrieve a usable API token, checking sources in priority order:
///
/// 1. `CLOUDFLARE_API_TOKEN` environment variable.
/// 2. Token stored in the OS keyring (via the `login` command).
pub(crate) fn get_api_token() -> Result<String> {
    if let Ok(token) = std::env::var("CLOUDFLARE_API_TOKEN")
        && !token.is_empty()
    {
        return Ok(token);
    }

    let entry = keyring::Entry::new(SERVICE_NAME, KEYRING_USERNAME)
        .context("Failed to access the keyring.")?;

    entry
        .get_password()
        .context("No credentials found. Set CLOUDFLARE_API_TOKEN or run the `login` command.")
}
