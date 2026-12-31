# Recipes are POSIX: on Windows, point make at the bash Git ships (override: make GIT_BASH=<path>).
# The probe uses the 8.3 path because make's $(wildcard) splits on spaces.
ifeq ($(OS),Windows_NT)
GIT_BASH ?= C:/Program Files/Git/bin/bash.exe
ifneq ($(wildcard C:/PROGRA~1/Git/bin/bash.exe),)
SHELL := $(GIT_BASH)
.SHELLFLAGS := -c
else
$(warning Git Bash not found at $(GIT_BASH) -- pass GIT_BASH=<path to bash.exe>)
endif
endif

# No ANSI colours: Windows PowerShell 5.1 prints the escape codes verbatim.

# Cargo installs tooling binaries (sqlx-cli, cargo-nextest, cargo-llvm-cov) here.
export PATH := $(HOME)/.cargo/bin:$(PATH)

.PHONY: help tools db db-stop migrate migration migrate-info migrate-revert db-drop db-reset prepare sqlx-check dev dev-debug test integ coverage coverage-html lint imports fmt fmt-sql check ci
.DEFAULT_GOAL := help

# The instances come from the repo's compose-dev.yaml; `mawster_rs` keeps apirs off Alembic's `mawster`.
COMPOSE := docker compose -f ../compose-dev.yaml
DB_URL ?= postgres://user:password@localhost:5402/mawster_rs
TEST_DB_URL ?= postgres://user:password@localhost:5403/mawster_rs

help: ## Show this help
	@grep -E '^[a-z-]+:.*?## .*$$' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  %-14s %s\n", $$1, $$2}'

tools: ## Install the dev tooling (sqlx-cli, cargo-llvm-cov, cargo-nextest, sqlx-inline-fmt)
	cargo install sqlx-cli --no-default-features --features rustls,postgres,sqlx-toml
	rustup component add llvm-tools-preview
	cargo install cargo-llvm-cov
	cargo install cargo-nextest --locked
	cargo install sqlx-inline-fmt@0.3.0 --locked

db: ## Start the dev (5402) and test (5403) PostgreSQL instances
	$(COMPOSE) up -d postgres-dev postgres-test
	@echo "waiting for postgres..."
	@until docker exec postgres-dev pg_isready -U user -d mawster >/dev/null 2>&1; do sleep 1; done
	@until docker exec postgres-test pg_isready -U user -d mawster >/dev/null 2>&1; do sleep 1; done
	@echo "postgres is ready (dev 5402, test 5403)"

db-stop: ## Stop both instances, keep the data
	$(COMPOSE) stop postgres-dev postgres-test

SQLX := DATABASE_URL="$(DB_URL)" cargo sqlx
NEED_SQLX := command -v cargo sqlx >/dev/null 2>&1 || { echo "sqlx-cli is missing -- run: make tools"; exit 1; }

migrate: ## Create mawster_rs if absent and apply apirs/migrations
	@$(NEED_SQLX)
	$(SQLX) database setup

migration: ## New migration file: make migration name=create_user
	@$(NEED_SQLX)
	@test -n "$(name)" || { echo "usage: make migration name=<description>"; exit 1; }
	sqlx migrate add --sequential $(name)

migrate-info: ## List migrations and which are applied
	@$(NEED_SQLX)
	$(SQLX) migrate info

migrate-revert: ## Undo the last migration (needs its .down.sql)
	@$(NEED_SQLX)
	$(SQLX) migrate revert

db-drop: ## Drop mawster_rs now, open connections included
	@$(NEED_SQLX)
	$(SQLX) database drop -y --force

db-reset: ## Drop (connections included), recreate and migrate mawster_rs
	@$(NEED_SQLX)
	$(SQLX) database reset -y --force

# The image build has no database: run after touching a query, and commit `.sqlx/`.
prepare: ## Refresh the .sqlx offline cache
	@command -v sqlx >/dev/null 2>&1 || { echo "sqlx-cli is missing -- run: make tools"; exit 1; }
	DATABASE_URL="$(DB_URL)" cargo sqlx prepare

