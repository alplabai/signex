# Building on signex-app

A binary of your own that depends on `signex-app` (see
[EXTENSION_API.md](EXTENSION_API.md)) is a separate executable, so it carries
its own Windows resources: signex-app links its own to `signex.exe` only, so
your binary starts with none (#3928). `signex.exe` gets its Explorer and
taskbar icon and its per-monitor v2 DPI setting from two files in this
repository, which `crates/signex-app/build.rs` embeds: `winres` writes the
resource file and `embed-resource` links it to that one binary.

| File | What it is |
|---|---|
| `installer/windows/signex.ico` | The multi-size application icon. |
| `installer/windows/signex.manifest` | Per-monitor v2 DPI awareness, long paths, Windows 10/11 compatibility. |

Without the manifest Windows bitmap-stretches the window at 125 % or 150 %
scaling, so a downstream binary should embed it. The icon is the Signex mark;
use your own `.ico` if the binary has a brand of its own, and keep the
manifest.

There is no crate for these files: a dependency on `signex-app` by `git` or by
`path` checks out the whole repository, and the files sit at a fixed place in
it, two directories above `crates/signex-app`.

## build.rs

```toml
# Cargo.toml of the downstream binary
[build-dependencies]
serde_json = "1"
winres = "0.1"
```

```rust
// build.rs of the downstream binary
use std::path::PathBuf;
use std::process::Command;

/// The root of the checkout that holds `signex-app`, from `cargo metadata`.
fn signex_checkout() -> PathBuf {
    let output = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1"])
        .output()
        .expect("cargo metadata runs");
    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("cargo metadata prints JSON");
    let manifest = metadata["packages"]
        .as_array()
        .and_then(|packages| packages.iter().find(|p| p["name"] == "signex-app"))
        .and_then(|package| package["manifest_path"].as_str())
        .expect("signex-app is a dependency");
    // <checkout>/crates/signex-app/Cargo.toml
    PathBuf::from(manifest)
        .ancestors()
        .nth(3)
        .expect("the manifest is inside a checkout")
        .to_path_buf()
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let windows = signex_checkout().join("installer").join("windows");
    let icon = windows.join("signex.ico");
    let manifest = windows.join("signex.manifest");
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-changed={}", manifest.display());

    let mut resource = winres::WindowsResource::new();
    resource.set_icon(icon.to_str().expect("a UTF-8 path"));
    resource.set_manifest_file(manifest.to_str().expect("a UTF-8 path"));
    if let Err(error) = resource.compile() {
        // The binary still runs without them, only unstyled in Explorer and
        // soft at high DPI.
        println!("cargo:warning=winres failed to embed resources: {error}");
    }
}
```

`winres` needs the Windows resource compiler (`rc.exe`, or `windres` on a GNU
toolchain) when it builds for Windows; a build for another target skips the
whole step. `compile()` links the resource as a link library, which reaches
every executable that links your package's library target too; if your
package has one, link it to your binary only, as signex-app's `build.rs` does.

If the binary is built from a vendored or unpacked copy that has no
`installer/` folder, copy the two files into your own repository instead and
point `windows` at that folder; they are plain files under the repository's
Apache-2.0 licence.

## Packages

The scripts under `installer/` can package your binary under its own name, so
it installs beside Signex instead of over it. With nothing set they build
Signex.

The Linux and macOS scripts read the environment; `installer/product.sh` lists
every variable:

```sh
PRODUCT_NAME="My Board Tool" PRODUCT_BIN=my-board PRODUCT_ID=com.example.my-board \
  installer/linux/build-deb.sh target/release/my-board 1.2.3 amd64
```

The Windows script takes the same as defines, listed at its top. `ProductId` is
a GUID of your own and `ProductProgId` the prefix of your file type ids:

```
ISCC.exe /DVersion=1.2.3 /DArch=x64 /DBinary=C:\build\my-board.exe ^
  "/DProductName=My Board Tool" /DProductBin=my-board ^
  /DProductId=<your GUID> /DProductProgId=MyBoard installer\windows\signex.iss
```

- The binary name and the identifiers go together: the scripts refuse a new
  binary name with Signex's identifier, and Signex's binary name with a new
  identifier.
- The Debian package lives in `/opt/<binary name>` with a link in `/usr/bin`,
  because two packages may not hold the same file and the app looks for its
  stock library next to itself.
- Each package registers the `.snx*` file types. On Windows the one installed
  last opens them; removing it leaves the types without a program until the
  other is installed again. On Linux and macOS the system and the person
  choose.
- Signex's licence and notices ship with every package. Add your own with
  `PRODUCT_LICENSE_DIR`, or `ProductLicenses` on Windows.
- `TEXTCONV_PATH`, or `Textconv` on Windows, ships a compiled
  `signex-textconv` beside your binary, so git shows short footprint diffs
  ([CLI.md](CLI.md), "library textconv"). Without it git shows the full text.

## Using signex-cli's confinement and attached runner

A binary that sends catalog commands to a running Signex on its own behalf can
depend on the `signex-cli` library crate and reuse the checks the `signex-cli`
binary makes, instead of rewriting them. The `signex-cli` binary is built from
the same items, with the client name `"signex-cli"`.

| Item | What it does |
|---|---|
| `signex_cli::Attached::new(connection, client, policy, run_id, project)` | A run attached to a running Signex (`ProjectLease::look_up`, then `signex_cli::Connection::to`). `client` is your program's name: it rides on every request and the app records it in its access journal with the run's rights. `execute(seq, &request)` checks the command against the policy, sends it and returns the scrubbed answer as a `ResultLine`; `reject(seq, reason)` reports a line that is not a command. The connection sends the policy's mode (`Policy::mode`), set here over any `Connection::with_mode` (#3513): a Manual policy is given Edit and Save on an attached run because the app asks its person, so the app must be told the run is Manual. |
| `signex_cli::policy::{Policy, Approved}` | The run's capabilities, permission mode and extra folders; `authorize` and `authorize_attached` turn a `Request` into an `Approved` command or a refusal. |
| `signex_cli::protocol::{Request, ResultLine, Status, Mode}` | The command and the result line, as `docs/CLI.md` describes them. |
| `signex_cli::folder_and_roots(project)` | The project's folder and the roots a run may name paths in (the folder alone; nothing the project file lists widens it). |
| `signex_cli::confine::{confine, resolve, canonical}` | Resolve a path through links and `..` and refuse one outside the roots. |
| `signex_cli::named_document_paths(policy, roots, approved, hide_path, resolve)` | The files a command's `document` operands name, each resolved by the app and confined. |
| `signex_cli::authorize_edits(policy, base, roots, approved, resolve)` | Authorizes each edit of an `apply_edits` call as a command of its own. |
| `signex_cli::scrub_command(meta, data, inside)` | An answer without what names a file `inside` refuses, judged by the keys the command's catalog row declares (`CommandMetadata::path_keys`). `scrub_data` does the same for an answer whose command is not known, using every row's keys; `scrub_changed` filters a `changed` list. |

```rust
use signex_app::configure::native::{native_project_lease, project_key};
use signex_io::{ProjectHolder, answer_inline};

let lease = native_project_lease()?;
let key = project_key(&project)?;
let holder = answer_inline(|reply| lease.look_up(key, reply)).map_err(|_| "no answer")??;
let ProjectHolder::App(app) = holder else {
    return Err("no running Signex has the project open".into());
};
let connection = signex_cli::Connection::to(&*lease, &app)?; // `Attached` sends `policy.mode`, see above
let mut run = signex_cli::Attached::new(connection, "my-tool", policy, run_id, &project)?;
let line = run.execute(1, &request); // one ResultLine, confined to the project folder
```

The helpers behind these (the `sheets` filter, the answer for an unknown id,
the side-write check of a save) are not public.
