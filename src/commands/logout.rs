use anyhow::{Context as _, Result};

use crate::auth::{KEYRING_USERNAME, SERVICE_NAME, TOKEN_MANAGEMENT_URL};

/// Remove the stored API token from the keyring and point the user to the
/// dashboard so they can revoke it.
pub(crate) async fn logout() -> Result<()> {
    let entry = keyring::Entry::new(SERVICE_NAME, KEYRING_USERNAME)
        .context("Failed to access the keyring.")?;

    match entry.delete_credential() {
        Ok(()) => {
            eprintln!("Local credentials removed.");
        }
        Err(keyring::Error::NoEntry) => {
            eprintln!("No stored credentials to remove.");
        }
        Err(error) => {
            return Err(error).context("Failed to remove credentials from keyring.");
        }
    }

    eprintln!();
    eprintln!("To revoke the token, visit the Cloudflare dashboard:");
    eprintln!("  {TOKEN_MANAGEMENT_URL}");

    Ok(())
}
