use anyhow::{Context as _, Result};

use crate::auth::{CLIENT_ID, KEYRING_USERNAME, OAuthTokens, SERVICE_NAME};

const REVOKE_URL: &str = "https://dash.cloudflare.com/oauth2/revoke";

/// Revoke the stored OAuth tokens and remove them from the keyring.
pub(crate) async fn logout() -> Result<()> {
    let entry = keyring::Entry::new(SERVICE_NAME, KEYRING_USERNAME)
        .context("Failed to access the keyring.")?;

    let stored = match entry.get_password() {
        Ok(value) => value,
        Err(_) => {
            eprintln!("No stored credentials to remove.");
            return Ok(());
        }
    };

    // Try to revoke the refresh token server-side so the token family is
    // invalidated.  This is best-effort – we still delete local credentials
    // even if the revocation request fails.
    if let Ok(tokens) = serde_json::from_str::<OAuthTokens>(&stored) {
        if let Some(refresh_token) = &tokens.refresh_token {
            let client = reqwest::Client::new();
            let result = client
                .post(REVOKE_URL)
                .form(&[("token", refresh_token.as_str()), ("client_id", CLIENT_ID)])
                .send()
                .await;

            match result {
                Ok(response) if response.status().is_success() => {
                    eprintln!("Refresh token revoked.");
                }
                Ok(response) => {
                    eprintln!(
                        "Warning: revocation endpoint returned HTTP {}.",
                        response.status()
                    );
                }
                Err(error) => {
                    eprintln!("Warning: failed to contact revocation endpoint: {error}.");
                }
            }
        }
    }

    entry
        .delete_credential()
        .context("Failed to remove credentials from keyring.")?;

    eprintln!("Logged out. Local credentials removed.");
    Ok(())
}
