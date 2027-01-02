//! Server-managed institution OIDC configuration lookup and secret resolution.

#![forbid(unsafe_code)]

use sqlx::{PgPool, Row};
use url::Url;
use uuid::Uuid;

/// Opaque failure while loading institution SSO configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstitutionSsoConfigError;

impl std::fmt::Display for InstitutionSsoConfigError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("institution SSO configuration is unavailable")
    }
}
impl std::error::Error for InstitutionSsoConfigError {}

/// Enabled, server-managed OIDC configuration. Client secrets are references only.
#[derive(Clone)]
pub struct InstitutionSsoConfig {
    /// Stable SSO configuration identifier.
    pub id: Uuid,
    /// Public institution slug used to start sign-in.
    pub institution_slug: String,
    /// Exact configured OIDC issuer URL.
    pub issuer_url: String,
    /// OAuth client identifier registered with the institution.
    pub client_id: String,
    /// Secret-manager reference for the OAuth client secret.
    pub client_secret_ref: String,
    /// Expected authorization endpoint from discovery metadata.
    pub authorization_endpoint: String,
    /// Expected token endpoint from discovery metadata.
    pub token_endpoint: String,
    /// Expected JWKS endpoint from discovery metadata.
    pub jwks_uri: String,
    /// Exact callback URL registered with the institution.
    pub redirect_uri: String,
    /// Configured audiences; current sign-in accepts only the client ID.
    pub allowed_audiences: Vec<String>,
    /// Monotonic version for cache invalidation and audit context.
    pub config_version: i32,
}

impl InstitutionSsoConfig {
    /// Returns unique HTTPS hostnames for the issuer and all configured endpoints.
    ///
    /// # Errors
    /// Rejects non-HTTPS, IP-literal, credential-bearing or malformed endpoint URLs.
    pub fn allowed_hosts(&self) -> Result<Vec<String>, InstitutionSsoConfigError> {
        let mut hosts = Vec::new();
        for value in [
            &self.issuer_url,
            &self.authorization_endpoint,
            &self.token_endpoint,
            &self.jwks_uri,
        ] {
            let parsed = Url::parse(value).map_err(|_| InstitutionSsoConfigError)?;
            let Some(host) = parsed.host_str() else {
                return Err(InstitutionSsoConfigError);
            };
            if parsed.scheme() != "https"
                || host.parse::<std::net::IpAddr>().is_ok()
                || !parsed.username().is_empty()
                || parsed.password().is_some()
                || parsed.fragment().is_some()
            {
                return Err(InstitutionSsoConfigError);
            }
            let host = host.to_ascii_lowercase();
            if !hosts.contains(&host) {
                hosts.push(host);
            }
        }
        Ok(hosts)
    }

    /// Resolves a server-managed environment secret reference.
    ///
    /// The deployment platform should inject this environment variable from its
    /// secret manager. Only `env://NAME` references are accepted; arbitrary paths,
    /// URLs and user-supplied references are rejected.
    ///
    /// # Errors
    /// Returns an opaque error for malformed references, missing variables or empty values.
    pub fn resolve_client_secret(&self) -> Result<String, InstitutionSsoConfigError> {
        let name = self
            .client_secret_ref
            .strip_prefix("env://")
            .ok_or(InstitutionSsoConfigError)?;
        if name.is_empty()
            || name.len() > 128
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
        {
            return Err(InstitutionSsoConfigError);
        }
        let secret = std::env::var(name).map_err(|_| InstitutionSsoConfigError)?;
        if secret.is_empty() || secret.len() > 4096 {
            return Err(InstitutionSsoConfigError);
        }
        Ok(secret)
    }

    /// Validates the config's audience contract against the registered client ID.
    #[must_use]
    pub fn has_supported_audience(&self) -> bool {
        self.allowed_audiences.len() == 1 && self.allowed_audiences.first() == Some(&self.client_id)
    }
}

/// PostgreSQL read-only adapter for enabled institution SSO configurations.
#[derive(Clone)]
pub struct PgInstitutionSsoConfigRepository {
    pool: PgPool,
}

