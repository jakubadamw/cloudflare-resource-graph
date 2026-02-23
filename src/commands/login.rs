use anyhow::{Context as _, Result};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngExt as _;
use sha2::{Digest as _, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::AsyncBufReadExt as _;
use url::Url;

use cloudflare::framework::client::async_api::Client;

use crate::auth::{
    CLIENT_ID, KEYRING_USERNAME, OAuthTokens, SERVICE_NAME, TOKEN_URL, TokenResponse,
};
use crate::cloudflare_ext::ClientExt as _;

const AUTH_URL: &str = "https://dash.cloudflare.com/oauth2/auth";

const CALLBACK_HOST: &str = "localhost";
const CALLBACK_PORT: u16 = 8976;

/// Scopes required for exploring account resources (matching Wrangler's OAuth client).
const SCOPES: &[&str] = &[
    "account:read",
    "user:read",
    "workers:write",
    "workers_kv:write",
    "workers_routes:write",
    "workers_scripts:write",
    "workers_tail:read",
    "d1:write",
    "queues:write",
    "connectivity:admin",
    "zone:read",
    "offline_access",
];

/// Characters allowed in a PKCE code verifier (RFC 7636 §4.1).
const PKCE_CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";

// Public API.

/// Interactive OAuth 2.0 login flow using the authorisation-code grant with
/// PKCE.  Opens a browser, waits for the redirect callback on a local server,
/// exchanges the authorisation code for tokens, verifies them, and stores
/// everything in the OS keyring.
pub(crate) async fn login() -> Result<()> {
    // Generate PKCE verifier and challenge.
    let code_verifier = generate_pkce_verifier(96);
    let code_challenge = pkce_s256_challenge(&code_verifier);

    // Generate a random state for CSRF protection.
    let state = generate_random_string(32);

    // Build the authorisation URL.
    let scopes = SCOPES.join(" ");
    let redirect_uri = format!("http://{CALLBACK_HOST}:{CALLBACK_PORT}/oauth/callback");

    let mut auth_url = Url::parse(AUTH_URL).unwrap();
    auth_url
        .query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", CLIENT_ID)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("scope", &scopes)
        .append_pair("state", &state)
        .append_pair("code_challenge", &code_challenge)
        .append_pair("code_challenge_method", "S256");

    // Start the local callback server *before* opening the browser so the port
    // is ready when the redirect arrives.
    let listener = tokio::net::TcpListener::bind((CALLBACK_HOST, CALLBACK_PORT))
        .await
        .context("Failed to bind the local callback server.")?;

    eprintln!("Opening the Cloudflare authorisation page in your browser...");
    open::that(auth_url.as_str()).context("Failed to open browser.")?;
    eprintln!("Waiting for authorisation...");

    // Wait for the redirect.
    let authorisation_code = wait_for_callback(&listener, &state).await?;

    // Exchange the authorisation code for tokens.
    let tokens = exchange_code(&authorisation_code, &code_verifier, &redirect_uri).await?;

    // Verify the token by listing accounts.
    let client = Client::from_token(&tokens.access_token)?;
    let accounts = client.list_accounts().await?;

    eprintln!("Logged in. Found {} account(s):", accounts.len());
    for account in &accounts {
        eprintln!("  - {} ({})", account.name, account.id);
    }

    // Persist in the OS keyring.
    let json = serde_json::to_string(&tokens)?;
    let entry = keyring::Entry::new(SERVICE_NAME, KEYRING_USERNAME)
        .context("Failed to access the keyring.")?;
    entry
        .set_password(&json)
        .context("Failed to store token in keyring.")?;

    eprintln!("OAuth token stored securely.");
    Ok(())
}

// PKCE helpers.

/// Generate a random PKCE code verifier of the given length.
fn generate_pkce_verifier(length: usize) -> String {
    let mut rng = rand::rng();
    (0..length)
        .map(|_| {
            let index = rng.random_range(0..PKCE_CHARSET.len());
            PKCE_CHARSET[index] as char
        })
        .collect()
}

/// Compute the S256 PKCE code challenge: `BASE64URL(SHA256(verifier))`.
fn pkce_s256_challenge(verifier: &str) -> String {
    let hash = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(hash)
}

/// Generate a random alphanumeric string of the given length.
fn generate_random_string(length: usize) -> String {
    let mut rng = rand::rng();
    (0..length)
        .map(|_| {
            let index = rng.random_range(0..PKCE_CHARSET.len());
            PKCE_CHARSET[index] as char
        })
        .collect()
}

// Local callback server.

/// Accept exactly one HTTP request on the callback listener, extract the
/// authorisation code and validate the state parameter.
async fn wait_for_callback(
    listener: &tokio::net::TcpListener,
    expected_state: &str,
) -> Result<String> {
    let (stream, _addr) = listener
        .accept()
        .await
        .context("Failed to accept callback connection.")?;

    let mut reader = tokio::io::BufReader::new(stream);

    // Read the HTTP request line (e.g. "GET /oauth/callback?code=…&state=… HTTP/1.1").
    let mut request_line = String::new();
    reader
        .read_line(&mut request_line)
        .await
        .context("Failed to read callback request.")?;

    let path = request_line
        .split_whitespace()
        .nth(1)
        .context("Malformed HTTP request from callback.")?;

    // Parse the query parameters.
    let callback_url = Url::parse(&format!("http://{CALLBACK_HOST}:{CALLBACK_PORT}{path}"))
        .context("Failed to parse callback URL.")?;

    let params: std::collections::HashMap<_, _> = callback_url.query_pairs().collect();

    // Validate CSRF state.
    let received_state = params
        .get("state")
        .context("No state parameter in callback.")?;
    if received_state != expected_state {
        anyhow::bail!("State mismatch – possible CSRF attack.");
    }

    let code = params
        .get("code")
        .context("No authorisation code in callback.")?
        .to_string();

    // Send a minimal HTTP response so the browser shows a friendly message.
    let body = "<!DOCTYPE html><html><body><h1>Authorisation successful</h1>\
                <p>You can close this tab and return to the terminal.</p></body></html>";
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len(),
    );

    // Retrieve the inner stream from the BufReader so we can write back.
    let mut stream = reader.into_inner();
    tokio::io::AsyncWriteExt::write_all(&mut stream, response.as_bytes())
        .await
        .ok(); // Best effort – the important part is the code.

    Ok(code)
}

// Token exchange.

/// Exchange an authorisation code for an access/refresh token pair.
async fn exchange_code(code: &str, code_verifier: &str, redirect_uri: &str) -> Result<OAuthTokens> {
    let client = reqwest::Client::new();
    let response = client
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("client_id", CLIENT_ID),
            ("code_verifier", code_verifier),
        ])
        .send()
        .await
        .context("Token exchange request failed.")?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response
            .text()
            .await
            .unwrap_or_else(|_| "<unreadable>".to_string());
        anyhow::bail!("Token exchange failed (HTTP {status}): {body}");
    }

    let token_response: TokenResponse = response
        .json()
        .await
        .context("Failed to parse token response.")?;

    let expires_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + token_response.expires_in.unwrap_or(1800);

    Ok(OAuthTokens {
        access_token: token_response.access_token,
        refresh_token: token_response.refresh_token,
        expires_at,
    })
}
