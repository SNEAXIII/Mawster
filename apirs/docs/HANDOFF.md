# apirs handoff

State of the Rust rewrite on `chore/apirs-bootstrap`, PR https://github.com/SNEAXIII/Mawster/pull/918. Rules:
`../CLAUDE.md`. Python oddities: `PARITY.md`. This file is how to pick the work up.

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

`make integ` resets `mawster_rs`, builds, then runs `api/`'s pytest over HTTP. Each pytest worker copies that database
and serves it with its own process (`api/tests/utils/utils_apirs.py`): ~30 s for the suite. `JOBS=0` runs a single
one, to debug. Never two `make integ` at once: they reset the same databases. A 500 has its cause in `target/integ/<worker>.log`.

### Against the front

```sh
cd apirs && make migrate && make dev                     # :8002, mawster_rs on postgres-dev 5402
cd front && PORT=3002 npx cross-env API_PORT=8002 next dev -p 3002   # own .next-3002, beside :3000
```

The DB starts empty: seed it with `POST /dev/batch-setup` (players, alliance, champions, season,
roster, war), then dev-login on `/login`. Checked 2026-12-23: every player and admin screen loads,
roster add works, no non-2xx. Known gap: vision browser uploads (presigned URLs point at the fake `s3.test`).

### Sign-in (2027-01-01)

The front signs in with cookies set by the API, no longer with NextAuth. Plan: the Python API learns to set the same
cookies and ships first with this front (branch `feat/cookie-session`, from `main`), then Rust replaces Python. Same
cookie names, token format, JWT secret and user ids: the swap signs nobody out, and can be undone.

- Browser -> `/api/back/*` (Next) -> apirs. The Next proxy passes the cookies on and trades the refresh token when the
  access one is gone (`front/app/lib/session-cookie.ts`).
- Discord and Google come back on `/login/callback/<provider>`, built from `CORS_ALLOWED_ORIGIN`: that URL must be
  declared at each provider.
- Players signed in through NextAuth stay signed in: `front/app/lib/legacy-session.ts` trades their old cookie. It needs
  `NEXTAUTH_SECRET` unchanged on the front, and `JWT_SECRET` equal to Python's `SECRET_KEY`. Delete it 30 days after the switch.
- E2E: `scripts/e2e/servers.py` starts the Python API, so every spec that signs in fails until `feat/cookie-session` is merged here.
- Checked over HTTP with a fake Discord; the callback page itself was not run in a browser.

## State (full run 2026-12-31: 1422 passed, 8 failed, 46 skipped)

Everything `api/`'s suite can judge over HTTP is ported. The 8 known failures cannot pass here:

- 7 in `admin_audit_test.py`: 5 monkeypatch Python, 2 send `NaN` or a lone surrogate (see `PARITY.md`).
  The audit's behaviour when it fails to write is therefore unproven in Rust: cover it with point 5.
- `test_fight_over_the_cap_is_rejected`: monkeypatches the cap, the check exists in `war_attack_service`.

The 46 skips are `auth/`, which apirs implements its own way.

## Before the PR can merge

- **CI is red**: `api/`'s integration tests now start apirs themselves, but the workflow (`_test.yaml`) has neither
  PostgreSQL on 5403, nor its migrations, nor the Rust binary. `make integ` shows the three steps.
  - The runner has 4 vCPUs: set `JOBS` there on its own, around 4 to 6, after measuring.
  - Building the Rust is likely the longest part: cache it.
- **The Python API has no integration test left on this branch**, while it is still the one in production: decide
  whether the suite must also run against it until the switch.

## Next

1. `feat/cookie-session` (see "Sign-in"), then a sign-in with the real Discord and Google in a browser.
2. CI, above.
3. The vision backends, with point 2: the user may want to write them, ask first.

The user learns Rust here: on logic they chose to write, hints first, the solution only when asked. Commits are welcome,
pushing is theirs.

## Left

- Vision backends: `services/vision_infra.rs` is in-memory only. Real RustFS (S3, presigned URLs
  signed on the public endpoint) and RabbitMQ (`vision.jobs` publish, `vision.results` consumer
  feeding a port of `VisionResultService.handle`), then `VisionReaperService`.
