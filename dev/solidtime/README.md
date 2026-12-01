# Local solidtime

A solidtime server in Docker for API checks and the `tt-provider-solidtime` contract
tests, based on solidtime's official self-hosting example (`1-docker-with-database`),
HTTP only on `http://localhost:8765`.

```bash
dev/solidtime/setup.sh             # start, migrate, seed; writes dev/solidtime/tokens.env
dev/solidtime/record-fixtures.sh   # re-record tests/fixtures of tt-provider-solidtime
docker compose -f dev/solidtime/docker-compose.yml down       # stop (keeps data)
docker compose -f dev/solidtime/docker-compose.yml down -v    # stop and delete data
```

`setup.sh` creates `laravel.env` (app and Passport keys) on first run, then seeds with
`seed.php`: owner `owner@example.test` (organizations "Acme" and "Side Org"), employee
`employee@example.test` (Acme only), client "Globex", projects "Website" (tasks Design,
Build, done task Launch), "Internal" (task Meetings) and archived "Old Project". It
writes fresh personal access tokens to `tokens.env` (git-ignored, mode 600) without
printing them. For the contract tests, put them in the main clone's `.env`:
`SOLIDTIME_URL=http://localhost:8765`, `SOLIDTIME_API_TOKEN` (owner) and
`SOLIDTIME_EMPLOYEE_API_TOKEN`.

`SOLIDTIME_IMAGE_TAG` picks the image (default `latest`; fixtures were recorded with
v0.23.0) and `SOLIDTIME_PORT` the host port (then also change `APP_URL` in `laravel.env`).
