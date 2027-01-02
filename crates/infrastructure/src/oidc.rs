//! Institution-managed OpenID Connect relying-party integration.
//!
//! Issuers and endpoint hosts are server-managed allowlisted configuration.
//! Discovery follows no redirects, and only the validated issuer subject is
//! returned as identity; email and display claims are never account keys.

#![forbid(unsafe_code)]

use std::{collections::HashSet, future::Future, io, pin::Pin, time::Duration};

use openidconnect::{
    AccessTokenHash, AsyncHttpClient, AuthorizationCode, ClientId, ClientSecret, CsrfToken,
    HttpRequest, HttpResponse, IssuerUrl, Nonce, OAuth2TokenResponse, PkceCodeChallenge,
    PkceCodeVerifier, RedirectUrl, Scope,
    core::{CoreAuthenticationFlow, CoreClient, CoreProviderMetadata},
    reqwest,
};
use sha2::{Digest, Sha256};
use url::Url;

/// Opaque failure returned by the institutional OIDC adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OidcProviderError {
    /// The configured issuer, redirect or endpoint is not trusted.
    InvalidConfiguration,
    /// Provider discovery failed or returned inconsistent metadata.
    DiscoveryFailed,
    /// The authorization or token exchange failed.
    ExchangeFailed,
    /// The provider response did not contain a valid ID token.
    InvalidIdentity,
}

impl std::fmt::Display for OidcProviderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::InvalidConfiguration => "institutional OIDC configuration is invalid",
            Self::DiscoveryFailed => "institutional OIDC discovery failed",
            Self::ExchangeFailed => "institutional OIDC exchange failed",
            Self::InvalidIdentity => "institutional OIDC identity was rejected",
        })
    }
}
impl std::error::Error for OidcProviderError {}

/// Server-side material to persist before redirecting the browser to the provider.
pub struct OidcAuthorizationStart {
    /// Authorization URL to which the browser is redirected.
    pub authorization_url: Url,
    /// SHA-256 digest of OAuth state for one-time database lookup.
    pub(crate) state_hash: Vec<u8>,
    /// SHA-256 digest of the OIDC nonce for one-time database lookup.
    pub(crate) nonce_hash: Vec<u8>,
    /// PKCE verifier; encrypt before persisting and never return to the browser.
    pub(crate) pkce_verifier: String,
    /// Raw OIDC nonce; encrypt before persisting and never return to the browser.
    pub(crate) nonce: String,
}

impl OidcAuthorizationStart {
    /// Builds server-side authorization material for an already validated callback URL.
    ///
    /// The caller must generate cryptographically random state, nonce and PKCE
    /// verifier values. Raw protocol values are retained only in this server-side
    /// object and are redacted from Debug output.
    ///
    /// # Errors
    /// Returns an error when the authorization URL or protocol values are invalid.
    pub fn from_server_material(
        authorization_url: Url,
        state: &str,
        nonce: String,
        pkce_verifier: String,
    ) -> Result<Self, OidcProviderError> {
        if authorization_url.scheme() != "https"
            || authorization_url.host_str().is_none()
            || !(16..=256).contains(&state.len())
            || !(16..=256).contains(&nonce.len())
            || !(43..=128).contains(&pkce_verifier.len())
        {
            return Err(OidcProviderError::InvalidConfiguration);
        }
        Ok(Self {
            authorization_url,
            state_hash: Sha256::digest(state.as_bytes()).to_vec(),
            nonce_hash: Sha256::digest(nonce.as_bytes()).to_vec(),
            pkce_verifier,
            nonce,
        })
    }
}

impl std::fmt::Debug for OidcAuthorizationStart {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OidcAuthorizationStart")
            .field("authorization_url", &"[REDACTED]")
            .field("state_hash", &"[REDACTED]")
            .field("nonce_hash", &"[REDACTED]")
            .field("pkce_verifier", &"[REDACTED]")
            .finish()
    }
}

/// Verified provider identity. Subject is the only stable account-linking key.
#[derive(Clone, PartialEq, Eq)]
pub struct VerifiedOidcIdentity {
    issuer: String,
    subject: String,
}

#[cfg(test)]
pub(crate) fn verified_identity_for_test(issuer: &str, subject: &str) -> VerifiedOidcIdentity {
    VerifiedOidcIdentity {
        issuer: issuer.to_owned(),
        subject: subject.to_owned(),
    }
}

