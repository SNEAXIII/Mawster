# apirs ↔ api parity log

Phase 1: every route of `api/` answers the same way from `apirs/`, judged by `api/`'s integration
suite (`make integ` here). Python oddities are reproduced, not fixed: each one carries a
`ponytail:` comment in the Rust code and a line below. Rust unit tests come later, to freeze it.

## How the suite reaches apirs

- `make integ [TESTS=...] [JOBS=...] [ARGS=...]` resets `mawster_rs` on the test instance (5403), builds, then runs
  `api/`'s pytest. Each worker copies that database and serves it with its own process, over HTTP.
- Fixtures write rows straight into the worker's database through SQLModel.

## Schema

- `0001_init-user.sql` is hand-written; `0002_python-schema.sql` is every other table, dumped
  verbatim from Alembic head (`pg_dump --schema-only`). Test phase: both are edited in place and the
  DB reset — no corrective migration.
- Alembic head vs `SQLModel.metadata.create_all` differ only by column order (`ascension`,
  `is_planning_error` appended) and Alembic's `DEFAULT 0` on `assist_ko_count`: the Python
  migrations are sound.
- `user` diverges from Python: enum `role` (Python `roles`), `login VARCHAR(30)`, `uuidv7()` default.
  The login CHECKs were dropped: fixtures write logins the API would refuse.
- `admin_audit_entry.role` points at `role` instead of `roles`.
- `build.rs` reruns the build when `migrations/` changes (`sqlx::migrate!` embeds them).

## Harness fixes (on this branch only)

- Fixture sessions run with `session_replication_role = replica`: they insert rows in any order
  (SQLite never enforced foreign keys), while apirs' own connections still do.

## Conventions of the port

- Every route carries a `#[utoipa::path]` (Swagger UI on `/docs`): request and response bodies are
  typed DTOs named after `api/`'s Pydantic ones, so the document matches FastAPI's operation for
  operation (`GET /` included). Bearer security is declared once on `ApiDoc`; public routes say
  `security(())`. One tag per controller, `const TAG` + `.tagged(TAG)`.
- SQL is checked at compile time against the schema (`query_as!`, `query!`, `query_scalar!`);
  see `HANDOFF.md` for the few statements still built at runtime.
- Errors follow `api/main.py`'s handlers: `{"message": detail}` for an HTTP error,
  `{"message": "Erreur lors de la validation", "errors": {field: {type, message}}}` for a 422,
  a bare `Internal Server Error` for a 500. `shared::extract::{Path, Query, Json}` produce the 422.
- The auth extractor comes first in each handler: FastAPI resolves the auth dependency before
  validating the path and the body, so a 401 wins over a 422.

## Divergences kept from the earlier Rust work

- Auth is a redesign: cookies, `/auth/logout`, `/auth/providers`, `/auth/dev-login`, Discord/Google
  by OAuth *code*. Python takes a provider *access token* on `/auth/discord` and `/auth/google`, and
  its dev login lives under `/dev/*`. The `auth/` integration tests are skipped by the harness.
- `/dev/login` also sets the session cookies, for the front's dev picker and Cypress.
- A provider that is down answers a 401, like a refused code. Python answers a 502.

## Tests that cannot pass over HTTP (they patch Python in-process)

- `war_attacker_test::TestFightsQuota::test_fight_over_the_cap_is_rejected` (monkeypatches `WarFormatConfig`).
- `admin_audit_test` cases using `iter_route_contexts`, `AsyncMock` on `AdminAuditService` or `ChampionService`.
- `admin_audit_test`: disconnected / stalled body reads, failed audit writes, crash-after-rollback
  (all mock `Request.body` or the services).
- `auth/*` (Discord/Google are mocked by patching Python): skipped by the harness.

## Python inconsistencies found (reproduced, to fix later)

- `PATCH /user/login`, `DELETE /user/delete`: singular resource and verbs in the path.
- `DELETE /user/delete` answers 200 with no body instead of 204.
- `GET`/`PUT /game-accounts/{id}` and `/restore` answer `alliance_tag`/`alliance_name` null:
  the relation is never loaded. Only the list loads it.
