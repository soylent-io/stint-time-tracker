#!/usr/bin/env bash
# Records wiremock fixtures for tt-provider-solidtime from the seeded local
# instance (setup.sh). Responses hold seeded test data only, never tokens.
set -euo pipefail
cd "$(dirname "$0")"
set -a; . ./tokens.env; set +a
out=../../crates/tt-provider-solidtime/tests/fixtures
api=http://localhost:${SOLIDTIME_PORT:-8765}/api/v1
call() { # token method path [body]
  curl -s -X "$2" -H "Authorization: Bearer $1" -H "Accept: application/json" \
    -H "Content-Type: application/json" ${4:+--data "$4"} "$api/$3"
}
own=$SOLIDTIME_OWNER_API_TOKEN emp=$SOLIDTIME_EMPLOYEE_API_TOKEN
pretty() { python3 -m json.tool --indent 2 > "$out/$1"; }
json_get() { python3 -c 'import json,sys; print(json.load(sys.stdin)["data"]'"$1"')'; }

call "$own" GET users/me | pretty me.json
call "$own" GET users/me/memberships | pretty memberships_two.json
memberships=$(call "$emp" GET users/me/memberships)
pretty memberships_one.json <<< "$memberships"
org=$(json_get '[0]["organization"]["id"]' <<< "$memberships")
member=$(json_get '[0]["id"]' <<< "$memberships")
call "$emp" GET "organizations/$org/clients?archived=all" | pretty clients.json
call "$emp" GET "organizations/$org/projects?archived=all" | pretty projects.json
call "$emp" GET "organizations/$org/tasks?done=all" | pretty tasks.json
project=$(call "$emp" GET "organizations/$org/projects" | json_get '[0]["id"]')
task=$(call "$emp" GET "organizations/$org/tasks" | python3 -c 'import json,sys; print([t["id"] for t in json.load(sys.stdin)["data"] if t["project_id"]=="'"$project"'"][0])')
call "$emp" GET "organizations/$org/members" | pretty forbidden.json
call "$emp" GET users/me/time-entries/active | pretty active_none.json

# Removes the employee's entries the recording creates, also after a failure.
cleanup() {
  call "$emp" GET "organizations/$org/time-entries?member_id=$member&start=2026-11-29T00:00:00Z&end=2026-12-01T00:00:00Z&limit=500" \
    | python3 -c 'import json,sys; print(" ".join(e["id"] for e in json.load(sys.stdin)["data"]))' \
    | tr ' ' '\n' | while read -r e; do
      if [[ -n $e ]]; then call "$emp" DELETE "organizations/$org/time-entries/$e" > /dev/null; fi
    done
}
cleanup
trap cleanup EXIT

body='{"member_id":"'$member'","project_id":"'$project'","task_id":"'$task'","start":"2026-11-30T08:00:00Z","billable":false,"description":"Design review"}'
call "$emp" POST "organizations/$org/time-entries" "$body" | pretty entry_running.json
id=$(json_get '["id"]' < "$out/entry_running.json")
call "$emp" POST "organizations/$org/time-entries" "$body" | pretty still_running.json
call "$emp" PUT "organizations/$org/time-entries/$id" '{"end":"2026-11-30T09:30:00Z"}' | pretty entry_stopped.json
call "$emp" POST "organizations/$org/time-entries" \
  '{"member_id":"'$member'","start":"2026-11-30T10:00:00Z","end":"2026-11-30T11:00:00Z","billable":false,"description":null}' > /dev/null
call "$emp" GET "organizations/$org/time-entries?member_id=$member&start=2026-11-29T00:00:00Z&end=2026-12-01T00:00:00Z&limit=500" \
  | pretty entries.json
curl -s -H "Authorization: Bearer invalid" -H "Accept: application/json" "$api/users/me" | pretty unauthenticated.json
echo "fixtures written to $out"
