# signex-library-server

HTTP service that hosts Signex component libraries (rows, symbols,
footprints, simulation models) for the database library adapter in
`signex-library`. For the people who use a library on this server (tokens, the
trust card, row locks), see `docs/LIBRARY_SERVER.md`.

## Running

```sh
cargo run -p signex-library-server
```

With no configuration it listens on `127.0.0.1:3535`, with no token and an
in-memory SQLite database. That is a local development mode: **every row is
lost when the process stops.**

## Configuration

| Variable | Meaning |
|---|---|
| `SIGNEX_LIBRARY_BIND` | `host:port` to listen on. Default `127.0.0.1:3535`. |
| `SIGNEX_API_TOKENS_FILE` | Path of the per-user token file (see Users and tokens). Read at startup. |
| `SIGNEX_API_TOKEN` | Legacy single bearer token; every holder is the one user `shared`, for every library. May be combined with the token file. |
| `SIGNEX_REQUIRE_LOCKS` | `1` / `true` / `yes`: a write that holds no lock is refused. Default off: `If-Match` alone still works. |
| `SIGNEX_DATABASE_URL` | Persistent database, `postgres://…` or `sqlite://<file>`. Unset: ephemeral in-memory SQLite. Migrations run at startup. |
| `SIGNEX_ALLOW_INSECURE_BIND` | `1` / `true` / `yes` (or the `--allow-insecure-bind` flag) allows a non-loopback bind. The server has no TLS. |
| `SIGNEX_TRUSTED_PROXIES` | Comma-separated proxy IPs whose forwarding header the rate limiter believes. |
| `SIGNEX_TRUSTED_PROXY_HEADER` | `x-forwarded-for` or `forwarded`: the header that proxy writes. Required when `SIGNEX_TRUSTED_PROXIES` is set. |
| `RUST_LOG` | Log filter (`tracing` env filter). |

With neither `SIGNEX_API_TOKENS_FILE` nor `SIGNEX_API_TOKEN` set there is no
authentication and every caller is the user `anonymous`.

A non-loopback bind is refused at startup unless all three hold:
`SIGNEX_ALLOW_INSECURE_BIND` is on, a token source (`SIGNEX_API_TOKENS_FILE` or
`SIGNEX_API_TOKEN`) is set and `SIGNEX_DATABASE_URL` is set. A token file that
cannot be read, or that lists no user while `SIGNEX_API_TOKEN` is unset, stops
the server at startup.

## Users and tokens

Each person gets their own token, so the server knows who is editing. Create a
user:

```sh
signex-library-server add-user alice "Alice A." --tokens-file /etc/signex/tokens.toml
```

It prints the token **once** and stores only its SHA-256 hash; the file is
created readable by its owner only. `--tokens-file` defaults to
`SIGNEX_API_TOKENS_FILE`. Give the token to the user (the client keeps it in the
OS keychain) and restart the server so it loads the entry.

While it reads and replaces the token file, `add-user` holds a lock on a
`<tokens>.lock` file beside it (`tokens.toml.lock` for `tokens.toml`), so two
runs at once both keep their users. The lock file is created on first use, holds
nothing and may stay; do not delete it while an `add-user` runs. The folder must
be writable by the account that runs `add-user`. The token file is replaced
through a fresh temp file beside it, so a crashed run's leftover never passes its
mode on.

The file is plain TOML, so a user is removed or a token replaced by editing it
and restarting:

```toml
[[users]]
user_id = "alice"
display_name = "Alice A."
token_sha256 = "<64 hex digits>"
# Optional (#3064): the library ids this token may use. Absent: every library.
libraries = ["<library id>"]
```

`libraries` limits a token to those library ids: a request for any other
library, named in the query or in the JSON body, answers `403`, and such a
token must name a `library_id` to list symbols, footprints or sims. A user or a
token listed twice, an empty one, or an unknown field refuses the start. Every
write is logged with the user that made it.

On Linux and macOS the server refuses to start when the file's group or other
users may read or write it: keep it private to the server's account
(`chmod 600`; `add-user` creates it so). Windows has no such mode to check, so
there the operator must keep it private: an ACL that grants only the server's
account access.

`shared` and `anonymous` name the built-in identities and cannot be user ids.
The server resolves the bearer token to a user and ignores any user or holder
name a client sends. The display name is shown only to authenticated callers,
in lock answers; `/health`, `/version` and a `401` never carry it.

## Edit locks

A client locks a row (or a symbol, footprint or sim) for the length of an edit,
and another user's write to it is refused with `423` and the holder's name. A
lock lives in the database (`row_locks`, migration 0011), so it survives a
restart; it ends only by expiry or by its holder releasing it (there is no
admin force-release), and the same user can take their own lock again, for
instance after a crash.

| Route | Does |
|---|---|
| `POST /tables/:name/rows/:row_id/lock?library_id=` | Acquire. Optional body `{"ttl_secs": n}`; the default is 120 s, the most 900 s. Answers `{lock_id, holder: {user_id, display_name}, expires_at, ttl_secs}`. |
| `PUT` the same path | Renew (heartbeat) for `ttl_secs` from now. Needs `x-signex-lock: <lock_id>`. `410 lock_gone` when it already lapsed; `423` when someone else holds it now. |
| `DELETE` the same path | Release. Needs the same user and `x-signex-lock: <lock_id>`; `204`, also when nothing is held; `403` for anyone else. |
| `GET` the same path | `{"held": false}` or `{"held": true, holder, expires_at}`. Never the lock id. |

