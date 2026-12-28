# apirs handoff

State of the Rust rewrite on `chore/apirs-bootstrap` (pushed). Rules and Python oddities live in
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

### Against the front

```sh
cd apirs && make migrate && make dev                     # :8002, mawster_rs on postgres-dev 5402
cd front && PORT=3002 npx cross-env API_PORT=8002 next dev -p 3002   # own .next-3002, beside :3000
```

The DB starts empty: seed it with `POST /dev/batch-setup` (players, alliance, champions, season,
roster, war), then dev-login on `/login`. Checked 2026-12-23: every player and admin screen loads,
roster add works, no non-2xx. Known gaps: Discord/Google login and `/auth/refresh` (front sends the
Python JSON body, apirs reads a cookie, so the session drops after the 30 min access token),
and vision browser uploads (presigned URLs point at the fake `s3.test`).

## Done — every route of `api/` (full run 2026-12-23: 1372 passed, 8 failed, 46 skipped)

The 8 failures are the untestable / deliberate cases listed in `PARITY.md` (monkeypatched Python,
`NaN` / surrogate bodies). The 46 skips are `auth/`, which apirs implements its own way.

## Left (phase 1 is otherwise complete)

- Vision backends: `services/vision_infra.rs` is in-memory only. Real RustFS (S3, presigned URLs
  signed on the public endpoint) and RabbitMQ (`vision.jobs` publish, `vision.results` consumer
  feeding a port of `VisionResultService.handle`), then `VisionReaperService`.
- The residual ponytails of `PARITY.md`.
- Schema names still differing from Python's: the five `Alliance*Request` bodies share
  `GameAccountIdRequest`, `WarUpdateRequest` is `WarCreateRequest`, `CatalogChampionResponse` is
  `ChampionResponse` (same shapes); auth's own DTOs differ by design.
- Front compatibility of `auth/`: `/auth/refresh` taking `{refresh_token}` in JSON, and the
  Discord/Google exchange the front's NextAuth callbacks call (see "Against the front").

## How the port is written

- One `services/<domain>_service.rs` + `controllers/<domain>_controller.rs`, merged in
  `controllers/mod.rs::ported()`. Controllers stay thin: no SQL, no business rule.
- Layers: controller → service (rules, transactions, 4xx) → `repositories/<domain>_repository.rs`
  (every SQL statement, nothing else). Repository functions take `impl PgExecutor<'_>` (or
  `&mut PgConnection` for multi-statement work) so a service can pass `pool` or `&mut *transaction`.
  Rows a repository reads live in `models/`, query and wire types in `dto/`: no repository imports
  a service. Services keep their public signatures and delegate.
- Each handler has a `#[utoipa::path]`; `routes!(handler)` mounts it from that path. Audited admin
  routes: `routes!(h).map(|r| audit::<Dto<T>|NoBody>(a, r))`. `const TAG` + `.tagged(TAG)` per
  controller; bearer security is global, public routes add `security(())`.
- Responses are typed structs (`Serialize + ToSchema`) named after `api/`'s DTOs, never `json!`.
  An extractor written `X(_)` breaks utoipa: bind a name (`_user: CurrentUser`).
- SQL is compile-time checked: `query_as!` into a flat named struct (one per row shape, next to
  its query; never a tuple), `query!` + map only for composed rows (nested structs, fields filled
  later). `AS "x!"` where Postgres cannot prove non-null (count, EXISTS, UNION), `AS "x?"` for
  outer-join columns. After any query change, `make prepare` and commit `.sqlx/`.
- Runtime SQL is left only where the statement is assembled at runtime: `QueryBuilder` filters,
  a chosen sort column or scope, the statistics CTEs, the dev table wipe.
- Transactions: only a public service function (one use case) opens one. Everything it calls while
  the transaction is open takes `&mut PgConnection` (`&mut *transaction`), never the pool: a pool call runs
  on another connection, outside the transaction (not atomic, blind to its writes, two connections
  held per request). External effects (S3, RabbitMQ) go after `commit`.
