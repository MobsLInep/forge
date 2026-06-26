//! Opt-in, no-PII telemetry.
//!
//! A handful of process-lifetime counters — never per-user, per-workspace, or
//! per-request identifiers, so nothing here can identify a person or leak
//! workspace data. The counters are always collected (incrementing an atomic is
//! free) but only *exposed* when `FORGE_TELEMETRY=1`: with it off, `/metrics`
//! returns `404` as if the route didn't exist. The format is Prometheus text so
//! any standard scraper can read it; forge ships nothing off-box itself.

use std::sync::atomic::{AtomicU64, Ordering};

/// A monotonic counter.
#[derive(Default)]
pub struct Counter(AtomicU64);

impl Counter {
    pub fn inc(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
    pub fn get(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

/// Aggregate, non-identifying service counters.
#[derive(Default)]
pub struct Telemetry {
    /// Whether `/metrics` is exposed. Counting always happens; this only gates
    /// the endpoint.
    pub enabled: bool,
    pub requests_total: Counter,
    pub ai_requests_total: Counter,
    pub rate_limited: Counter,
    pub auth_failures: Counter,
    pub webhooks_received: Counter,
    pub webhooks_rejected: Counter,
}

impl Telemetry {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Default::default()
        }
    }

    /// Render the counters as Prometheus text exposition format.
    pub fn render_prometheus(&self) -> String {
        let mut out = String::new();
        let mut metric = |name: &str, help: &str, value: u64| {
            out.push_str(&format!("# HELP {name} {help}\n"));
            out.push_str(&format!("# TYPE {name} counter\n"));
            out.push_str(&format!("{name} {value}\n"));
        };
        metric(
            "forge_requests_total",
            "HTTP requests handled.",
            self.requests_total.get(),
        );
        metric(
            "forge_ai_requests_total",
            "AI-assist endpoint calls.",
            self.ai_requests_total.get(),
        );
        metric(
            "forge_rate_limited_total",
            "Requests rejected by the rate limiter.",
            self.rate_limited.get(),
        );
        metric(
            "forge_auth_failures_total",
            "Requests rejected for failed authentication.",
            self.auth_failures.get(),
        );
        metric(
            "forge_webhooks_received_total",
            "GitHub webhook deliveries received.",
            self.webhooks_received.get(),
        );
        metric(
            "forge_webhooks_rejected_total",
            "GitHub webhook deliveries rejected (bad signature, etc.).",
            self.webhooks_rejected.get(),
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_renders() {
        let t = Telemetry::new(true);
        t.requests_total.inc();
        t.requests_total.inc();
        t.rate_limited.inc();
        let text = t.render_prometheus();
        assert!(text.contains("forge_requests_total 2"));
        assert!(text.contains("forge_rate_limited_total 1"));
        assert!(text.contains("# TYPE forge_requests_total counter"));
    }

    #[test]
    fn renders_no_identifying_labels() {
        // No metric carries a label set — nothing per-user/workspace/request.
        let text = Telemetry::new(true).render_prometheus();
        assert!(
            !text.contains('{'),
            "metrics must not carry label dimensions"
        );
    }
}