impl VerifiedOidcIdentity {
    /// Returns the exact verified issuer URL.
    #[must_use]
    pub fn issuer(&self) -> &str {
        &self.issuer
    }

    /// Returns the stable provider subject. Never replace this with email.
    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }
}

impl std::fmt::Debug for VerifiedOidcIdentity {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("VerifiedOidcIdentity")
            .field("issuer", &self.issuer)
            .field("subject", &"[REDACTED]")
            .finish()
    }
}

/// HTTP client that validates every OIDC discovery, JWKS and token endpoint request.
#[derive(Clone)]
struct AllowlistedHttpClient {
    client: reqwest::Client,
    allowed_hosts: HashSet<String>,
}

impl AllowlistedHttpClient {
    fn new(allowed_hosts: HashSet<String>) -> Result<Self, OidcProviderError> {
        let client = reqwest::ClientBuilder::new()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .no_proxy()
            .build()
            .map_err(|_| OidcProviderError::InvalidConfiguration)?;
        Ok(Self {
            client,
            allowed_hosts,
        })
    }
}

impl<'c> AsyncHttpClient<'c> for AllowlistedHttpClient {
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = Result<HttpResponse, Self::Error>> + Send + 'c>>;

    fn call(&'c self, request: HttpRequest) -> Self::Future {
        Box::pin(async move {
            let url = Url::parse(&request.uri().to_string()).map_err(io::Error::other)?;
            if !is_trusted_https_url(&url, &self.allowed_hosts) {
                return Err(io::Error::other("OIDC endpoint is outside the allowlist"));
            }

            let response = self
                .client
                .request(request.method().clone(), url)
                .headers(request.headers().clone())
                .body(request.body().clone())
                .send()
                .await
                .map_err(io::Error::other)?;

            if response
                .content_length()
                .is_some_and(|length| length > 1_048_576)
            {
                return Err(io::Error::other("OIDC response exceeds size limit"));
            }

            let status = response.status();
            let headers = response.headers().clone();
            let mut body = Vec::new();
            let mut response = response;
            while let Some(chunk) = response.chunk().await.map_err(io::Error::other)? {
                if body.len().saturating_add(chunk.len()) > 1_048_576 {
                    return Err(io::Error::other("OIDC response exceeds size limit"));
                }
                body.extend_from_slice(&chunk);
            }

            let mut builder = openidconnect::http::Response::<()>::builder().status(status);
            for (name, value) in &headers {
                builder = builder.header(name, value);
            }
            builder.body(body).map_err(io::Error::other)
        })
    }
}

/// Trusted institutional `OpenID` Connect client.
type AuthorizationStarter =
    dyn Fn() -> Result<OidcAuthorizationStart, OidcProviderError> + Send + Sync;
type AuthorizationCompleter = dyn Fn(
        String,
        String,
        String,
    ) -> Pin<Box<dyn Future<Output = Result<VerifiedOidcIdentity, OidcProviderError>> + Send>>
    + Send
    + Sync;

/// Exact server-managed endpoints expected from OIDC discovery metadata.
#[derive(Debug, Clone, Copy)]
pub struct OidcExpectedEndpoints<'a> {
    /// Exact HTTPS authorization endpoint URL.
    pub authorization_endpoint: &'a str,
    /// Exact HTTPS token endpoint URL.
    pub token_endpoint: &'a str,
    /// Exact HTTPS JSON Web Key Set endpoint URL.
    pub jwks_uri: &'a str,
}

/// Server-configured institutional identity provider with validated endpoints.
pub struct InstitutionalOidcProvider {
    start: Box<AuthorizationStarter>,
    complete: Box<AuthorizationCompleter>,
}

