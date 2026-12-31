# CLAUDE.md — apirs

Rust port of `api/`: axum 0.8, sqlx 0.9, utoipa 6. Domain words come from `../CONTEXT.md`.
State of the port and open decisions: `docs/HANDOFF.md`. Python oddities: `docs/PARITY.md`.

What clippy or `make imports` can check is not repeated here: run `make lint`.

## Before writing

- Copy Python's behaviour (statuses, JSON, error texts), not its structure. A difference or an oddity
  kept on purpose gets a `// ponytail:` comment and a line in `docs/PARITY.md`.
- Read one finished domain of the same kind first, and look for an existing function before adding one.

## Layers

controller -> service -> repository, never backwards.

- **Controller**: extract, check access, call one service, return. No SQL, no business rule.
- **Service**: rules, transactions, 4xx. No function that only forwards to a repository.
- **Repository**: every SQL statement and nothing else. Free functions taking `impl PgExecutor<'_>`,
  or `&mut PgConnection` for several statements. Never imports a service.
- Tables and structs shared by several domains live in `models/`, query and wire types in `dto/`.
  The row of a single query stays in its repository, right above the function.

## Handlers

- The auth extractor comes first, the body last: 401 and 403 win over 422.
- One path parameter: `Path<Uuid>`. Several: a struct of `dto/path_dto.rs`, matched by name, never a tuple.
- Name an unused extractor (`_user: CurrentUser`): `X(_)` breaks utoipa.
- Responses are typed structs named after Python's DTOs, never `json!`.
- Never `#[serde(flatten)]` an `Option<Struct>`: `None` drops the keys instead of sending `null`.

## OpenAPI

- Every handler has `#[utoipa::path]` and is mounted by `routes!` in `router()`, or it does not exist.
- A path or query struct is listed in `params(...)`: left out, it vanishes from the OpenAPI without an error.
  A lone `Path<Uuid>` is read from the handler.
- Do not write the 401 or the "Invalid body" 422: `document_extractor_errors` adds them. Public routes
  say `security(())`.

## SQL

- Checked macros: `query_as!` into a named struct, `query_scalar!` for one value. Never a tuple.
- `AS "x!"` when Postgres cannot prove non-null (count, EXISTS), `AS "x?"` for an outer join.
- `QueryBuilder` only when the statement itself changes at runtime. Values are always bound.
- After any query change: `make fmt-sql FILES=<file>`, then `make prepare`, and commit `.sqlx/`. The hook
  formats too, but a query it changes needs a new `make prepare`.
- `LIMIT` before `OFFSET`: the SQL formatter cannot parse the other order.
- No query inside a loop: load by batch with `= ANY($1)`, then read from a `HashMap`.
- Load a row once per request and pass it down (`&War`, `SeasonFormat`).
- Python lists without ORDER BY: `ORDER BY ctid`.

## Transactions

- Only when several writes must succeed together. A read needs none.
- Opened by the public service function, one per use case. While it is open, everything takes
  `&mut *transaction`, never the pool: that would be another connection, blind to its writes.
- No network call inside. S3 and RabbitMQ come after `commit`.

## Names

- `guard_`: is the caller allowed? (403/404). `assert_`: is the action valid? (409/422).
  `find_`: returns an `Option`. `get_`: the value, or a 404.
- Whole words: `battlegroup` not `bg`, `transaction` not `tx`, no one-letter name outside a short
  closure. URLs and schema names seen by the front do not change.
- Import types directly and functions through their module: `champion_service::find(...)`.

## Before saying it is done

1. `make lint`
2. `make integ TESTS=tests/integration/endpoints/<file>`, then the whole suite if shared code moved.
   Compare the list of failures with the known one, not just the count.
3. Report what was not run.