- Extractors from `shared::extract`: `Path`, `Query` (serde_html_form, `py_bool`), `Json`,
  `ValidList`, `battlegroup()` / `node_number()` range checks, `sanitize_text`, `py_datetime`.
- Errors: `shared::error` helpers (`not_found`, `forbidden`, `conflict`, `bad_request`,
  `http_error`, `war_service::unprocessable`) render `{"message": ...}` like `api/main.py`.
- Auth extractor first in each handler (FastAPI resolves it before path/body validation).
  `AdminUser` / `SuperAdminUser` fill the audit slot; wrap admin routes with
  `champion_controller::audit::<Dto<T>|NoBody>`.
- Alliance ranks: `access_service::{guard_rank, guard_rank_account, guard_visitor,
  guard_member, is_visitor, rank_refusal}` (403 for members/visitors, 404 for outsiders).
- Enums: `enums::game` (`db_enum!`: DB label = Python name, wire = Python value).
- Python lists without ORDER BY are read in heap order (`ORDER BY ctid`).

## Open decisions (2026-12-24)

Discussed, not started. Reasoning in `FICHES.md` (fiches 15-18).

1. **Calls on the pool inside an open transaction**: reads only today, so no bug, but each holds a
   second connection. Move them before `pool.begin()`:
   `alliance_social_service::create` (`assert_can_become_visitor`, `live_accounts`),
   `war_service::place_defender` (`assert_attacker_unlocked`), `vision_service::confirm` (`archive`).
   Same area: the 10-visitor cap (`assert_can_become_visitor`) counts without a lock, so two
   concurrent accepts can pass 10; members are safe (`assert_room_for_member` locks the alliance
   row `FOR UPDATE`). Probably the same race in Python.
2. **Vision infra behind traits**: `Storage` / `Publisher` as `Arc<dyn _>` in `AppState`, the
   in-memory seams as one implementation, RustFS / RabbitMQ as the other (Python's `get_storage` /
   `get_publisher`). Recommended first: it is the only place with two real implementations.
   Do it with the network out of the transactions: `vision_service::upload` sends each screenshot
   (`put_bytes`, `delete_prefix`) and `confirm` copies the dataset (`archive`) while a transaction
   is open. Instant in memory; with RustFS, every upload would hold a pool connection for the
   whole transfer. Upload to S3 first (UUID v7 keys are known before any `INSERT`), then a short
   transaction, deleting the prefix if it fails; same for `confirm`. Internal order only, but a
   mid-upload S3 failure no longer ends exactly like Python's.
