# my-axum

A Rust backend for managing accounts and sharing files. It uses Axum for HTTP and
WebSockets, Toasty with PostgreSQL for storage, and Redis for background jobs.
The worker runs in the same process as the API.

- Sign in with a password, Google or a passkey. View devices and revoke sessions.
- Upload files, organize folders, share links and preview images, PDFs and videos.
- Transfer files to and from Google Drive or export folders as ZIP archives.
- Manage users, storage quotas, feedback and application settings as an admin.

## Run locally

Install stable Rust, Make, Docker with Compose, and pre-commit. The database
startup check also needs `nc` or Bash.

```sh
cp .env.example .env
openssl rand -hex 32
```

Paste the generated value into `JWT_SECRET` in `.env`. Set `APP_URL` to the
frontend origin (default `http://localhost:3000`).

```sh
make           # install dev tools, start PostgreSQL, Redis and Mailpit, apply migrations
make runbook   # select create-admin and set a password
make dev       # start the API on port 8000
```

On later runs, start the containers with `docker compose up -d` if needed,
then run `make dev`.

Open [Swagger UI](http://localhost:8000/docs) to try requests. Local verification
and password reset emails go to [Mailpit](http://localhost:8025).

## Optional integrations

| Feature | Setup |
| --- | --- |
| File uploads | Set the `S3_*` values from [.env.example](.env.example) for an S3-compatible bucket. |
| PDF and video previews | Install Poppler (`pdftoppm`) and FFmpeg (`ffmpeg`, `ffprobe`). |
| Google sign-in and Drive | Set `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET`. Enable the Drive API for transfers. |
| Outgoing email | Set `MAIL_PROVIDER` to `smtp` or `resend` and supply the matching credentials. |

## API and background jobs

HTTP routes start at `/api/v1/`. The [OpenAPI schema](http://localhost:8000/docs/openapi.json)
lists request bodies, responses and authentication requirements.

For example, `POST /api/v1/file/export/` returns `202` with a `task_id`.
Subscribe to `/ws/v1/task/{task_id}/` to receive the latest cached progress and
subsequent updates. Use `DELETE /api/v1/task/{task_id}/` to request cancellation.

The server writes daily JSON logs to `logs/axum/`. Tests log to the console only.

Console and file each have a queue of 16,384 events. When a queue fills, the server writes warnings and higher levels synchronously. It drops lower levels for that destination and increments the `logs.dropped` counter with a `destination` tag (`console` or `file`). A synchronous entry can appear before older queued entries. OTLP export uses its own pipeline.

Both backends write JSON Lines with UTC timestamps to the daily file and send the same JSON lines (`INFO` and above, with OTel `trace_id`/`span_id` correlation) over OTLP to Grafana Loki when `OTEL_EXPORTER_OTLP_ENDPOINT` is set. Each event has `timestamp`, `level`, `service`, `source`, `message`, `request_id`, `user_id` and `user_email`. IDs and authenticated email addresses are full strings or `null` when unavailable. Logs contain personal data. Non-response events keep additional properties in `fields`.

HTTP responses use `source="api"` and `message="response"`. The top-level fields are `method`, `path` (without query string), `route` (route template or `unmatched`), numeric `status`, `latency_ms`, `sql_time_ms`, `sql_query_count` and nullable `err`. HTTP 5xx uses `ERROR` and a status code such as `http_500`. Other responses use `WARN` from 500 ms and `INFO` below that threshold. The console shows local time and omits request and user identifiers from the response summary. Use the JSON log or Loki (`{service_name="my_axum"} | json`) for tracing. Terminal colors are disabled when output is redirected or `NO_COLOR` is set.

```sh
jq -r 'select(.message == "response") | [.timestamp,.method,.path,.status,.latency_ms,.sql_time_ms,.sql_query_count] | @tsv' logs/axum/app.log.*
```

Each HTTP `response` log includes `latency_ms` up to response creation and
`sql_query_count` with the summed `sql_time_ms` of those Toasty calls. SQL time
includes queue and database waits and excludes transaction setup, commit and
rollback. Concurrent calls can overlap, so these durations need not sum to
latency.

## Development

Start in [src/api](src/api) for routes and [src/use_case](src/use_case) for request
workflows. [Services](src/service) hold shared business rules. [Repositories](src/repository)
define filters and partial updates for [Toasty models](src/model).

| Command | Purpose |
| --- | --- |
| `make lint` | Format Rust and run Clippy |
| `make test` | Run integration tests, mostly on SQLite |
| `make test-cov` | Print line coverage |
| `make db-generate name=change_name` | Generate a migration after editing models |
| `make db-migrate` | Apply migrations after reviewing the [SQL](toasty/migrations) |
| `make runbook` | Open the admin tools |
| `make benchmark` | Run k6 against a running API with an isolated database |

## Production

Copy [.env.prod.example](.env.prod.example) to `.env.prod` on the server. Set
`APP_URL`, `JWT_SECRET` and a matching password in `POSTGRES_PASSWORD` and
`DATABASE_URL`. Set `APP_ENV=prod` if the server also has a local `.env`.

```sh
make docker-prod   # first launch or Compose changes
make prod-runbook  # create the first admin
make deploy        # subsequent releases
```

Set `BACKUP_S3_BUCKET` to a private bucket for daily PostgreSQL backups.
Use `make prod-db-backups` to list them. **Restoring a backup replaces all
tables, including migration history.**

[MIT License](LICENSE)