impl InstitutionalOidcProvider {
    /// Discovers and validates a server-configured institution issuer.
    ///
    /// The issuer and all discovery endpoints must use HTTPS and have exact
    /// hostnames in the server-managed allowlist. The client secret must come
    /// from a secret manager, not from a user request or this database row.
    ///
    /// # Errors
    /// Returns an error when configuration, discovery metadata or endpoints are invalid.
    #[allow(clippy::too_many_lines)] // Keeps endpoint trust checks and client construction auditable in one place.
    pub async fn discover(
        issuer: &str,
        client_id: &str,
        client_secret: &str,
        redirect_uri: &str,
        expected_endpoints: &OidcExpectedEndpoints<'_>,
        allowed_hosts: &[String],
    ) -> Result<Self, OidcProviderError> {
        let allowed_hosts: HashSet<String> = allowed_hosts
            .iter()
            .map(|host| host.trim().to_ascii_lowercase())
            .filter(|host| !host.is_empty())
            .collect();
        let issuer_url = IssuerUrl::new(issuer.to_owned())
            .map_err(|_| OidcProviderError::InvalidConfiguration)?;
        let issuer_parsed = issuer_url.url();
        if !is_trusted_https_url(issuer_parsed, &allowed_hosts)
            || client_id.trim().is_empty()
            || client_secret.is_empty()
        {
            return Err(OidcProviderError::InvalidConfiguration);
        }

        let parsed_redirect_url =
            Url::parse(redirect_uri).map_err(|_| OidcProviderError::InvalidConfiguration)?;
        if parsed_redirect_url.scheme() != "https"
            || parsed_redirect_url.host_str().is_none()
            || !parsed_redirect_url.username().is_empty()
            || parsed_redirect_url.password().is_some()
            || parsed_redirect_url.fragment().is_some()
        {
            return Err(OidcProviderError::InvalidConfiguration);
        }

        let http_client = AllowlistedHttpClient::new(allowed_hosts.clone())?;
        let metadata = CoreProviderMetadata::discover_async(issuer_url.clone(), &http_client)
            .await
            .map_err(|_| OidcProviderError::DiscoveryFailed)?;

        if metadata.issuer().url().as_str() != issuer_url.url().as_str()
            || metadata.authorization_endpoint().url().as_str()
                != expected_endpoints.authorization_endpoint
            || !metadata.token_endpoint().is_some_and(|endpoint| {
                endpoint.url().as_str() == expected_endpoints.token_endpoint
                    && is_trusted_https_url(endpoint.url(), &allowed_hosts)
            })
            || metadata.jwks_uri().url().as_str() != expected_endpoints.jwks_uri
            || !is_trusted_https_url(metadata.authorization_endpoint().url(), &allowed_hosts)
            || !is_trusted_https_url(metadata.jwks_uri().url(), &allowed_hosts)
        {
            return Err(OidcProviderError::DiscoveryFailed);
        }

        let token_endpoint = metadata
            .token_endpoint()
            .cloned()
            .ok_or(OidcProviderError::DiscoveryFailed)?;
        let client = CoreClient::from_provider_metadata(
            metadata,
            ClientId::new(client_id.to_owned()),
            Some(ClientSecret::new(client_secret.to_owned())),
        )
        .set_token_uri(token_endpoint)
        .set_redirect_uri(
            RedirectUrl::new(parsed_redirect_url.to_string())
                .map_err(|_| OidcProviderError::InvalidConfiguration)?,
        );

        let authorize_client = client.clone();
        let authorize_hosts = allowed_hosts.clone();
        let start = Box::new(move || {
            let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();
            let (authorization_url, state, nonce) = authorize_client
                .authorize_url(
                    CoreAuthenticationFlow::AuthorizationCode,
                    CsrfToken::new_random,
                    Nonce::new_random,
                )
                .add_scope(Scope::new("openid".to_owned()))
                .set_pkce_challenge(pkce_challenge)
                .url();

            if !is_trusted_https_url(&authorization_url, &authorize_hosts) {
                return Err(OidcProviderError::DiscoveryFailed);
            }

            Ok(OidcAuthorizationStart {
                authorization_url,
                state_hash: Sha256::digest(state.secret().as_bytes()).to_vec(),
                nonce_hash: Sha256::digest(nonce.secret().as_bytes()).to_vec(),
                pkce_verifier: pkce_verifier.secret().to_owned(),
                nonce: nonce.secret().to_owned(),
            })
        });

        let exchange_client = client;
        let exchange_http_client = http_client;
        let expected_issuer = issuer.to_owned();
        let complete = Box::new(move |code: String, pkce_verifier: String, nonce: String| {
            let client = exchange_client.clone();
            let http_client = exchange_http_client.clone();
            let expected_issuer = expected_issuer.clone();
            Box::pin(async move {
                if code.is_empty()
                    || code.len() > 4096
                    || pkce_verifier.is_empty()
                    || pkce_verifier.len() > 256
                    || nonce.is_empty()
                    || nonce.len() > 256
                {
                    return Err(OidcProviderError::InvalidIdentity);
                }

                let token_response = client
                    .exchange_code(AuthorizationCode::new(code))
                    .set_pkce_verifier(PkceCodeVerifier::new(pkce_verifier))
                    .request_async(&http_client)
                    .await
                    .map_err(|_| OidcProviderError::ExchangeFailed)?;

                let id_token = token_response
                    .extra_fields()
                    .id_token()
                    .ok_or(OidcProviderError::InvalidIdentity)?;
                let nonce = Nonce::new(nonce);
                let id_token_verifier = client.id_token_verifier();
                let claims = id_token
                    .claims(&id_token_verifier, &nonce)
                    .map_err(|_| OidcProviderError::InvalidIdentity)?;

                if let Some(expected_access_token_hash) = claims.access_token_hash() {
                    let actual_access_token_hash = AccessTokenHash::from_token(
                        token_response.access_token(),
                        id_token
                            .signing_alg()
                            .map_err(|_| OidcProviderError::InvalidIdentity)?,
                        id_token
                            .signing_key(&id_token_verifier)
                            .map_err(|_| OidcProviderError::InvalidIdentity)?,
                    )
                    .map_err(|_| OidcProviderError::InvalidIdentity)?;
                    if actual_access_token_hash != *expected_access_token_hash {
                        return Err(OidcProviderError::InvalidIdentity);
                    }
                }

                let issuer = claims.issuer().url().as_str().to_owned();
                let subject = claims.subject().as_str().to_owned();
                if issuer != expected_issuer
                    || subject.is_empty()
                    || subject.len() > 255
                    || subject.chars().any(char::is_control)
                {
                    return Err(OidcProviderError::InvalidIdentity);
                }

                Ok(VerifiedOidcIdentity { issuer, subject })
            })
                as Pin<
                    Box<
                        dyn Future<Output = Result<VerifiedOidcIdentity, OidcProviderError>> + Send,
                    >,
                >
        });

        Ok(Self { start, complete })
    }

