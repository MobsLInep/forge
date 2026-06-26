#!/usr/bin/env bash
# Entrypoint for the forge all-in-one container (Dockerfile.allinone):
# launch forge-api + forge-sync, then nginx on the platform-injected $PORT.
# If any of the three exits, tear the container down so the platform restarts it.
set -euo pipefail

: "${PORT:=8080}"
export PORT

# Bake $PORT into the nginx config. envsubst is restricted to ${PORT} so the
# other nginx variables ($host, $remote_addr, $http_upgrade, ...) survive.
envsubst '${PORT}' \
  < /etc/nginx/conf.d/default.conf.template \
  > /etc/nginx/conf.d/default.conf

echo "[entrypoint] api=${API_BIND_ADDR:-?} sync=${SYNC_BIND_ADDR:-?} nginx=:${PORT}"

# forge-api runs DB migrations on boot (embedded), so it needs DATABASE_URL.
forge-api &
api_pid=$!
forge-sync &
sync_pid=$!
nginx -g 'daemon off;' &
nginx_pid=$!

shutdown() {
  kill "$api_pid" "$sync_pid" "$nginx_pid" 2>/dev/null || true
}
trap shutdown TERM INT

# Exit as soon as ANY process dies; the platform's restart policy brings us back.
wait -n "$api_pid" "$sync_pid" "$nginx_pid"
echo "[entrypoint] a process exited — shutting down so the platform can restart"
shutdown
exit 1
