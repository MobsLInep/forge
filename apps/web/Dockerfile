# forge web app — built as a static SPA, served by nginx which also
# reverse-proxies the API and sync backends (see nginx.conf). Single exposed
# origin, no CORS, TLS-terminate-here.
#
# Build context is the REPO ROOT (pnpm workspace: @forge/web depends on
# @forge/shared). Build with:  docker build -f apps/web/Dockerfile -t forge-web .
#
# The backend URLs are baked at build time (Vite). The defaults below assume the
# single-origin nginx proxy, so the same image runs behind any hostname/TLS:
#   VITE_API_BASE_URL=/api   -> nginx /api/ -> forge-api
#   VITE_SYNC_BASE_URL=auto  -> ws(s)://<host>/sync -> forge-sync
# Override the build args for a split-origin deploy (absolute URLs).
#
# syntax=docker/dockerfile:1.7
# Node 22: corepack's pinned pnpm (see root package.json `packageManager`) relies
# on the `node:sqlite` builtin, which lands in Node 22 — Node 20 can't run it.
FROM node:22-bookworm-slim AS builder
WORKDIR /build
RUN corepack enable

# Workspace manifests first for better layer caching of the install step.
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml tsconfig.base.json ./
COPY apps/web/package.json apps/web/
COPY apps/desktop/package.json apps/desktop/
COPY packages/shared/package.json packages/shared/
RUN --mount=type=cache,id=pnpm,target=/root/.local/share/pnpm/store \
    pnpm install --frozen-lockfile

# Now the sources.
COPY packages ./packages
COPY apps/web ./apps/web
COPY tsconfig.base.json ./

ARG VITE_API_BASE_URL=/api
ARG VITE_SYNC_BASE_URL=auto
ARG VITE_FORGE_MOCK=
ENV VITE_API_BASE_URL=$VITE_API_BASE_URL \
    VITE_SYNC_BASE_URL=$VITE_SYNC_BASE_URL \
    VITE_FORGE_MOCK=$VITE_FORGE_MOCK

# Build @forge/shared then @forge/web (desktop excluded — no Tauri toolchain).
RUN pnpm -r --filter=!@forge/desktop build

# --- runtime ---------------------------------------------------------------
FROM nginx:1.27-alpine AS runtime
RUN apk add --no-cache curl
COPY apps/web/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=builder /build/apps/web/dist /usr/share/nginx/html

EXPOSE 80
HEALTHCHECK --interval=15s --timeout=5s --start-period=10s --retries=5 \
  CMD curl -fsS http://localhost:80/ || exit 1

CMD ["nginx", "-g", "daemon off;"]
