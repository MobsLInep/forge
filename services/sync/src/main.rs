//! forge real-time sync server.
//!
//! Phase 0: an empty placeholder. The WebSocket sync protocol, Redis-backed
//! presence, and pub/sub land in Phase 3. For now it only logs and exits so
//! the crate builds, lints, and tests cleanly.

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    tracing::info!("forge-sync: placeholder — real-time server arrives in Phase 3");
}

#[cfg(test)]
mod tests {
    /// Placeholder test so `cargo test` exercises this crate and CI stays green.
    #[test]
    fn placeholder_builds() {
        assert_eq!(2 + 2, 4);
    }
}
