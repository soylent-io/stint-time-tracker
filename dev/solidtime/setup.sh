#!/usr/bin/env bash
# Starts and seeds a local solidtime at http://localhost:8765. See README.md.
set -euo pipefail
cd "$(dirname "$0")"
first_run=false
if [[ ! -f laravel.env ]]; then
  first_run=true
  cp laravel.env.template laravel.env
  docker run --rm "solidtime/solidtime:${SOLIDTIME_IMAGE_TAG:-latest}" php artisan self-host:generate-keys >> laravel.env
  chmod 600 laravel.env
fi
docker compose up -d --wait
docker compose exec -T app php artisan migrate --force >/dev/null
# Personal access client for API tokens, once per database.
if $first_run; then
  docker compose exec -T app php artisan passport:client --personal --name=API -n >/dev/null
fi
docker compose exec -T app php artisan tinker --execute="$(sed 1d seed.php)"
docker compose exec -T app sh -c 'cat /tmp/stint-tokens.env && rm /tmp/stint-tokens.env' > tokens.env
chmod 600 tokens.env
echo "tokens written to dev/solidtime/tokens.env"
