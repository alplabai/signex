-- #3411 — edit locks held by a signed-in user.
--
-- One row per locked row or primitive. `table_name` is a scope key, never a
-- user-visible table: `row:<table>` for a component row, `prim:<kind>` for a
-- symbol, footprint or sim, so a component table that happens to be named
-- `symbols` cannot collide with a primitive. The primary key is the unique
-- key: of two writers racing for one target only one insert lands.
--
-- `lock_id` is a random bearer secret for renew and release; it is never
-- logged and never returned to anyone but the holder. `expires_at` and
-- `acquired_at` are fixed-width UTC timestamps written from the server clock
-- (`%Y-%m-%dT%H:%M:%S%.6fZ`), so they compare as text. Same DDL for SQLite
-- and Postgres.

CREATE TABLE row_locks (
    library_id    TEXT NOT NULL,
    table_name    TEXT NOT NULL,
    row_id        TEXT NOT NULL,
    lock_id       TEXT NOT NULL,
    user_id       TEXT NOT NULL,
    display_name  TEXT NOT NULL,
    acquired_at   TEXT NOT NULL,
    expires_at    TEXT NOT NULL,
    PRIMARY KEY (library_id, table_name, row_id)
);

-- The per-user cap counts a user's locks; the sweep deletes by expiry.
CREATE INDEX idx_row_locks_user ON row_locks(user_id);
CREATE INDEX idx_row_locks_expires ON row_locks(expires_at);
