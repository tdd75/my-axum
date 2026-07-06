# syntax=docker/dockerfile:1

FROM rust:bookworm AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock Toasty.toml ./
COPY src ./src
COPY toasty ./toasty

RUN --mount=type=cache,id=my-axum-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=my-axum-target,target=/app/target \
    cargo build --release --locked --bins \
    && mkdir /out \
    && cp target/release/my-axum target/release/runbook target/release/migrate /out/

FROM debian:bookworm-slim AS runtime
WORKDIR /app

# Match pg_dump and pg_restore to the PostgreSQL server in Compose.
ARG PG_MAJOR=19
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates postgresql-common \
    && /usr/share/postgresql-common/pgdg/apt.postgresql.org.sh -y \
    && apt-get install -y --no-install-recommends \
        libssl3 zlib1g poppler-utils ffmpeg postgresql-client-${PG_MAJOR} \
    && rm -rf /var/lib/apt/lists/*

RUN useradd --system --uid 10001 --home-dir /app --shell /usr/sbin/nologin app \
    && mkdir logs && chown app:app /app logs

COPY --from=builder /out/my-axum /out/runbook ./
COPY --from=builder /out/migrate /usr/local/bin/migrate

USER app