impl PgInstitutionSsoConfigRepository {
    /// Creates the repository using the ordinary runtime pool.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Loads the single enabled configuration for an institution slug.
    ///
    /// # Errors
    /// Returns an opaque error when the query fails.
    pub async fn by_institution_slug(
        &self,
        slug: &str,
    ) -> Result<Option<InstitutionSsoConfig>, InstitutionSsoConfigError> {
        if slug.is_empty() || slug.len() > 80 {
            return Ok(None);
        }
        let row = sqlx::query(
            "SELECT config.id, institution.slug AS institution_slug, config.issuer_url, \
                    config.client_id, config.client_secret_ref, config.authorization_endpoint, \
                    config.token_endpoint, config.jwks_uri, config.redirect_uri, \
                    config.allowed_audiences, config.config_version \
             FROM app.institution_sso_configs AS config \
             JOIN app.institutions AS institution ON institution.id = config.institution_id \
             WHERE institution.slug = $1 AND config.enabled = true \
             LIMIT 1",
        )
        .bind(slug)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage_error)?;
        Ok(row.map(|row| config_from_row(&row)))
    }

    /// Loads an enabled configuration by its opaque database identifier.
    ///
    /// # Errors
    /// Returns an opaque error when the query fails.
    pub async fn by_id(
        &self,
        config_id: Uuid,
    ) -> Result<Option<InstitutionSsoConfig>, InstitutionSsoConfigError> {
        let row = sqlx::query(
            "SELECT config.id, institution.slug AS institution_slug, config.issuer_url, \
                    config.client_id, config.client_secret_ref, config.authorization_endpoint, \
                    config.token_endpoint, config.jwks_uri, config.redirect_uri, \
                    config.allowed_audiences, config.config_version \
             FROM app.institution_sso_configs AS config \
             JOIN app.institutions AS institution ON institution.id = config.institution_id \
             WHERE config.id = $1 AND config.enabled = true",
        )
        .bind(config_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage_error)?;
        Ok(row.map(|row| config_from_row(&row)))
    }
}

fn config_from_row(row: &sqlx::postgres::PgRow) -> InstitutionSsoConfig {
    InstitutionSsoConfig {
        id: row.get("id"),
        institution_slug: row.get("institution_slug"),
        issuer_url: row.get("issuer_url"),
        client_id: row.get("client_id"),
        client_secret_ref: row.get("client_secret_ref"),
        authorization_endpoint: row.get("authorization_endpoint"),
        token_endpoint: row.get("token_endpoint"),
        jwks_uri: row.get("jwks_uri"),
        redirect_uri: row.get("redirect_uri"),
        allowed_audiences: row.get("allowed_audiences"),
        config_version: row.get("config_version"),
    }
}

#[allow(clippy::needless_pass_by_value)]
fn storage_error(error: sqlx::Error) -> InstitutionSsoConfigError {
    tracing::error!(error = %error, "institution SSO configuration lookup failed");
    InstitutionSsoConfigError
}

#[cfg(test)]
mod tests {
    use super::InstitutionSsoConfig;

    fn config() -> InstitutionSsoConfig {
        InstitutionSsoConfig {
            id: uuid::Uuid::new_v4(),
            institution_slug: "university".to_owned(),
            issuer_url: "https://sso.example.edu".to_owned(),
            client_id: "uimate-client".to_owned(),
            client_secret_ref: "env://UIMATE_TEST_OIDC_SECRET".to_owned(),
            authorization_endpoint: "https://sso.example.edu/authorize".to_owned(),
            token_endpoint: "https://sso.example.edu/token".to_owned(),
            jwks_uri: "https://sso.example.edu/jwks".to_owned(),
            redirect_uri: "https://api.uimate.example/api/v1/oidc/callback".to_owned(),
            allowed_audiences: vec!["uimate-client".to_owned()],
            config_version: 1,
        }
    }

    #[test]
    fn endpoint_allowlist_is_https_and_host_scoped() {
        assert_eq!(
            config().allowed_hosts().expect("valid hosts"),
            vec!["sso.example.edu".to_owned()]
        );
        let mut invalid = config();
        invalid.token_endpoint = "http://sso.example.edu/token".to_owned();
        assert!(invalid.allowed_hosts().is_err());
        invalid.token_endpoint = "https://127.0.0.1/token".to_owned();
        assert!(invalid.allowed_hosts().is_err());
    }

    #[test]
    fn audience_must_include_the_registered_client_id() {
        assert!(config().has_supported_audience());
        let mut invalid = config();
        invalid.allowed_audiences = vec!["other-client".to_owned()];
        assert!(!invalid.has_supported_audience());
    }

    #[test]
    fn secret_references_reject_non_environment_sources() {
        let mut invalid = config();
        invalid.client_secret_ref = "https://attacker.invalid/secret".to_owned();
        assert!(invalid.resolve_client_secret().is_err());
    }
}
