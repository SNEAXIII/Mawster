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

## Done — every route of `api/` (full run 2026-12-23: 1372 passed, 8 failed, 46 skipped)

The 8 failures are the untestable / deliberate cases listed in `PARITY.md` (monkeypatched Python,
`NaN` / surrogate bodies). The 46 skips are `auth/`, which apirs implements its own way.

## Left (phase 1 is otherwise complete)

- Vision backends: `services/vision_infra.rs` is in-memory only. Real RustFS (S3, presigned URLs
  signed on the public endpoint) and RabbitMQ (`vision.jobs` publish, `vision.results` consumer
  feeding a port of `VisionResultService.handle`), then `VisionReaperService`.
- OpenAPI (utoipa) on the ported routes; the residual ponytails of `PARITY.md`.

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
