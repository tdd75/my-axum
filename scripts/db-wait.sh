#!/usr/bin/env sh
set -eu

DATABASE_URL="${DATABASE_URL:-postgresql://postgres:password@localhost:5432/my_axum}"

without_scheme="${DATABASE_URL#*://}"
userinfo=""
case "$without_scheme" in
    *@*) userinfo="${without_scheme%@*}" ;;
esac
DB_USER="${userinfo%%:*}"
DB_USER="${DB_USER:-postgres}"

host_port="${without_scheme#*@}"
path_part=""
case "$host_port" in
    */*)
        path_part="${host_port#*/}"
        host_port="${host_port%%/*}"
        ;;
esac
DB_NAME="${path_part%%\?*}"
DB_NAME="${DB_NAME:-postgres}"

DB_HOST="${host_port%%:*}"
case "$host_port" in
    *:*) DB_PORT="${host_port#*:}" ;;
    *) DB_PORT=5432 ;;
esac
case "$DB_PORT" in
    ''|*[!0-9]*) DB_PORT=5432 ;;
esac

probe_tcp() {
    if command -v nc >/dev/null 2>&1; then
        nc -z -w 1 "$1" "$2" >/dev/null 2>&1
    elif command -v bash >/dev/null 2>&1; then
        bash -c 'exec 3<>"/dev/tcp/$1/$2"' _ "$1" "$2" >/dev/null 2>&1
    else
        echo "Neither nc nor bash is available to check PostgreSQL readiness." >&2
        exit 1
    fi
}

check_port() {
    # On Windows, probing "localhost" hits ::1 first and waits ~2s before falling back to 127.0.0.1.
    if [ "$DB_HOST" = "localhost" ]; then
        probe_tcp 127.0.0.1 "$DB_PORT" || probe_tcp localhost "$DB_PORT"
    else
        probe_tcp "$DB_HOST" "$DB_PORT"
    fi
}

use_compose_pg_isready() {
    case "$DB_HOST" in
        localhost|127.0.0.1) ;;
        *) return 1 ;;
    esac
    command -v docker >/dev/null 2>&1 || return 1
    [ -n "$(docker compose ps -q postgres 2>/dev/null || true)" ]
}

check_ready() {
    check_port || return 1

    # Prefer pg_isready over TCP-only probing: Docker Desktop exposes the host port
    # before Postgres finishes initdb and starts accepting TCP connections.
    if command -v pg_isready >/dev/null 2>&1; then
        probe_host="$DB_HOST"
        [ "$probe_host" = "localhost" ] && probe_host="127.0.0.1"
        pg_isready -h "$probe_host" -p "$DB_PORT" -U "$DB_USER" -d "$DB_NAME" -t 1 >/dev/null 2>&1
        return $?
    fi

    if use_compose_pg_isready; then
        docker compose exec -T postgres pg_isready -h 127.0.0.1 -p 5432 -U "$DB_USER" -d "$DB_NAME" >/dev/null 2>&1
        return $?
    fi

    return 0
}

# Fast path: PostgreSQL is already accepting connections.
if check_ready; then
    exit 0
fi

echo "Waiting for PostgreSQL to be ready..."
until check_ready; do
    echo "PostgreSQL is unavailable - sleeping"
    sleep 1
done

echo "PostgreSQL is up and ready!"
