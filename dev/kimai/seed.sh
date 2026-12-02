#!/usr/bin/env bash
# Seeds the local Kimai through its API with the admin token from
# dev/kimai/tokens.env: customers, projects, global and project-specific
# activities (one hidden of each), and Europe/Berlin as admin's and ada's time
# zone. Run once after tokens.sh. Never prints tokens.
set -euo pipefail
cd "$(dirname "$0")/../.."
set -a; . dev/kimai/tokens.env; set +a
url="${KIMAI_URL:-http://localhost:8091}"
case "$url" in http://localhost*|http://127.0.0.1*) ;; *) echo "seeds only localhost" >&2; exit 1;; esac

api() { # method path [json] → body; fails on HTTP errors
  curl -sS --fail-with-body -X "$1" "$url/api/$2" -H "Authorization: Bearer $KIMAI_ADMIN_API_TOKEN" \
    -H 'Content-Type: application/json' ${3:+--data "$3"}
}
id() { python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])'; }
user_id() { api GET "users?term=$1" | python3 -c 'import json,sys; print(json.load(sys.stdin)[0]["id"])'; }

for u in admin ada; do
  api PATCH "users/$(user_id "$u")/preferences" '[{"name":"timezone","value":"Europe/Berlin"}]' >/dev/null
done
# Kimai refuses records under hidden parents: create visible, hide at the end.
acme=$(api POST customers '{"name":"Acme","country":"DE","currency":"EUR","timezone":"Europe/Berlin"}' | id)
old=$(api POST customers '{"name":"Old Customer","country":"DE","currency":"EUR","timezone":"Europe/Berlin"}' | id)
website=$(api POST projects "{\"name\":\"Website\",\"customer\":$acme}" | id)
archive=$(api POST projects "{\"name\":\"Archive\",\"customer\":$old}" | id)
api POST projects "{\"name\":\"Leftover\",\"customer\":$old}" >/dev/null
api POST activities '{"name":"Meeting"}' >/dev/null
api POST activities "{\"name\":\"Design\",\"project\":$website}" >/dev/null
legacy=$(api POST activities '{"name":"Legacy"}' | id)
api POST activities "{\"name\":\"Cleanup\",\"project\":$archive}" >/dev/null
api PATCH "activities/$legacy" '{"visible":false}' >/dev/null
api PATCH "projects/$archive" '{"visible":false}' >/dev/null
api PATCH "customers/$old" '{"visible":false}' >/dev/null
echo "seeded: 2 customers, 3 projects, 4 activities; time zone Europe/Berlin"
