#!/usr/bin/env bash
set -euo pipefail

DEFAULT_ADMIN_EMAIL="admin@example.com"

prompt_email() {
    local value=""
    printf 'Admin email (default: %s): ' "$DEFAULT_ADMIN_EMAIL" >&2
    IFS= read -r value
    value="${value#"${value%%[![:space:]]*}"}"
    value="${value%"${value##*[![:space:]]}"}"
    printf '%s' "${value:-$DEFAULT_ADMIN_EMAIL}"
}

prompt_password() {
    local password=""
    local ch=""
    local saved_tty=""

    if [ -t 0 ]; then
        saved_tty=$(stty -g 2>/dev/null || true)
        trap '[ -n "$saved_tty" ] && stty "$saved_tty" 2>/dev/null || true; printf "\n" >&2; exit 130' INT TERM
    fi

    while [ -z "$password" ]; do
        printf 'Admin password: ' >&2
        password=""
        while IFS= read -r -s -n 1 ch; do
            if [ -z "$ch" ]; then
                break
            elif [ "$ch" = $'\x7f' ] || [ "$ch" = $'\b' ]; then
                if [ -n "$password" ]; then
                    password="${password%?}"
                    printf '\b \b' >&2
                fi
            else
                password+="$ch"
                printf '*' >&2
            fi
        done
        printf '\n' >&2
        if [ -z "$password" ]; then
            printf 'Password is required.\n' >&2
        fi
    done

    if [ -n "$saved_tty" ]; then
        stty "$saved_tty" 2>/dev/null || true
        trap - INT TERM
    fi

    printf '%s' "$password"
}

if [ -z "${ADMIN_EMAIL:-}" ]; then
    if [ -t 0 ]; then
        ADMIN_EMAIL=$(prompt_email)
    else
        ADMIN_EMAIL="$DEFAULT_ADMIN_EMAIL"
    fi
    export ADMIN_EMAIL
fi

if [ -z "${ADMIN_PASSWORD:-}" ]; then
    if [ ! -t 0 ]; then
        echo "ADMIN_PASSWORD must be set in non-interactive mode." >&2
        exit 1
    fi
    ADMIN_PASSWORD=$(prompt_password)
    export ADMIN_PASSWORD
fi

exec k6 run benchmark/index.js "$@"
