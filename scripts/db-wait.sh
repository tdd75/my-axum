#!/usr/bin/env sh
set -eu

DATABASE_URL="${DATABASE_URL:-postgresql://postgres:password@localhost:5432/my_axum}"

host_port="${DATABASE_URL#*@}"
host_port="${host_port%%/*}"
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

# Fast path: PostgreSQL is already up, no need to sleep.
if check_port; then
    exit 0
fi

echo "Waiting for PostgreSQL to be ready..."
until check_port; do
    echo "PostgreSQL is unavailable - sleeping"
    sleep 1
done

echo "Port is open, waiting for app layer to stabilize..."
sleep 2
echo "PostgreSQL is up and ready!"