    /// Starts the authorization-code flow with state, nonce and PKCE.
    ///
    /// Persist the hashes and encrypted PKCE verifier before returning the URL.
    ///
    /// # Errors
    /// Returns an error if the provider creates an unsafe or malformed URL.
    pub fn start_authorization(&self) -> Result<OidcAuthorizationStart, OidcProviderError> {
        (self.start)()
    }

    /// Exchanges a one-time authorization code and verifies the ID token.
    ///
    /// State and nonce must already have been matched and atomically consumed
    /// from PostgreSQL by the caller. Only issuer plus subject are returned.
    ///
    /// # Errors
    /// Returns an error for failed exchange, signature, issuer, audience or nonce checks.
    pub async fn complete_authorization(
        &self,
        code: &str,
        pkce_verifier: &str,
        nonce: &str,
    ) -> Result<VerifiedOidcIdentity, OidcProviderError> {
        (self.complete)(code.to_owned(), pkce_verifier.to_owned(), nonce.to_owned()).await
    }
}

fn is_trusted_https_url(url: &Url, allowed_hosts: &HashSet<String>) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && host.parse::<std::net::IpAddr>().is_err()
        && allowed_hosts.contains(&host.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_endpoint_requires_https_and_exact_allowlisted_host() {
        let hosts = HashSet::from(["sso.example.edu".to_owned()]);
        assert!(is_trusted_https_url(
            &Url::parse("https://sso.example.edu/.well-known/openid-configuration")
                .expect("valid URL"),
            &hosts
        ));
        assert!(!is_trusted_https_url(
            &Url::parse("http://sso.example.edu/.well-known/openid-configuration")
                .expect("valid URL"),
            &hosts
        ));
        assert!(!is_trusted_https_url(
            &Url::parse("https://sso.example.edu.attacker.invalid/").expect("valid URL"),
            &hosts
        ));
        assert!(!is_trusted_https_url(
            &Url::parse("https://127.0.0.1/").expect("valid URL"),
            &hosts
        ));
    }

    #[test]
    fn authorization_start_debug_redacts_protocol_secrets() {
        let start = OidcAuthorizationStart {
            authorization_url: Url::parse(
                "https://sso.example.edu/authorize?state=state-secret&nonce=nonce-secret",
            )
            .expect("valid URL"),
            state_hash: vec![1; 32],
            nonce_hash: vec![2; 32],
            pkce_verifier: "pkce-verifier-secret".to_owned(),
            nonce: "nonce-secret".to_owned(),
        };
        let debug = format!("{start:?}");
        assert!(!debug.contains("state-secret"));
        assert!(!debug.contains("nonce-secret"));
        assert!(!debug.contains("pkce-verifier-secret"));
    }
}
