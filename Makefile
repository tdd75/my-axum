# Load environment variables from .env file if it exists
ifneq (,$(wildcard ./.env))
    include .env
    export
endif

# Silence recipe command echo globally (same effect as prefixing every line with '@').
.SILENT:

MIGRATION_NAME_ARG := $(if $(name),--name $(name),)
BACKUP_KEY_ARG := $(if $(key),--key $(key),)
# Environment name for the Docker stack (dev | test | prod); selects .env.<APP_ENV>.
export APP_ENV := $(or $(APP_ENV),prod)
PROD_ENV_FILE := .env.$(APP_ENV)
ifeq (,$(STACK_NAME))
    ifneq (,$(wildcard $(PROD_ENV_FILE)))
        STACK_NAME := $(shell sh -c 'sed -n "s/^STACK_NAME=//p" "$(PROD_ENV_FILE)" | tr -d "\r" | tail -n1')
    endif
endif
export STACK_NAME := $(or $(STACK_NAME),starter)
PROD_COMPOSE := docker compose --env-file $(PROD_ENV_FILE) -f docker-compose.prod.yml

# Default target
.PHONY: all
all: setup docker-dev db-migrate

# ------------------------------------------------------------------------------
# Environment Setup
# ------------------------------------------------------------------------------

.PHONY: setup
setup:
	pre-commit install
	cargo install cargo-llvm-cov

# ------------------------------------------------------------------------------
# Running the Application
# ------------------------------------------------------------------------------

.PHONY: dev
dev:
	RUST_LOG=debug RUST_BACKTRACE=1 cargo run --bin my-axum

.PHONY: prod
prod:
	RUST_LOG=info RUST_BACKTRACE=1 APP_HOST=0.0.0.0 cargo run --release --bin my-axum

.PHONY: check
check:
	cargo check --workspace

# ------------------------------------------------------------------------------
# Testing
# ------------------------------------------------------------------------------

# Exclude entry points and infrastructure code from coverage:
# - main.rs, config/bin/: application entry points
# - core/async/: scheduler and worker infrastructure
# - messaging/, broadcast/: requires message broker infrastructure
COV_IGNORE := --ignore-filename-regex='(main\.rs|config[/\\]bin[/\\]|core[/\\]async[/\\]|messaging[/\\]|broadcast[/\\])'

ifdef COV
COV_FLAG := --fail-under-lines $(COV)
endif

.PHONY: test
test:
	RUST_BACKTRACE=1 cargo test --test '*'

.PHONY: test-cov
test-cov:
	cargo llvm-cov clean --profraw-only
	cargo llvm-cov --no-clean --no-cfg-coverage --test '*' --summary-only $(COV_FLAG) $(COV_IGNORE)

.PHONY: test-cov-report
test-cov-report:
	cargo llvm-cov clean --profraw-only
	cargo llvm-cov --no-clean --no-cfg-coverage --test '*' --html --open $(COV_FLAG) $(COV_IGNORE)

# Same steps as GitHub CI, on a clean copy of HEAD without .env.
.PHONY: ci
ifeq ($(OS),Windows_NT)
CI_ENV = HOME="$$HOME" PATH="$$PATH" CARGO_TARGET_DIR="$(CURDIR)/target/ci" \
	OS="$$OS" SYSTEMROOT="$$SYSTEMROOT" SYSTEMDRIVE="$$SYSTEMDRIVE" WINDIR="$$WINDIR" \
	COMSPEC="$$COMSPEC" PATHEXT="$$PATHEXT" \
	USERPROFILE="$$USERPROFILE" APPDATA="$$APPDATA" LOCALAPPDATA="$$LOCALAPPDATA" \
	PROGRAMFILES="$$PROGRAMFILES" ProgramW6432="$$ProgramW6432" ProgramData="$$ProgramData" \
	"ProgramFiles(x86)=$$(printenv 'ProgramFiles(x86)' 2>/dev/null || true)" \
	PROCESSOR_ARCHITECTURE="$$PROCESSOR_ARCHITECTURE" NUMBER_OF_PROCESSORS="$$NUMBER_OF_PROCESSORS" \
	TEMP="$$TEMP" TMP="$$TMP" \
	$(if $(CARGO_HOME),CARGO_HOME="$$CARGO_HOME",) \
	$(if $(RUSTUP_HOME),RUSTUP_HOME="$$RUSTUP_HOME",)
