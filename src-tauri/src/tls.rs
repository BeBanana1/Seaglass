//! TLS client configuration for the WebSockets opened by the app (Jam relay, gitea#25; device
//! tunnel, gitea#430; TIDAL's Pushkin service, #35). Certificates are checked by the system's
//! verifier, as `reqwest` does.

use std::sync::{Arc, OnceLock};

/// Built once (#276): on Android each build goes through the platform verifier's JNI setup.
/// A failure is not kept, so the next connection tries again.
pub(crate) fn client() -> Result<Arc<rustls::ClientConfig>, String> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    if let Some(config) = CONFIG.get() {
        return Ok(Arc::clone(config));
    }
    let config = build()?;
    Ok(Arc::clone(CONFIG.get_or_init(|| config)))
}

fn build() -> Result<Arc<rustls::ClientConfig>, String> {
    use rustls_platform_verifier::BuilderVerifierExt;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_platform_verifier()
        .map_err(|e| e.to_string())?
        .with_no_client_auth();
    Ok(Arc::new(config))
}
