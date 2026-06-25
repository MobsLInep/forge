# Deploying forge (hosted SaaS)

forge ships as three container images — `forge-api`, `forge-sync`, `forge-web` —
plus Postgres and Redis. This doc covers the one-command local prod bring-up, the
env vars, the registry/deploy workflow, and the CORS/TLS story.

> **AI stays key-less.** None of this requires an AI provider key. The API runs
> the free, key-less fallback chain ending in a deterministic mock, so AI assist
> works out of the box (offline included). See the project `CLAUDE.md` › *AI
> architecture*. `FORGE_AI_OFFLINE=1` forces the mock and skips all outbound AI
> calls — handy for an air-gapped deployment.

## Topology

```
                         ┌──────────────────────────── forge-web (nginx) ───────┐
  browser  ──HTTP/WS──▶  │  serves the SPA                                       │
  (single origin)        │  /api/   ──reverse-proxy──▶  forge-api  :8080         │
                         │  /sync   ──reverse-proxy──▶  forge-sync :8081 (WS)    │
                         └───────────────────────────────────────────────────────┘
                                          │                  │
                                   forge-api ──┐      forge-sync ──┐
                                               ▼                   ▼
                                          Postgres :5432      (Redis :6379, reserved)
```

Only the **web** container publishes a port. The browser talks to a single
origin, so there is **no CORS surface** and TLS terminates in one place. The API
and sync servers, Postgres, and Redis stay on the internal Docker network.

- `forge-web` builds the SPA with `VITE_API_BASE_URL=/api` and
  `VITE_SYNC_BASE_URL=auto`, then nginx (see `apps/web/nginx.conf`) proxies
  `/api/` → api and `/sync` → sync (WebSocket-upgraded). `auto` makes the SPA
  derive `ws(s)://<current-host>/sync` at runtime, so the same image works behind
  any hostname and over TLS without a rebuild.
- Redis is provisioned for the documented sync scale-up path (y/hub Redis-stream
  fanout); the single-instance sync server doesn't require it yet.

## One-command local prod bring-up

```sh
cp .env.prod.example .env.prod
# edit .env.prod — at minimum set a real JWT_SECRET:  openssl rand -hex 32
docker compose -f docker-compose.prod.yml --env-file .env.prod up --build
```

Open **http://localhost:8088**. Stop with `Ctrl-C`; tear down with
`docker compose -f docker-compose.prod.yml --env-file .env.prod down`
(add `-v` to drop the Postgres/Redis volumes).

The web container waits (healthcheck-gated `depends_on`) for api and sync to be
healthy, which in turn wait for Postgres — so a single `up` comes up in order.
Each service has a `HEALTHCHECK` (`/health` for api/sync, `/` for web), visible
in `docker compose ps`.

### Smoke test

```sh
curl -s http://localhost:8088/api/health                 # {"status":"ok",...}
curl -s -X POST http://localhost:8088/api/auth/register \
  -H 'Content-Type: application/json' \
  -d '{"email":"you@example.com","password":"a-good-password","name":"You"}'
```

The register call exercises the full path: browser → nginx → forge-api →
Postgres, returning a JWT.

## Environment variables

Set in `.env.prod` (copy from `.env.prod.example`). Required values have no safe
default.

| Variable | Service | Default | Notes |
| --- | --- | --- | --- |
| `JWT_SECRET` | api, sync | — (**required**) | Signs session tokens. **Must be identical** for api and sync. `openssl rand -hex 32`. |
| `POSTGRES_USER` / `POSTGRES_PASSWORD` / `POSTGRES_DB` | postgres | `forge`/`forge`/`forge` | Compose builds `DATABASE_URL` from these. |
| `WEB_PORT` | web | `8088` | Host port the app is published on. |
| `VITE_API_BASE_URL` | web (build arg) | `/api` | Set an absolute URL for a split-origin deploy. |
| `VITE_SYNC_BASE_URL` | web (build arg) | `auto` | `auto` = derive `ws(s)://host/sync`. Or an absolute `wss://…`. |
| `FORGE_AI_OFFLINE` | api | _(unset)_ | `1` forces the mock AI provider, no outbound AI calls. Still key-less. |
| `FORGE_PUBLIC_URL` | api | `http://localhost:8088/api` | Public origin the API is reachable at; used only to show the GitHub webhook URL. |
| `GITHUB_OAUTH_CLIENT_ID` / `_SECRET` / `_REDIRECT_URL` | api | _(blank)_ | Optional GitHub sign-in. Blank disables it; email/password still works. |
| `API_BIND_ADDR` / `SYNC_BIND_ADDR` | api / sync | `0.0.0.0:8080` / `0.0.0.0:8081` | Set by compose so the ports are reachable in-network. |
| `RUST_LOG` | api, sync | `info` | Standard `tracing`/`env_logger` filter. |
| `API_IMAGE` / `SYNC_IMAGE` / `WEB_IMAGE` | compose | `*:local` | Point at GHCR refs to run prebuilt images instead of `--build`. |

Secrets (`JWT_SECRET`, OAuth secret) come from `.env.prod`, which is gitignored —
never commit it.

## Running from prebuilt images (CI registry)

`.github/workflows/deploy.yml` builds and pushes all three images to GHCR on a
push to `main` and on `v*` tags:

```
ghcr.io/<owner>/forge-api:<tag>
ghcr.io/<owner>/forge-sync:<tag>
ghcr.io/<owner>/forge-web:<tag>
```

To run those instead of building locally, set the image refs and drop `--build`:

```sh
# in .env.prod
API_IMAGE=ghcr.io/<owner>/forge-api:latest
SYNC_IMAGE=ghcr.io/<owner>/forge-sync:latest
WEB_IMAGE=ghcr.io/<owner>/forge-web:latest

docker compose -f docker-compose.prod.yml --env-file .env.prod up -d
```

> The **web** image bakes `VITE_API_BASE_URL` / `VITE_SYNC_BASE_URL` at build
> time. The defaults (`/api`, `auto`) are origin-agnostic and fit almost any
> deploy. A split-origin layout (api/sync on their own hostnames) needs a web
> image built with absolute URLs — rebuild with the build args, or add a build
> matrix entry in the deploy workflow.

## TLS

Terminate TLS in front of the web container — it serves plain HTTP on `:80`
inside the network. Two common options:

- **Reverse proxy / load balancer** (Caddy, Traefik, nginx, or a cloud LB) in
  front of `forge-web`, doing ACME/Let's Encrypt. Because the SPA uses
  `VITE_SYNC_BASE_URL=auto`, it automatically upgrades to `wss://` when the page
  is served over `https://` — no rebuild needed.
- **Publish 443 directly** by mounting certs into the web container and extending
  `nginx.conf` with a `listen 443 ssl` server block.

If you front the stack with your own proxy, point it at the published `WEB_PORT`
and forward WebSocket upgrade headers for `/sync` (the in-container nginx already
does this for its upstreams).

## CORS

The single-origin topology means the browser only ever calls the web origin, so
**CORS doesn't come into play** in the default deploy. forge-api still sends a
permissive CORS layer (`CorsLayer::permissive()`), which is what lets the
desktop app and a split-origin web deploy call it cross-origin. If you expose
the API on its own public hostname, tighten that layer in
`services/api/src/main.rs` to your web origin(s).

## Migrations

Database migrations are **embedded in the binaries** (`sqlx::migrate!`) and run
automatically on api/sync startup against `DATABASE_URL`. There is no separate
migration step or image. First boot creates the schema; later boots are no-ops.

## Desktop app

Packaging and releasing the Tauri desktop app is covered separately in
[desktop-builds.md](./desktop-builds.md).