else
CI_ENV = HOME="$$HOME" PATH="$$PATH" CARGO_TARGET_DIR="$(CURDIR)/target/ci" \
	$(if $(CARGO_HOME),CARGO_HOME="$$CARGO_HOME",) \
	$(if $(RUSTUP_HOME),RUSTUP_HOME="$$RUSTUP_HOME",)
endif

ci:
	rm -rf target/ci-src && mkdir -p target/ci-src
	git archive HEAD | (cd target/ci-src && tar -x)
	cd target/ci-src && env -i $(CI_ENV) \
		sh -c 'cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test'

# ------------------------------------------------------------------------------
# Formatting & Linting
# ------------------------------------------------------------------------------

.PHONY: lint
lint:
	cargo fmt --all -- --color always
	cargo clippy --all-targets -- -D warnings

# ------------------------------------------------------------------------------
# Git
# ------------------------------------------------------------------------------

.PHONY: commit-amend
commit-amend:
	sh ./scripts/commit-amend.sh

# ------------------------------------------------------------------------------
# Database
# ------------------------------------------------------------------------------

.PHONY: db-wait
db-wait:
	sh ./scripts/db-wait.sh

.PHONY: db-generate
db-generate: db-wait
	cargo run --bin migrate -- migration generate $(MIGRATION_NAME_ARG)

.PHONY: db-migrate
db-migrate: db-wait
	cargo run --bin migrate -- migration apply

.PHONY: db-reset
db-reset: db-wait
	cargo run --bin migrate -- migration reset

.PHONY: db-snapshot
db-snapshot:
	cargo run --bin migrate -- migration snapshot

.PHONY: runbook
runbook:
	cargo run --bin runbook

.PHONY: db-backup
db-backup: db-wait
	cargo run --bin runbook -- run backup-db

.PHONY: db-backups
db-backups:
	cargo run --bin runbook -- run list-backups

.PHONY: db-restore
db-restore: db-wait
	cargo run --bin runbook -- run restore-db $(BACKUP_KEY_ARG)

# ------------------------------------------------------------------------------
# Docker
# ------------------------------------------------------------------------------

.PHONY: docker-dev
docker-dev:
	docker compose down
	docker compose up --build -d --wait

.PHONY: docker-prod
docker-prod:
	docker network create "$(or $(STACK_NAME),starter)-web" 2>/dev/null || true
	$(PROD_COMPOSE) build
	$(PROD_COMPOSE) down
	$(PROD_COMPOSE) up -d postgres redis
	$(PROD_COMPOSE) run --rm --no-deps axum migrate migration apply
	$(PROD_COMPOSE) up -d

# Zero-downtime release: build, migrate, then swap the app container once the new one is healthy.
.PHONY: deploy
deploy:
	docker network create "$(or $(STACK_NAME),starter)-web" 2>/dev/null || true
	$(PROD_COMPOSE) build axum
	$(PROD_COMPOSE) up -d --no-recreate postgres redis
	$(PROD_COMPOSE) run --rm --no-deps axum migrate migration apply
	$(PROD_COMPOSE) up -d --no-deps nginx certbot
	$(PROD_COMPOSE) exec -T nginx sh -c '. /docker-entrypoint.d/15-public-host.envsh && /docker-entrypoint.d/20-envsubst-on-templates.sh >/dev/null && nginx -t -q && nginx -s reload'
	scripts/rollout.sh axum backend 8000 --env-file $(PROD_ENV_FILE) -f docker-compose.prod.yml

# Releases main of this repo and the frontend (FE_DIR) to the prod server (PROD_HOST, in .env).
FE_DIR ?= ../my-sveltekit
.PHONY: release-prod
release-prod:
	test -n "$(PROD_HOST)" || { echo "Set PROD_HOST (user@host of the prod server) in .env"; exit 1; }
	scripts/release-prod.sh $(PROD_HOST) $(FE_DIR)

.PHONY: prod-runbook
prod-runbook:
	$(PROD_COMPOSE) exec axum /app/runbook

.PHONY: prod-db-backup
prod-db-backup:
	$(PROD_COMPOSE) exec -T axum /app/runbook run backup-db

.PHONY: prod-db-backups
prod-db-backups:
	$(PROD_COMPOSE) exec -T axum /app/runbook run list-backups

.PHONY: prod-db-restore
prod-db-restore:
	$(PROD_COMPOSE) exec -T axum /app/runbook run restore-db $(BACKUP_KEY_ARG)

# ------------------------------------------------------------------------------
# Benchmarking
# ------------------------------------------------------------------------------

.PHONY: benchmark
benchmark:
	bash ./scripts/benchmark.sh