- `PUT /game-accounts/{id}` with `is_primary: false` on the only primary leaves the user without one.
- `GET /game-accounts` orders by `is_primary` only; apirs breaks ties on `created_at, id`.
- Login rules differ: Python 4–15 alphanumerics after `strip()`, apirs 3–30.
- Error bodies are `{"message": ...}`, except an unknown route: Starlette's own 404 keeps
  `{"detail": "Not Found"}` (the handler is registered for FastAPI's subclass only).
- Deleting a roster entry that has an upgrade request or a war assignment is a 500 (FK).
- `PUT /champion-users/{id}` takes the full create body but only applies rarity and signature.
- Roster and upgrade-request lists have no ORDER BY in Python: apirs reads in heap order (`ctid`).
- Alliance responses after add/remove officer are built from SQLAlchemy's identity map: Python
  may answer the officers as they were before the change. apirs answers the fresh state.
- `AllianceService.is_member` counts deleted game accounts; `_member_alliance_ids` too.
- `PATCH /alliances/{id}/elo|tier` look the alliance up with `session.get` (deleted ones pass the
  first 404 check), every other route goes through the live-only loader.
- Accepting a member invitation commits the visitor removal on its own, mid-acceptance.
- ponytail (deliberate divergence): apirs locks the alliance before counting its visitors, so two concurrent
  acceptances cannot pass the cap of 10. Python counts without a lock.
- `GET /alliances/{id}/eligible-members` is the whole player base outside an alliance, whatever
  alliance asks (only pending invitations of *any* alliance are excluded).
- `BANNED_CHAMPION_LIST_TOO_LONG` says "cannot exceed 6" while `MAX_BANNED_CHAMPIONS` is 7.
- `DELETE .../wars/{war_id}/bg/{bg}/node/{node_number}` and the attacker routes take `node_number: int`
  with no range: only the map check inside the service bounds it (and not on every route).
- War responses are loaded through `WarDep` before the handler: a 404 war wins over a 422 body.
- ponytail (deliberate divergence): Python's `json.loads` accepts `NaN`, `Infinity` and lone
  surrogates (`"\ud800"`), so such a body passes validation; serde_json refuses it with a 422.
- `GET /admin/note-reports`: `page`/`size` have no bounds; `size=0` divides by zero (500).
- `GET /admin/users` has no ORDER BY: pages follow heap order.
- `UserAdminService.admin_patch_promote_user`'s "déjà administrateur" check is unreachable (an admin is
  refused earlier as "est un administrateur").
- `/admin/audit-entries/filters` lists the audited routes by introspecting FastAPI; apirs carries the
  list frozen from `api/` (`admin_service::AUDITED`). ponytail: derive it from the router.
- `/admin/logins/stats` buckets in Python because SQLite lacked `AT TIME ZONE`; apirs lets Postgres
  convert (and validate the zone name against its IANA db).
- `/statistics/current_season/{id}` answers an outsider 404, the two other alliance stats 403 "Forbidden".
- `ratio_percent` relies on SQLAlchemy's `round(x, 1)`; apirs casts to `numeric` (Postgres has no `round(float8, int)`).
- A refresh token on an access route gets a 403 "role insuffisant" (it carries no role), not a 401.
- `/metrics` is hand-rolled (`shared::metrics`): only `http_requests_total` and
  `http_request_duration_seconds`, not every series of `prometheus-fastapi-instrumentator`.
- `GET /me/dashboard` answers another user's account 404, where `/game-accounts/{id}` answers 403.
- `/dev/batch-setup`: a spec with `create_alliance`, a resolvable `join_alliance_token` or `battlegroup`
  but no `game_pseudo` reads an unbound `acc` (NameError, 500). Specs commit one by one: a failing
  spec leaves the earlier ones (and the champions / seasons) in the database.
- `/dev/force-join-alliance` never checks the alliance: an unknown id is an FK violation (500).
- `/dev/token` checks the account's validity when found by pseudo, not when found by login.
- `/dev/token`, `/dev/login-by-pseudo`: the pseudo lookup includes deleted accounts.
- `/dev/session` accepts a refresh token as well as an access one.
- `/admin/vision/users`: `game_pseudos` lists deleted accounts too; `top_errors` ties come in no set order.
- `/admin/vision/stats` daily buckets: Python's `DATE(created_at)` follows the DB session zone while the
  zero-fill uses UTC days; apirs buckets in UTC.
- `/vision/*` archive: a confirmed row's `prediction_id` from another import is archived (dataset),
  while the corrections skip it.
- `/vision/*`: `VisionProgressService.sync` rewrites the status from the counters whatever it was, so
  retrying a job of a cancelled import un-cancels it.
- `/vision/*` storage and broker are in-memory only (`vision_infra`), vision is on in dev and a 503
  elsewhere; the harness drives them through `/dev/vision/*` (`tests/utils/utils_vision_remote.py`).
- `service/vision_result_service_test.py` and `models/vision_models_test.py` run Python code on
  `mawster_rs`: they pass, but prove nothing about apirs.
- `/dev/fixtures`: Python runs `api/fixtures/*.py`; apirs only empties the tables (divergence).

## Progress

| Domain | Routes | Status |
| --- | --- | --- |
| game-accounts + masteries | 9 | ✅ `game_account_test`, `mastery_test` |
| champions (+admin, audit layer) | 8 | ✅ except saga filters (need `/admin/seasons`) |
| ascension requests (+admin) | 5 | ✅ |
| champion-users + upgrade requests | 13 | ✅ |
| alliances (core, members, ranks, invitations, visitors, roster) | 31 | ✅ (2 tests wait on defense) |
| seasons (+admin) + saga | 9 | ✅ |
| defense (plans, nodes, templates) | 21 | ✅ |
| wars (core, placements, attackers, assists, synergies, prefights, ready) | 30 | ✅ (fight records/notes/import/ranking pending) |
| war notes, note reports, admin moderation, /me/moderation | 11 | ✅ |
| admin users, war snapshots, login stats, audit entries | 12 | ✅ |
| fight records, import, ranking history | 3 | ✅ |
| statistics (alliance + player) | 6 | ✅ |
| dashboard, public stats, catalog, metrics | 5 | ✅ |
| dev helpers (`/dev/*`) | 14 | ✅ |
| admin vision stats | 3 | ✅ |
| vision imports (+ `/dev/vision/*` test seams) | 10 | ✅ |
