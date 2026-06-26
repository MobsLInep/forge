# forge-sync — realtime WebSocket collaboration server. Same multi-stage shape
# as services/api/Dockerfile. Build context is the REPO ROOT (forge-sync depends
# on forge-api by path). Build with:
#   docker build -f services/sync/Dockerfile -t forge-sync .
#
# syntax=docker/dockerfile:1.7
FROM rust:1-bookworm AS builder
WORKDIR /build

COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY services ./services

# sharing=locked: built in parallel with services/api/Dockerfile under one
# `docker compose build`; they share these path-keyed cache mounts and otherwise
# race on the registry's .cargo-ok markers ("File exists"). See api Dockerfile.
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/build/target,sharing=locked \
    cargo build --release -p forge-sync --bin forge-sync && \
    cp target/release/forge-sync /usr/local/bin/forge-sync

# --- runtime ---------------------------------------------------------------
FROM debian:bookworm-slim AS runtime
RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates curl && \
    rm -rf /var/lib/apt/lists/*

RUN useradd --system --uid 10001 --user-group forge
COPY --from=builder /usr/local/bin/forge-sync /usr/local/bin/forge-sync

USER forge
ENV SYNC_BIND_ADDR=0.0.0.0:8081
EXPOSE 8081

HEALTHCHECK --interval=15s --timeout=5s --start-period=40s --retries=5 \
  CMD curl -fsS http://localhost:8081/health || exit 1

CMD ["forge-sync"]