- The residual ponytails of `PARITY.md`.
- Schema names still differing from Python's: the five `Alliance*Request` bodies share
  `GameAccountIdRequest`, `WarUpdateRequest` is `WarCreateRequest`, `CatalogChampionResponse` is
  `ChampionResponse` (same shapes); auth's own DTOs differ by design.

## How the port is written

Rules for layers, SQL, transactions, OpenAPI and names: `../CLAUDE.md`. What is specific to this code:

- `controllers/mod.rs::router()` merges the controllers. Audited admin routes:
  `routes!(h).map(|r| audit::<Dto<T>|NoBody>(a, r))`; `AdminUser` / `SuperAdminUser` fill the audit slot.
- Runtime SQL left: a chosen sort column, the dev table wipe (point 4). Statistics read the `player_fight` view.
- Extractors from `shared::extract`: `Path`, `Query` (serde_html_form, `py_bool`), `Body`,
  `ValidList`, `sanitize_text`, `py_datetime`. Path structs and their range checks: `dto/path_dto.rs`.
- Errors: `shared::error` helpers (`not_found`, `forbidden`, `conflict`, `bad_request`,
  `http_error`, `unprocessable`) render `{"message": ...}` like `api/main.py`.
- Alliance ranks: `access_service::{guard_rank, guard_rank_account, guard_visitor,
  guard_member, is_visitor, rank_refusal}` (403 for members/visitors, 404 for outsiders).
- Enums: `enums::game` (`db_enum!`: DB label = Python name, wire = Python value).

## Open decisions (2026-12-29)

Discussed, not started unless a point says so. A finished point is removed, the others keep their number.

2. **Vision infra behind traits**: `Storage` / `Publisher` as `Arc<dyn _>` in `AppState`, the
   in-memory seams as one implementation, RustFS / RabbitMQ as the other (Python's `get_storage` /
   `get_publisher`). Recommended first: it is the only place with two real implementations.
   Do it with the network out of the transaction: `vision_service::create_import` sends each screenshot
   (`put_bytes`, `delete_prefix`) while one is open. Instant in memory; with RustFS, every upload would
   hold a pool connection for the whole transfer. Upload to S3 first (UUID v7 keys are known before any
   `INSERT`), then a short transaction, deleting the prefix if it fails. Internal order only, but a
   mid-upload S3 failure no longer ends exactly like Python's. `confirm` already works that way.