sqlx-check: ## Fail if the .sqlx cache no longer matches the schema
	@command -v sqlx >/dev/null 2>&1 || { echo "sqlx-cli is missing -- run: make tools"; exit 1; }
	@DATABASE_URL="$(DB_URL)" cargo sqlx prepare --check || { echo "stale .sqlx cache -- run: make prepare && git add .sqlx"; exit 1; }

dev: ## Run the API (http://localhost:8002)
	ENV=dev DATABASE_URL="$(DB_URL)" cargo run

dev-debug: ## Run the API with every crate at debug (sqlx, axum, hyper...)
	RUST_LOG=debug ENV=dev DATABASE_URL="$(DB_URL)" cargo run

test: ## Run unit and integration tests against the test instance (5403)
	@if command -v cargo-nextest >/dev/null 2>&1; then \
		DATABASE_URL="$(TEST_DB_URL)" cargo nextest run; \
	else \
		echo "cargo-nextest not installed (make tools) -- falling back to cargo test"; \
		DATABASE_URL="$(TEST_DB_URL)" cargo test; \
	fi

INTEG_PORT ?= 8012
TESTS ?= tests/integration
integ: ## Run api/'s pytest integration suite against apirs (on the test instance)
	@$(NEED_SQLX)
	DATABASE_URL="$(TEST_DB_URL)" sqlx database reset -y --force
	cargo build
	ENV=dev DATABASE_URL="$(TEST_DB_URL)" BIND_ADDR=127.0.0.1:$(INTEG_PORT) target/debug/mawster-api & pid=$$!; \
	trap "kill $$pid" EXIT; \
	until curl -so /dev/null http://127.0.0.1:$(INTEG_PORT)/; do kill -0 $$pid || exit 1; sleep 0.2; done; \
	cd ../api && RUST_API_URL=http://127.0.0.1:$(INTEG_PORT) RUST_DB_URL="$(TEST_DB_URL)" \
		uv run pytest $(TESTS) -p no:xdist --tb=short $(ARGS)

coverage: ## Per-file coverage table
	@command -v cargo-llvm-cov >/dev/null 2>&1 || { echo "cargo-llvm-cov is missing -- run: make tools"; exit 1; }
	DATABASE_URL="$(TEST_DB_URL)" cargo llvm-cov --workspace

coverage-html: ## Same, as a browsable HTML report
	DATABASE_URL="$(TEST_DB_URL)" cargo llvm-cov --workspace --html --open

# The renames that resolve a real name clash; clippy has no lint against the others.
ALLOWED_RENAMES := Write as _

imports: ## Fail on a renamed import or a crate:: path inside a string (clippy sees neither)
	@find src -name '*.rs' -exec awk -v allowed='$(ALLOWED_RENAMES)' ' \
		FNR == 1 { in_use = 0 } \
		/^[ \t]*(pub(\([a-z]+\))? )?use / { in_use = 1 } \
		{ line = $$0; gsub(allowed, "", line) } \
		(in_use && line ~ / as /) || /"crate::/ { print FILENAME ":" FNR ": " $$0; bad = 1 } \
		/;/ { in_use = 0 } \
		END { exit bad }' {} + \
		|| { echo "import the item under its own name, and import the module a serde path starts from"; exit 1; }

lint: imports ## Import rules, then clippy with warnings as errors
	DATABASE_URL="$(DB_URL)" cargo clippy --all-targets -- -D warnings

fmt: ## Format the workspace
	cargo fmt

fmt-sql: ## Format the SQL of the sqlx macros, then `make prepare`: make fmt-sql FILES=src/repositories/x.rs
	@test -n "$(FILES)" || { echo "usage: make fmt-sql FILES=<file or directory>"; exit 1; }
	@command -v sqlx-inline-fmt >/dev/null 2>&1 || { echo "sqlx-inline-fmt is missing -- run: make tools"; exit 1; }
	@# sqlfluff exits 1 on a first pass over EXISTS(...), though its output is right.
	sqlx-inline-fmt --ignore-exit-code --formatter "uvx sqlfluff@4.6.1 format --dialect postgres" $(FILES)

check: fmt lint sqlx-check test ## Format, lint, cache and tests -- run before pushing

ci: lint test ## What the pipeline runs
