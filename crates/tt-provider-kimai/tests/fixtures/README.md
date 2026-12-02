# Kimai wiremock fixtures

Recorded from Kimai 2.74.0 in the local Docker instance (`dev/kimai`, seeded by `seed.sh`),
pretty-printed; no real data or tokens. See `../../API_NOTES.md` for the calls.

Data: user ada (`Europe/Berlin`); customers Acme (1) and Old Customer (2, hidden); projects
Website (1, Acme), Archive (2, Old Customer, hidden) and Leftover (3, visible, of the hidden
customer); activities Meeting (1, global), Design (2, Website), Legacy (3, global, hidden) and
Cleanup (4, Archive). Timesheets 1–4 on Monday 2026-11-02 (one Sunday 23:00–00:30);
`active_two.json` holds two running timesheets (8, 9) recorded with `hard_limit: 3`.
