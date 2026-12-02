#!/usr/bin/env bash
# Creates user "ada" (ROLE_USER) and API tokens for her and the admin in the
# local Kimai. Kimai makes tokens only in its web UI, so they go straight into
# the local database. Writes dev/kimai/tokens.env (mode 600, git-ignored).
set -euo pipefail
cd "$(dirname "$0")/../.."
dc() { docker compose -f dev/kimai/docker-compose.yml "$@"; }
dc exec -T kimai /opt/kimai/bin/console kimai:user:create ada ada@example.test ROLE_USER stint-ada-local >/dev/null 2>&1 || true
gen() { LC_ALL=C tr -dc 'a-f0-9' </dev/urandom | head -c 40 || true; }
admin=$(gen); ada=$(gen)
dc exec -T db mysql -ukimai -pkimai kimai 2>/dev/null <<SQL
DELETE FROM kimai2_access_token WHERE name='stint';
INSERT INTO kimai2_access_token (user_id, token, name) SELECT id, '$admin', 'stint' FROM kimai2_users WHERE email='admin@example.test';
INSERT INTO kimai2_access_token (user_id, token, name) SELECT id, '$ada', 'stint' FROM kimai2_users WHERE username='ada';
SQL
umask 077
printf 'KIMAI_URL=http://localhost:8091\nKIMAI_ADMIN_API_TOKEN=%s\nKIMAI_API_TOKEN=%s\n' "$admin" "$ada" > dev/kimai/tokens.env
echo "wrote dev/kimai/tokens.env (git-ignored; values not printed)"
