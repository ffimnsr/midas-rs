//! TLS connector selection for Postgres connections.
//!
//! The compiled-in backend is chosen by Cargo features:
//!
//! * `tls-rustls` — pure-Rust TLS. Preferred when both TLS features are enabled.
//! * `tls-native-tls` (implied by `openssl-vendored`) — OpenSSL / SChannel / Security
//!   Framework through `native-tls`.
//!
//! With neither feature the client connects without TLS, which still works for
//! `sslmode=disable` and for local development servers.
//!
//! `postgres` decides whether TLS is actually negotiated from the URL's `sslmode`
//! parameter; the connector here only supplies the capability.

use postgres::Client;

use crate::Result;

/// Connect to a Postgres URL using the compiled-in TLS backend.
pub(crate) fn connect(database_url: &str) -> Result<Client> {
  #[cfg(feature = "tls-rustls")]
  {
    connect_rustls(database_url)
  }

  #[cfg(all(not(feature = "tls-rustls"), feature = "tls-native-tls"))]
  {
    connect_native_tls(database_url)
  }

  #[cfg(not(any(feature = "tls-rustls", feature = "tls-native-tls")))]
  {
    Client::connect(database_url, postgres::NoTls).map_err(Into::into)
  }
}

/// Build a rustls connector that trusts the operating system's root store.
///
/// Private CAs are supported as long as they are installed in the OS trust
/// store. Certificate verification always runs; there is no insecure mode.
#[cfg(feature = "tls-rustls")]
fn connect_rustls(database_url: &str) -> Result<Client> {
  use std::sync::Arc;

  use postgres_rustls::tokio_rustls::rustls::{
    self,
    ClientConfig,
    RootCertStore,
  };
  use postgres_rustls::{
    tokio_rustls,
    MakeTlsConnector,
  };

  let mut roots = RootCertStore::empty();
  let certificates = rustls_native_certs::load_native_certs();
  for error in &certificates.errors {
    tracing::warn!(%error, "failed to read a system root certificate");
  }
  let (added, ignored) = roots.add_parsable_certificates(certificates.certs);
  if added == 0 {
    // Not fatal: `sslmode=disable` never negotiates TLS, and an operator may
    // still connect to a server that presents a certificate we cannot verify.
    tracing::warn!("no system root certificates were loaded; TLS verification will fail");
  } else if ignored > 0 {
    tracing::debug!(ignored, "ignored unparseable system root certificates");
  }

  let config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
    .with_safe_default_protocol_versions()
    .map_err(|error| crate::Error::config(format!("TLS configuration error: {error}")))?
    .with_root_certificates(roots)
    .with_no_client_auth();
  let connector = tokio_rustls::TlsConnector::from(Arc::new(config));

  Client::connect(database_url, MakeTlsConnector::new(connector)).map_err(crate::Error::from)
}

/// Build a `native-tls` connector using the platform trust store.
#[cfg(feature = "tls-native-tls")]
#[cfg_attr(feature = "tls-rustls", allow(dead_code))]
fn connect_native_tls(database_url: &str) -> Result<Client> {
  let connector = native_tls::TlsConnector::builder()
    .build()
    .map_err(|error| crate::Error::config(format!("failed to initialize TLS: {error}")))?;

  Client::connect(
    database_url,
    postgres_native_tls::MakeTlsConnector::new(connector),
  )
  .map_err(crate::Error::from)
}
