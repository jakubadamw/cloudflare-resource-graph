use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

pub(crate) const SERVICE_NAME: &str = env!("CARGO_PKG_NAME");
pub(crate) const KEYRING_USERNAME: &str = "oauth-token";

// Wrangler's public OAuth client ID.
// Swap out for our own ID as soon as Cloudflare permits registering one's own apps.
pub(crate) const CLIENT_ID: &str = "54d11594-84e4-41aa-b438-e81b8fa78ee7";

pub(crate) const TOKEN_URL: &str = "https://dash.cloudflare.com/oauth2/token";

// Persisted token structure.

#[derive(Serialize, Deserialize)]
pub(crate) struct OAuthTokens {
    pub(crate) access_token: String,
    pub(crate) refresh_token: Option<String>,
    /// Seconds since the Unix epoch at which the access token expires.
    pub(crate) expires_at: u64,
}

#[derive(Deserialize)]
pub(crate) struct TokenResponse {
    pub(crate) access_token: String,
    pub(crate) refresh_token: Option<String>,
    /// Lifetime of the access token in seconds.
    pub(crate) expires_in: Option<u64>,
}

// Public API.

/// Retrieve a usable bearer token, checking sources in priority order:
///
/// 1. `CLOUDFLARE_API_TOKEN` environment variable (plain API token).
/// 2. OAuth tokens stored in the OS keyring (refreshing if expired).
pub(crate) async fn get_api_token() -> Result<String> {
    if let Ok(token) = std::env::var("CLOUDFLARE_API_TOKEN") {
        if !token.is_empty() {
            return Ok(token);
        }
    }

    let entry = keyring::Entry::new(SERVICE_NAME, KEYRING_USERNAME)
        .context("Failed to access the keyring.")?;

    let stored = entry
        .get_password()
        .context("No credentials found. Set CLOUDFLARE_API_TOKEN or run the `login` command.")?;

    let mut tokens: OAuthTokens =
        serde_json::from_str(&stored).context("Stored OAuth token is corrupt.")?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();

    // Refresh the access token if it has expired (or will within 30 s).
    if now + 30 >= tokens.expires_at {
        let refresh_token = tokens.refresh_token.as_deref().context(
            "Access token expired and no refresh token is available. Run `login` again.",
        )?;

        tokens = refresh_access_token(refresh_token).await?;
        let json = serde_json::to_string(&tokens)?;
        entry
            .set_password(&json)
            .context("Failed to store refreshed token in keyring.")?;
    }

    Ok(tokens.access_token)
}

// Token refresh.

/// Use a refresh token to obtain a fresh access token.
async fn refresh_access_token(refresh_token: &str) -> Result<OAuthTokens> {
    let client = reqwest::Client::new();
    let response = client
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", CLIENT_ID),
        ])
        .send()
        .await
        .context("Token refresh request failed.")?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response
            .text()
            .await
            .unwrap_or_else(|_| "<unreadable>".to_string());
        anyhow::bail!("Token refresh failed (HTTP {status}): {body}. Run `login` again.");
    }

    let token_response: TokenResponse = response
        .json()
        .await
        .context("Failed to parse refresh response.")?;

    let expires_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + token_response.expires_in.unwrap_or(1800);

    Ok(OAuthTokens {
        access_token: token_response.access_token,
        // The refresh response may or may not include a new refresh token.
        // Fall back to the one we already have.
        refresh_token: token_response
            .refresh_token
            .or_else(|| Some(refresh_token.to_string())),
        expires_at,
    })
}
