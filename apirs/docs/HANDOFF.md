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

## State (full run 2026-12-28: 1374 passed, 45 failed, 46 skipped)

`api/` gained routes and tests since every route was ported on 2026-12-23. The 45 known failures:

- 37 to port: `suggested-attackers` (30), champion search ignoring punctuation (4), fight filters (3).
- 8 untestable over HTTP: monkeypatched Python, `NaN` / surrogate bodies (see `PARITY.md`).

The 46 skips are `auth/`, which apirs implements its own way.

### In progress: `suggested-attackers`

The user writes the ranking by hand, to learn the stack: explain and review, do not write it for them.
Everything else is written. Left: the three `todo!()` of `services/matchup_ranking.rs` (`success_rate`,
`reference_fight`, `rank_matchups`). Until then the route panics as soon as a fight is found, and `make lint` fails.

With the ranking filled in on a scratch copy (2026-12-30): 29 of the 31 tests pass. The other 2
(`test_total_equals_the_fight_count`) read `/fight-records` and wait for the fight filters below.
Python: `AttackerSuggestionService.py`, `_matchup_success.py`, and its tests in `matchup_success_test.py`.

1. Route with an empty response: access, 404, 422.
2. Recorded fights (one query for every node; `all_nodes` and the fallback are sorted out in memory).
3. Imported fights.
4. **Ranking, as pure functions: to do.**
5. Players and `unavailable_reason`.
6. Synergies and prefights.

## Left

- The 37 failures above.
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

Rules for layers, SQL, transactions, OpenAPI and names: `../CLAUDE.md`. What is specific to this code:

- `controllers/mod.rs::ported()` merges the controllers. Audited admin routes:
  `routes!(h).map(|r| audit::<Dto<T>|NoBody>(a, r))`; `AdminUser` / `SuperAdminUser` fill the audit slot.
- Runtime SQL left: `QueryBuilder` filters, a chosen sort column or scope, the statistics CTEs, the
  dev table wipe (point 4).
- Extractors from `shared::extract`: `Path`, `Query` (serde_html_form, `py_bool`), `Json`,
  `ValidList`, `battlegroup()` / `node_number()` range checks, `sanitize_text`, `py_datetime`.
- Errors: `shared::error` helpers (`not_found`, `forbidden`, `conflict`, `bad_request`,
  `http_error`, `war_service::unprocessable`) render `{"message": ...}` like `api/main.py`.
- Alliance ranks: `access_service::{guard_rank, guard_rank_account, guard_visitor,
  guard_member, is_visitor, rank_refusal}` (403 for members/visitors, 404 for outsiders).
- Enums: `enums::game` (`db_enum!`: DB label = Python name, wire = Python value).

## Open decisions (2026-12-29)

Discussed, not started unless a point says so.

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
10. to 12. Naming and import rules: done, now in `../CLAUDE.md`.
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
16. **Read the war format once per request** (to do): `war_format` runs a query on every call for a
    running war, and the checks each call it themselves. `assign_attacker` reads it three times (itself,
    `assert_can_attack`, `assert_quota`). Load it at the top of the service, then pass `SeasonFormat` down.
    - No cache: the query is tiny, and a stale format would apply the previous season's rules.
    - `suggested-attackers` starts that way, as `AttackerSuggestionService.py` does.
17. **Split the flat response structs** (to do): `WarPlacementResponse` (`war_service.rs`) lists 47 fields
    that are really a few objects: coords, champion, note, fight state, attacker, assistor.
    - First, same JSON: one struct per group under `#[serde(flatten)]`, each built by its own `From`.
      Never flatten an `Option<Struct>`: `None` drops the keys instead of sending `null`.
    - After phase 1, nested JSON: `attacker` and `assistor` as `Option<FighterResponse>`, one struct for
      both. It changes the contract, so the front, Cypress and the pytest suite move with it.