`/symbols/:uuid/lock`, `/footprints/:uuid/lock` and `/sims/:uuid/lock` take the
same four verbs. A `423` body is `{"error", "code": "row_locked", "holder":
{"user_id", "display_name"}, "expires_at"}`.

A write (`PUT`, and `DELETE` of a row) checks the lock and `If-Match` in one
transaction, lock first, so the writer sees the holder instead of a stale
revision. Another user's live lock refuses it; an expired lock does not block.
`x-signex-lock-release: true` on the write ends the caller's lock in the same
transaction. When a lock lapses mid-edit and another user takes the row, the
late save is refused naming the new holder. With `SIGNEX_REQUIRE_LOCKS` on, a
write with no live lock is refused `423` with `code: "lock_required"`.

Other refusals: `409` `lock_limit` when a user already holds 50 locks, `403`
`not_lock_holder` / `lock_id_mismatch`, `404` for a row that does not exist.
Expired locks are deleted when next touched and by a sweep every minute
(`LOCK_SWEEP_INTERVAL`). A lock id is a secret between server and holder and is
never logged.

A caller on the legacy shared token is the one user `shared`: every client
looks the same, so locks cannot tell them apart. Use per-user tokens.

## Deploying

The server speaks plain HTTP. Put it behind a reverse proxy that terminates
TLS, and either bind the server to loopback on the proxy host or allow the
insecure bind only on an interface the proxy alone can reach. Set
`SIGNEX_TRUSTED_PROXIES` / `SIGNEX_TRUSTED_PROXY_HEADER` to the proxy, or
every client shares one rate-limit bucket.

## Schema levels: older clients are refused

A client build older than the server's schema would drop fields it does not
know when it saves, erasing them for everyone. The server refuses such a write
instead, and advertises the levels it needs in `GET /version`:

```json
{ "name": "signex-library-server", "version": "…", "row_schema": 5,
  "primitive_revisions": true, "primitive_schema": 1 }
```

| Writes | Required header | Refusal |
|---|---|---|
| `POST /tables/:name/rows` and `PUT /tables/:name/rows/:row_id` | `x-signex-row-schema: <n>`, `n` at least `row_schema` | `400`, `code: "row_schema_too_old"` |
| `POST /symbols`, `/footprints`, `/sims` and `PUT` of `/symbols/:uuid`, `/footprints/:uuid`, `/sims/:uuid` | `x-signex-primitive-schema: <n>`, `n` at least `primitive_schema` | `400`, `code: "primitive_schema_too_old"` |

A missing, malformed or lower value is refused with the code above. The
signex client sends both headers and turns either refusal into a message to
upgrade signex and the library server together. **Breaking:** a signex build
from before `primitive_schema` sends no primitive header, so it can no longer
save symbols, footprints or sims on an upgraded server; upgrade the clients with
the server.

## Part numbers are unique per library

A part number (`internal_pn`, compared with surrounding white space removed and
case-sensitively) is held by at most one row in a library, across all of its
tables; a blank one is exempt. The database enforces it with a unique index on
`component_rows.pn_key`, so two writers racing the same new number end with one
row and one `409`.

On start-up the server recomputes `pn_key` from the part number in every
stored row's payload and builds the index (migration 0010). If a library
already holds the same number twice it refuses to start, names each clash
(`table/row_id`) and changes nothing. Fix it by giving all but one row of each
clash a new number **in the payload**, which is what readers return, and in the
`internal_pn` column, bumping `revision` and `updated_at` so copies open in a
client reload instead of failing on save, then start again. On every start the
server also compares each row's `pn_key` with its payload and repairs a stale
one (refusing, with the same report, if the repair would clash).

**Upgrading: stop every library server first.** A replica still running the
previous version keeps writing rows without a checked key while the new one
migrates; those rows are only caught at the next start.


```sql
-- SQLite
UPDATE component_rows
   SET payload = json_set(payload, '$.internal_pn', 'NEW-PN'), internal_pn = 'NEW-PN',
       revision = revision + 1, updated_at = strftime('%Y-%m-%dT%H:%M:%f+00:00', 'now')
 WHERE library_id = '...' AND table_name = '...' AND row_id = '...';

-- Postgres
UPDATE component_rows
   SET payload = jsonb_set(payload::jsonb, '{internal_pn}', to_jsonb('NEW-PN'::text))::text,
       internal_pn = 'NEW-PN', revision = revision + 1,
       updated_at = to_char(now() AT TIME ZONE 'utc', 'YYYY-MM-DD"T"HH24:MI:SS.US"+00:00"')
 WHERE library_id = '...' AND table_name = '...' AND row_id = '...';
```

## Client credentials

A library's `auth` in `library.toml` is the token itself, an
`${env:SIGNEX_NAME}` reference to an environment variable that holds it, or
`@signex-keychain:<name>`: the token stored in the OS keychain under an
entry tied to this server's origin and `<name>`, so a library file that names
`<name>` but points at another server cannot read it. Store it with
`signex-cli library token set <url> <name>` (`docs/LIBRARY_SERVER.md`). A
keychain entry that is missing or a keychain that cannot be read refuses the
connection with the reason; the reference is never sent as a token. The
client refuses to send a token over `http://` to a host that is not loopback.

## Known limitations (Community Preview)

- **No row audit table.** Writes are logged with their user, but rows do not
  record who changed them last (a lock names its holder only while it lasts).
  The legacy `SIGNEX_API_TOKEN` is one shared password for everyone, for every
  library; prefer the token file. Rotate a token by editing the file and
  restarting. Keep the server on a network you trust.
- **No built-in TLS** (see Deploying).
