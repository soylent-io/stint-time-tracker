# Local Kimai

A Kimai server in Docker (official `kimai/kimai2` image with MySQL) for API checks and the
`tt-provider-kimai` contract tests, HTTP only on `http://localhost:8091`. No Kimai account
or paid plan is needed.

```bash
docker compose -f dev/kimai/docker-compose.yml up -d        # start (first start migrates)
dev/kimai/tokens.sh                                          # user ada + API tokens
dev/kimai/seed.sh                                            # time zone + catalog, see below
docker compose -f dev/kimai/docker-compose.yml down          # stop (keeps data)
docker compose -f dev/kimai/docker-compose.yml down -v       # stop and delete data
```

1. Start it; the web UI is at `http://localhost:8091` (admin `admin@example.test` /
   `stint-admin-local`, local only).
2. `dev/kimai/tokens.sh` creates the normal user `ada` and API tokens for her and the admin
   (Kimai creates tokens only in its web UI, so the script writes them to the database). It
   writes `KIMAI_URL`, `KIMAI_API_TOKEN` (ada) and `KIMAI_ADMIN_API_TOKEN` to
   `dev/kimai/tokens.env` (git-ignored, mode 600; never commit or print the values).
3. `dev/kimai/seed.sh` sets both users' time zone to Europe/Berlin and creates customers Acme
   and Old Customer (hidden), projects Website, Archive (hidden) and Leftover (of the hidden
   customer), activities Meeting (global), Design (Website), Legacy (global, hidden) and
   Cleanup (Archive). Kimai refuses items under hidden parents, so it creates all visible
   and hides them afterwards. Run it once on a fresh database.
4. Run the contract test as ada (writes one entry dated 2001 and deletes it; only against
   localhost):

   ```bash
   set -a; . dev/kimai/tokens.env; set +a
   cargo test -p tt-provider-kimai --test contract -- --ignored --nocapture
   ```

`KIMAI_IMAGE_TAG` picks the image (default `stable`), `KIMAI_PORT` the host port.

To check several running timesheets, set `kimai.timesheet.active_entries.hard_limit` above 1
in the container's `config/packages/local.yaml` and run
`docker compose -f dev/kimai/docker-compose.yml exec kimai /opt/kimai/bin/console kimai:reload --env=prod`
(twice if the first run does not pick it up).