18. **Hunt duplication, function by function** (to do): go through every service and repository. Known so far:
    - Service functions that only forward to the repository: `war_service::placement_by_node`,
      `roster_service::find`. Remove them, callers use the repository.
    - `war_repository::placement_by_node` returns an `Option`: rename it `find_placement`.
      `war_service::get_placement` stays, it carries the 404.
    - Same row loaded twice in one request: `placement_dtos` and `progress` each `load` the war for the
      defense page. Load it once and pass `&War`, like the format in point 16.
19. **Access errors documented by the extractor** (to do, with point 13): each `Alliance*` type gets a
    `utoipa::IntoResponses` enum for its 403 and 404, listed in `responses(...)` instead of the copied lines.
    - A status appears once per route: a type giving a 404 excludes a second one with another text.
    - utoipa does not register the schemas of such a type: declare `ErrorResponse` on `ApiDoc`.
    - The 401 and the "Invalid body" 422 are already added by `document_extractor_errors`.
20. **Split `alliance_social_*`** (proposed): it mixes invitations, visitors and the roster view. One module
    per subject, in the service and the repository.
21. **One repo with the vision worker** (user's plan): a Cargo workspace at the root, with a
    `vision-contract` crate holding the message types shared by `apirs` and `rust-vision`; `static-assets` joins too. Binaries stay separate.
    - Order: finish `suggested-attackers`, the workspace alone, the contract crate, then S3 and RabbitMQ.
    - It moves the Docker contexts, CI, pre-commit, release-please, dependabot, the Makefile and `.sqlx`.
22. **Assists on a planning error** (to decide after phase 1, in both APIs): in the season table such an assist
    gives `total_fights = 0` but `total_fights_weighted = 0.5`, because the weighted total counts every
    assist and the other one skips planning errors. Python does the same, so it is kept for parity, but it
    looks like an oversight. Pinned by `test_assist_on_a_planning_error_still_counts_as_an_assist`
    (`statistic_test.py`): change that test with the fix.
23. **No suggestions on an ended war** (user's decision, after phase 1): `suggested-attackers` answers on an
    ended war, like Python, but it is useless there: correcting a closed war records who attacked, it does
    not choose. Nothing filters by date either, so an old war gets fights played after it.
    - Front first: stop asking for suggestions on an ended war. Then both APIs refuse it (409 proposed).
    - `test_edited_closed_war_ignored` (`war_suggested_attackers_test.py`) pins today's behaviour.
    - Keep `w.id <> $2` in `recorded_fights`: the war being viewed must never count.
24. **Redo the pre-commit** (to do later): `.pre-commit-config.yaml` has rustfmt and clippy hooks for
    `static-assets` and `rust-vision`, none for `apirs`. To decide then: which of `cargo fmt` (after point 6),
    `make lint`, `make sqlx-check` and `make fmt-sql` run at commit. With point 21, one set of Rust hooks is enough.
25. **Rename our `Json` extractor to `Body`** (to do): `shared/extract.rs` exports a `Json` that validates, and
    the 5 controllers using it import it as `Body` so it does not clash with `axum::Json`, the response type.
    Name it `Body` at the source and drop the `as Body`.
26. **One name per type** (to do): two structs sharing a name force an alias on import, and the name alone does not
    say which one it is. Known: `UsersQuery` (`admin_dto.rs` and `vision_stats_dto.rs`, imported as
    `VisionUsersQuery`: give it that name at the source), `DevLoginRequest` (`dev_controller.rs` and
    `user_dto.rs`), `ImportRow` (`vision_stats_repository.rs` and `fight_record_service.rs`).

## Harness changes on this branch (api/tests)

- `utils_client.py` / `conftest.py`: HTTP client on `RUST_API_URL`, `auth/` tests skipped.
- `utils_db.py`: fixtures write into `mawster_rs`, with `session_replication_role = replica`.
- Schema: `0001_init-user.sql` (hand-written `user`), `0002_python-schema.sql` (Alembic dump).
