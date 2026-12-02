# Libraries on a library server

A library server keeps a library's rows and parts in a database that a team
shares. This page is for the people who use such a library: how to point a
library at the server, how to store your token, and what to expect when two
people edit the same part. To run the server itself, see
`crates/signex-library-server/README.md`.

## What a library-server library is

A normal library is a folder: a `.snxlib` file with its parts beside it, often
under Git. A library-server library is different. Its `.snxlib` file is only a
pointer. The rows and parts live on the server, and every read and write goes
there.

The file has `kind = "database"` in its `[mode]` section, the server `url`,
and an `auth` value:

```toml
[mode]
kind = "database"
url = "https://lib.example.com"
auth = "@signex-keychain:team"
```

Signex never opens such a file as a local copy. If the server cannot be
reached, or no token is stored, the library does not open, and the reason is
shown in Messages. Nothing is written to your disk in its place.

## Your token

`auth = "@signex-keychain:NAME"` means: read the token from the OS keychain
entry called `NAME`. The entry is tied to the server's address, so a library
file that names `NAME` but points at another server cannot read your token.

Store the token once per server and name with `signex-cli`:

```
printf '%s' "$TOKEN" | signex-cli library token set https://lib.example.com team
```

The token comes from standard input only, so it stays out of shell history.
Nothing prints it. `signex-cli library token remove <url> <name>` deletes it.
See [`library token`](CLI.md#library-server-tokens) for the details.

Ask the server's administrator for your token. Each person has their own, which
is how the server knows who holds a lock.

## Trusting a server

A `.snxlib` can name any server. So the first time Signex meets a server, it
asks before it sends anything, with the card **Trust this library server?**
The card names the library file and the server. Press **Confirm** to trust the
server. Signex remembers the answer in your settings and does not ask again for
that server. Until you confirm, the library stays closed and no request is
made.

Signex asks once per server address (`scheme://host[:port]`), so a change of
host or port asks again.

### In the command line

`signex-cli` has no window to ask in. Name each server you trust on the command
line:

```
signex-cli run project.snxprj --trust-origin https://lib.example.com < commands.jsonl
```

`--trust-origin` can be repeated. A server named only in a file is never
trusted. See [Usage](CLI.md#usage) for the other options.

### Why `${env:...}` tokens are limited

A library file may say `auth = "${env:SOME_NAME}"`. That would let a file you
downloaded send any secret in your environment to a server of its choosing.
So:

- The app refuses an `${env:...}` token. Use a keychain entry.
- `signex-cli` accepts one only for a server given with `--trust-origin`, and
  only the names `SIGNEX_LIBRARY_TOKEN` and `SIGNEX_LIBRARY_TOKEN_<name>`.
  Any other name is refused.

This is the way to run on a machine with no OS keychain, such as CI. There is
no plaintext fallback.

## Row locks

When you open a row of a server library for editing, Signex takes a lock on it
on the server. The lock lasts while the editor tab is open. Signex renews it
in the background and gives it up when you close the tab or save for the last
time.

While you hold a row, nobody else can write it. In the Library Browser the
row shows a small lock icon in its Internal PN cell; hover it to read "Being
edited by Ada". The icon is read when the library refreshes, so it clears on the
next refresh after the lock is released or expires. Your own locks show no icon.
If they open the row anyway, its editor shows a banner at the top, "Ada is
editing this component. It is open read-only.", and Save is off. When you close
it, they can open the row to edit.

The server may also require a lock for every write (its
`SIGNEX_REQUIRE_LOCKS` setting). Signex takes the lock for each write it makes,
and a command run from `signex-cli` takes it for the one write and lets go
afterwards.

A lock can be lost. It lapses if Signex cannot reach the server for long
enough, and then someone else may take the row. When that happens you see:
"The edit lock was lost: Bob is editing this component. Your edits are kept;
Save is off." Your draft stays in the editor and is not thrown away. Copy what
you need from it, then close the editor and open the row again once the other
person is done.

The lock names the person, not the machine, so a lock your agent holds under
your token shows as yours.

## What is not available

A server library has no files of its own and no Git repository, so these are
not available on it:

- Git: Commit now, Enable Version Control and repairing a repository.
- History: the History panel and restoring from an entry.
- Features that write files beside the library, such as symbol and footprint
  container files.
- Editing symbols, footprints and simulation models. In this version a server
  library's parts are used and placed, not edited. Edit them in a local
  library.

The controls for these are hidden. A key, command or agent that still reaches
one is refused with a line in Messages that names the feature.