3. **Services injected into handlers, Symfony-style**: `seasons: SeasonService` as a handler
   argument instead of `State(s)` + `service::f(&s.pool)`. Services become structs holding what
   they need (a pool clone, ~1 ns), built per request through `FromRef<AppState>`; `AppState` keeps
   only shared resources. Pilot on seasons, then script the other 22. Repositories stay free
   functions taking the executor: a repository holding its own pool would escape the caller's
   transaction. The alternative is a Unit of Work (Doctrine's EntityManager), not wanted so far.
4. **Remaining runtime SQL**: `QueryBuilder` where the sort column is chosen (champions, fight records, alliance
   roster), and `dev::delete_all_rows`, which names tables. `vision_stats::importers` shows how to sort without it.
5. **Rust tests** (later): pure functions for the rules, `#[sqlx::test]` (a fresh database per
   test) for services and repositories, mocks only at external boundaries (S3, RabbitMQ, OAuth,
   clock). No database mocks.
   The pytest fixtures use `api/src`'s SQLModel entities, enums and JWT: a feature that exists only in Rust gets its
   tests in Rust, and before `api/` is deleted, what the suite needs from it moves next to the tests. The old tests
   are then rewritten feature by feature, never all at once. First candidate: `matchup_ranking`, pure functions.
7. **Postgres-side timeouts**: none are set (`lock_timeout`, `statement_timeout`,
   `idle_in_transaction_session_timeout` all `0` on postgres-dev). The app gives up after 5 s on a
   pool acquire (`ACQUIRE_TIMEOUT`) and 10 s per request (`TimeoutLayer`), but Postgres keeps
   waiting and keeps the locks: a stuck transaction makes writers queue, each holding one of the
   35 connections, until unrelated requests fail too. Proposed on every pool connection in
   `shared/db.rs`: `lock_timeout` 3 s, `statement_timeout` 9 s, idle-in-transaction 30 s.
13. **Alliance access as extractors** (decided): the right a route needs shows in its signature, like
    `AdminUser`. One type per level (`AllianceVisitor`, `AllianceMember`, `AllianceStrategist`...) in
    `extractors/`, wrapping `CurrentUser` and returning the user; never take both, the user would be
    loaded twice. It comes first, before `WarDep` and the body: 401, 403, 404, then 422.
    - No access is a 403, whether the right comes from the app role or from the alliance. Rank checks
      that answer outsiders 404 today move to 403 once phase 1 is over.
    - Python loads the war and validates the body first: flag the new order with `ponytail:`.
    - Checks that depend on the loaded war (`guard_can_edit_map`) stay out of the extractor.
    - Pilot: `suggested-attackers` with `AllianceVisitor`.
14. **No rate limit at all** (to do, limits not chosen): a logged-in user can spam a heavy
    route and hold the 35 pool connections. Add a global limit per user, not only per IP, stricter
    on heavy routes (statistics, `suggested-attackers`).
    - The sign-in one was removed (2026-12-31): the Next server calls from one IP, so all players shared its quota.
15. **Typed URL parameters, the services** (decided): `dto/path_dto.rs` holds `Battlegroup` and `NodeNumber`,
    valid by construction, but handlers unwrap them with `.get()` and services still take `i32`. Pass the types down.
    - The map size still depends on the season format: `assert_node_on_map` stays in the service.
    - Ids (`AllianceId`, `WarId`...) could follow; not decided, it reaches every query.
17. **Nested placement JSON** (after phase 1): `WarPlacementResponse` (`dto/war_placement_dto.rs`) is split by subject
    in Rust but still flat on the wire. Send `attacker` and `assistor` as `Option<FighterResponse>`, one struct for
    both. It changes the contract, so the front, Cypress and the pytest suite move with it.
    - `WarFightRecordResponse` (44 fields, `fight_record_service.rs`) is flat too: same treatment.
18. **What the duplication hunt left** (2026-12-31): kept on purpose.
    - A service that only forwards stays when a controller calls it: controllers never touch a repository.
    - `entry_dtos` reads the war format itself, only when an entry has no roster copy: a second read for
      `add_synergy` and `add_prefight`, none for the lists. Kept so that the lists do not pay for it.
    - Writes in a loop (bans, plan nodes, corrections, imports): one `INSERT ... SELECT unnest` each if they get slow.
19. **Access errors documented by the extractor** (to do, with point 13): each `Alliance*` type gets a
    `utoipa::IntoResponses` enum for its 403 and 404, listed in `responses(...)` instead of the copied lines.
    - A status appears once per route: a type giving a 404 excludes a second one with another text.
    - utoipa does not register the schemas of such a type: declare `ErrorResponse` on `ApiDoc`.
    - The 401 and the "Invalid body" 422 are already added by `document_extractor_errors`.
21. **One repo with the vision worker** (user's plan): a Cargo workspace at the root, with a
    `vision-contract` crate holding the message types shared by `apirs` and `rust-vision`; `static-assets` joins too. Binaries stay separate.
    - Order: the workspace alone, the contract crate, then S3 and RabbitMQ.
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

24. **Faster suite** (user's idea, nothing measured yet but the workers). On the dev machine, 20 logical CPUs:

    | Workers | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 14 |
    | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
    | Seconds | 93 | 68 | 58 | 49 | 43 | 39 | 37 | 35 | 33 | 31 | 30 | 27 |

    20 fails on PostgreSQL's 100 connections. To try, in this order:
    - Profile first: time spent in the table reset, the fixture commits and the HTTP calls.
    - PostgreSQL with `fsync=off`, `full_page_writes=off`, `synchronous_commit=off`.
    - Truncate only the tables a test filled (`reset_test_db`).
    - Several PostgreSQL, or a higher `max_connections`: only useful past 15 workers.
    - Measure on 4 CPUs too (`taskset -c 0-3`, a throwaway container with `--cpuset-cpus 0-3`), to choose for the CI.

## Harness changes on this branch (api/tests)

- `utils_apirs.py`: one database and one apirs process per pytest worker.
- `utils_client.py` / `conftest.py`: HTTP client on that process, `auth/` tests skipped.
- `utils_db.py`: fixtures write into that database, with `session_replication_role = replica`.
- Schema: `0001_init-user.sql` (hand-written `user`), `0002_python-schema.sql` (Alembic dump),
  `0003_player-fight.sql` (the view and the ratio behind the statistics).
