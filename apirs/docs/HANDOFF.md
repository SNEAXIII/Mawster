# apirs handoff

State of the Rust rewrite on `chore/apirs-bootstrap` (not pushed). Rules and Python oddities live in
`PARITY.md`; this file is how to pick the work up.

## Goal

Phase 1: every route of `api/` answers the same from `apirs/`, judged by `api/`'s integration suite.
Reproduce Python's behaviour, oddities included; flag each one with `// ponytail:` and a line in
`PARITY.md`. No Rust unit tests yet. Test phase: migrations are edited in place, DB reset freely.

## Run it

```sh
docker compose -f compose-dev.yaml up -d postgres-test   # 5403, often down after a reboot
cd apirs
make integ TESTS=tests/integration/endpoints/<dir or file> ARGS="-q -rfE"
```

`make integ` resets `mawster_rs`, builds, starts the binary on 8012, runs `api/`'s pytest over HTTP.
The full suite takes ~4 min; redirect to a file and grep `^(FAILED|ERROR)`.
A 500 has its cause in the server log printed in the same output (`grep -a ERROR`).

## Done (~1150 tests green)

auth, users, game-accounts, masteries, champions (+admin), audit layer, ascension requests,
champion-users, upgrade requests, alliances (core, members, ranks, invitations, visitors, roster),
seasons, saga, defense, wars (placements, attackers, assists, synergies, prefights, ready), notes,
moderation, admin users / snapshots / login stats / audit entries, fight records, import,
ranking history, statistics (alliance + player).

## Left to port (python file → route)

| Route(s) | Python source |
| --- | --- |
| `GET /me/dashboard` | `controllers/account/me_dashboard_controller.py`, `services/account/PlayerDashboardService.py` (2 tests in `player_dashboard_test.py`) |
| `GET /stats/public` | `stats_controller.py`, `services/StatsService.py` |
| `GET /catalog/champions`, `/catalog/seasons` | `catalog_controller.py`, `services/CatalogService.py` |
| `GET /metrics` | `main.py` (Prometheus text) — `metrics_test.py` |
| `/vision/*` (10 routes) | `controllers/account/game/vision_controller.py`, `services/account/game/Vision*Service.py`, `src/storage`, `src/messaging` (S3 presigned URLs + RabbitMQ publish) — ~42 tests in `vision_import_test.py`, 8 in `service/vision_result_service_test.py` |
| `/admin/vision/stats`, `/users`, `/imports` | `controllers/admin/vision_stats_controller.py`, `services/admin/VisionStatsService.py` — ~25 tests |
| `/dev/*` (14 routes) | `controllers/dev_controller.py` — 21 tests in `dev_test.py` |

Vision is the hard one: check how the tests stub storage and the broker before designing it —
over HTTP they cannot patch Python, so the harness may need a fake (env-configured) backend.

Last: a full run, then go through the residual failures listed in `PARITY.md` as untestable.

## How the port is written

- One `services/<domain>_service.rs` + `controllers/<domain>_controller.rs`, merged in
  `controllers/mod.rs::ported()`. Plain axum routes, no utoipa yet (ponytail).
- Runtime SQL (`sqlx::query_as::<_, T>`), `concat!` with the `*_columns!` macros, or
  `sqlx::AssertSqlSafe(format!(..))` for constant fragments. No `.sqlx` cache for these.
- Extractors from `shared::extract`: `Path`, `Query` (serde_html_form, `py_bool`), `Json`,
  `ValidList`, `battlegroup()` / `node_number()` range checks, `sanitize_text`, `py_datetime`.
- Errors: `shared::error` helpers (`not_found`, `forbidden`, `conflict`, `bad_request`,
  `http_error`, `war_service::unprocessable`) render `{"message": ...}` like `api/main.py`.
- Auth extractor first in each handler (FastAPI resolves it before path/body validation).
  `AdminUser` / `SuperAdminUser` fill the audit slot; wrap admin routes with
  `champion_controller::audit::<Dto<T>|NoBody>`.
- Alliance ranks: `access_service::{require_rank, require_rank_account, require_visitor,
  require_member, is_visitor, refuse_rank}` (403 for members/visitors, 404 for outsiders).
- Enums: `enums::game` (`db_enum!`: DB label = Python name, wire = Python value).
- Python lists without ORDER BY are read in heap order (`ORDER BY ctid`).

## Harness changes on this branch (api/tests)

- `utils_client.py` / `conftest.py`: HTTP client on `RUST_API_URL`, `auth/` tests skipped.
- `utils_db.py`: fixtures write into `mawster_rs`, with `session_replication_role = replica`.
- Schema: `0001_init-user.sql` (hand-written `user`), `0002_python-schema.sql` (Alembic dump).