3. **Services injected into handlers, Symfony-style**: `seasons: SeasonService` as a handler
   argument instead of `State(s)` + `service::f(&s.pool)`. Services become structs holding what
   they need (a pool clone, ~1 ns), built per request through `FromRef<AppState>`; `AppState` keeps
   only shared resources. Pilot on seasons, then script the other 22. Repositories stay free
   functions taking the executor: a repository holding its own pool would escape the caller's
   transaction. The alternative is a Unit of Work (Doctrine's EntityManager), not wanted so far.
4. **Remaining runtime SQL (28 sites)**: static in disguise (audit insert, `PLACEMENT_INSERT`,
   `top_errors`); a `match` with one macro per variant (`toggle`, `has_rank_row`, `account_nodes`,
   warn/mute filters, purge scope); optional filters as `($n IS NULL OR col = $n)` instead of
   `QueryBuilder`. Statistics CTEs: a SQL view in an apirs migration, or the CTE repeated in seven
   literals — user's call. Only `dev::delete_all_rows` (table names) must stay runtime.
5. **Rust tests** (later): pure functions for the rules, `#[sqlx::test]` (a fresh database per
   test) for services and repositories, mocks only at external boundaries (S3, RabbitMQ, OAuth,
   clock). No database mocks.
6. `cargo fmt` has never run on the crate: one formatting commit, alone, before the next big change.
7. **Postgres-side timeouts**: none are set (`lock_timeout`, `statement_timeout`,
   `idle_in_transaction_session_timeout` all `0` on postgres-dev). The app gives up after 5 s on a
   pool acquire (`ACQUIRE_TIMEOUT`) and 10 s per request (`TimeoutLayer`), but Postgres keeps
   waiting and keeps the locks: a stuck transaction makes writers queue, each holding one of the
   35 connections, until unrelated requests fail too. Proposed on every pool connection in
   `shared/db.rs`: `lock_timeout` 3 s, `statement_timeout` 9 s, idle-in-transaction 30 s.
8. **Redundant `params(...)` in `#[utoipa::path]`**: done where `Path<(...)>` is spelled out (106
   routes): utoipa reads the types from the handler, `params` keeps only descriptions and queries.
   Left: the 24 routes on `BgPath`, `NodePath` or `NotePath` (the macro cannot see through an alias)
   need an `IntoParams` struct. The generated OpenAPI must not change, parameter order aside.
9. **Path tuples are matched by position** (to do): in `Path((alliance_id, _war_id, bg, id))`,
   swapping two `Uuid` still compiles and reads the wrong segment, `id` does not say which one it is
   (`prefight_id`), and unused segments must be bound (`_war_id`). A struct matches by name: move
   the multi-segment routes to the `IntoParams` structs of point 8. Until then, name each variable
   after its URL segment.
10. **No one-letter names** (done, rule for new code): `State(state)`, `CurrentUser(user)`,
    `Body(body)`, `Query(query)`. Only short closures (`|e| ...`) keep them.
    Nor `tx` for a database transaction, it reads like a channel's sender: `transaction`.
11. **Function names must say what they do** (done, rule for new code): `guard_` for "is the caller
    allowed?" (403/404), `assert_` for "is the action valid?" (409/422), `find_` returns an `Option`,
    `get_` the value or a 404.
12. **Do not rename modules on import** (done, rule for new code): no `self as attack`, `as service`
    or `as repo`; call `war_attack_service::remove_prefight(...)` by its real name.
13. **Alliance access as extractors** (decided): the right a route needs shows in its signature, like
    `AdminUser`. One type per level (`AllianceVisitor`, `AllianceMember`, `AllianceStrategist`...) in
    `extractors/`, wrapping `CurrentUser` and returning the user; never take both, the user would be
    loaded twice. It comes first, before `WarDep` and the body: 401, 403, 404, then 422.
    - No access is a 403, whether the right comes from the app role or from the alliance. Rank checks
      that answer outsiders 404 today move to 403 once phase 1 is over.
    - Python loads the war and validates the body first: flag the new order with `ponytail:`.
    - Checks that depend on the loaded war (`guard_can_edit_map`) stay out of the extractor.
    - Pilot: `suggested-attackers` with `AllianceVisitor`.
14. **No rate limit outside `auth/`** (to do, limits not chosen): a logged-in user can spam a heavy
    route and hold the 35 pool connections. Add a global limit per user, not only per IP, stricter
    on heavy routes (statistics, `suggested-attackers`).
15. **Typed URL parameters** (decided): the path structs of points 8 and 9 hold types that are valid
    by construction, not bare `i32`: `Battlegroup` (1 to 3) and `NodeNumber` (1 to 50), checked while
    deserializing (`#[serde(try_from = "i32")]`). They replace the `battlegroup()` / `node_number()`
    calls in handlers, and services take them instead of `i32`.
    - The map size still depends on the season format: `assert_node_on_map` stays in the service.
    - Keep the 422 and its `errors: {battlegroup: ...}` key: `Path` reports every failure under `path`.
    - Ids (`AllianceId`, `WarId`...) could follow; not decided, it reaches every query.

## Harness changes on this branch (api/tests)

- `utils_client.py` / `conftest.py`: HTTP client on `RUST_API_URL`, `auth/` tests skipped.
- `utils_db.py`: fixtures write into `mawster_rs`, with `session_replication_role = replica`.
- Schema: `0001_init-user.sql` (hand-written `user`), `0002_python-schema.sql` (Alembic dump).
