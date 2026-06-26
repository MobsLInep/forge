# forge-api — REST API. Multi-stage: build a static-ish release binary on a full
# Rust toolchain, then ship it on a slim Debian runtime.
#
# Build context is the REPO ROOT (the Cargo workspace), not services/api, because
# the workspace members share Cargo.lock and forge-sync depends on forge-api by
# path. Build with:  docker build -f services/api/Dockerfile -t forge-api .
#
# syntax=docker/dockerfile:1.7
FROM rust:1-bookworm AS builder
WORKDIR /build

# Copy the whole workspace. .dockerignore keeps target/ and node_modules out.
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY services ./services

# Cache the cargo registry and target dir across builds (BuildKit). The compiled
# binary lives in the cache mount, so copy it out in the same layer.
# sharing=locked: api and sync images build in parallel (docker compose build)
# and share these cache mounts by target path; without a lock they race on the
# registry's .cargo-ok markers ("File exists (os error 17)"). Locking serializes
# the concurrent unpack while keeping the cache shared.
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/build/target,sharing=locked \
    cargo build --release -p forge-api --bin forge-api && \
    cp target/release/forge-api /usr/local/bin/forge-api

# --- runtime ---------------------------------------------------------------
FROM debian:bookworm-slim AS runtime
# ca-certificates: outbound HTTPS to the key-less AI providers + GitHub.
# curl: container HEALTHCHECK. Migrations are embedded in the binary
# (sqlx::migrate!), so no SQL files are needed at runtime.
RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates curl && \
    rm -rf /var/lib/apt/lists/*

# Run as a non-root user.
RUN useradd --system --uid 10001 --user-group forge
COPY --from=builder /usr/local/bin/forge-api /usr/local/bin/forge-api

USER forge
ENV API_BIND_ADDR=0.0.0.0:8080
EXPOSE 8080

HEALTHCHECK --interval=15s --timeout=5s --start-period=40s --retries=5 \
  CMD curl -fsS http://localhost:8080/health || exit 1

CMD ["forge-api"]
