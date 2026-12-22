# Extension API

`signex-app` is a library as well as the Community binary. Another binary can
link it, install its own **extensions** and run the same application with
them. This page is the contract for those extensions (#2495, part of #2326).

The code is `crates/signex-app/src/extension/` (`signex_app::extension`) and
`crates/signex-app/src/launch.rs` (`signex_app::launch`).

## What it is, and what it is not

- **In-process and compile-time.** An extension is trusted Rust code, linked
  into the binary at build time and installed once, at startup, before the
  first window opens.
- **Not the plugin system.** The Plugin System band in `docs/ROADMAP.md`
  (sandboxed modules loaded while the app runs) and slice S-P in ADR-0006 load
  untrusted code at run time. This API does not. A later plugin host can
  register through the same extension points, so the two do not compete.
- **The Community binary installs nothing.** Its `main` calls
  `signex_app::launch::run(Vec::new())`; with no extension installed every
  menu, command, panel, keymap and golden fixture is unchanged.

## Depending on signex-app

A crate outside this workspace that depends on `signex-app` by git rev must
also copy the root `Cargo.toml`'s `[patch.crates-io]` block: the
`alplabai/iced` fork rev and the vendored `iced_fonts`. Cargo applies
`[patch]` only from the root of the workspace being built, so without the
block the downstream resolves `iced = "0.15.0-dev"` from crates.io and the
build fails. The trait signatures name `iced::Task` and `iced::Element`, so
the downstream must use the same iced. The block moves with the pinned rev:
when the rev changes, copy the new block from that rev's `Cargo.toml`.
`signex_app::extension::iced` re-exports the iced the API is built on, so an
extension crate can name its types without a dependency line of its own.
This repository does not build such a crate, so the failure is loud and at
build time, not silent.

## Running with extensions

```rust
use signex_app::extension::Extension;

struct Sample;

impl Extension for Sample {
    fn name(&self) -> &str {
        "sample"
    }
}

fn main() -> iced::Result {
    signex_app::launch::run(vec![Box::new(Sample)])
}
```

`launch::run` does everything the Community `main` does (command-line
arguments, logging, fonts, the window) and installs the extensions before the
first window. Install checks every name and refuses the whole set when one is
invalid or two are the same: the process prints the reason and exits with
status 2, as for a bad command-line argument. A binary never runs with half
its extensions.

A test or a binary with its own runtime can install a set itself with
`ExtensionHost::install` and hand it to a model with `Signex::with_extensions`.

## The `Extension` trait

| Method | When it is called | Default |
|---|---|---|
| `name(&self) -> &str` | At install. | none, required |
| `register(&mut self, points: &mut ExtensionPoints)` | Once, at install, in the order the binary listed the extensions. | adds nothing |
| `update(&mut self, message: ExtensionMsg) -> Task<Message>` | For each `Message::Extension` addressed to this extension, and no other message. | does nothing |
| `unreviewed_work_later(&self, closing: &Closing, reply: UnreviewedWorkReply)` | When a project closes or the application quits (see "Unreviewed work on close"). | answers what `unreviewed_work` returns |
| `unreviewed_work(&self, closing: &Closing) -> Option<UnreviewedWork>` | Deprecated: by the default `unreviewed_work_later`, at once. | holds nothing |

The extension object is its state. It lives in the application model, and
after install only the update loop calls into it, so `update` is its one
mutation site, as for every other part of the application (ADR-0001). Long or
blocking work goes in the returned `Task`, never inline. An extension is
`Send + 'static`.

### One module to import from

Everything an extension names is in `signex_app::extension` (#3086). That
includes the application's `Message`, which `update` returns a `Task` of and
`Message::Extension` carries, and `PanelPosition`, the dock region a panel
opens in. Both are re-exports: `signex_app::app::Message` and
`signex_app::dock::PanelPosition` are the same types, kept for the
application's own code. An extension crate imports neither of those paths, so
it does not depend on the application's module layout. The example extension
is held to it by a test (see "Walkthrough: an example extension").

## Ids

An extension's name starts with a lowercase ASCII letter and holds only
lowercase ASCII letters, digits and `_`. It is unique among the installed
extensions.

Every id an extension adds (a catalog command, a panel key, a menu row, a
Start-screen section, a preference) is `ext.<name>.` followed by exactly one
snake_case segment, for example `ext.sample.say_hello`; `ext.sample.say.hello`
is refused (Caner, 2026-11-25; docs/DECISIONS.md). Built-in ids never start with `ext.`, so an extension id cannot
collide with a built-in one or with another extension's.
`ExtensionId::prefix` gives the prefix and `ExtensionId::owns` checks an id
against it. One function holds the whole rule,
`signex_commands::is_extension_id` (re-exported as
`signex_app::extension::is_extension_id`): `AppCommandId::new`, every
extension point and the dock layout's kept keys all read it. Built-in command
ids stay locked by `scripts/catalog-ids.txt`; extension ids are not listed
there.

An `ExtensionId` has no public constructor: install makes one per extension,
and the extension receives its own from `ExtensionPoints::owner` in
`register` (or `PreferenceValues::owner`). So an extension addresses
messages to itself only and cannot pose as another.

## Messages

The root `Message` has one variant for every extension, `Message::Extension(ExtensionMsg)`.
An `ExtensionMsg` carries the id of the extension it is for and a payload of
that extension's own message type:

```rust
let message = ExtensionMsg::new(points.owner().clone(), SamplePinged(3));
// in Sample::update:
if let Some(SamplePinged(n)) = message.payload::<SamplePinged>() { /* ... */ }
```

The update loop hands the message to the one installed extension of that id.
A message for an id that is not installed is dropped with a log line. Name
payload variants as past-tense events, as the rest of the application does
(`FileLoaded`, not `LoadFile`). A payload is `Debug + Send + Sync + 'static`.

**What `update` may send.** The `Task` an `update` returns (the extension's,
a panel's or a title bar item's) is a `Task<Message>` of the whole root
`Message`, and the application runs what it sends as it runs any message.
An extension can therefore send `Message::Edit(EditMsg::DeleteSelected)` and
the selection is deleted, whatever its commands declare: a command registered
with `mutates_doc = false` promises nothing about its `update`. Extensions
are trusted, linked code, so this is a statement of the contract, not a
fence. Only `Message::Extension` and the items named under "Changes by
version" are versioned; any other root variant may change in any release
without a version bump, and a downstream that sends one carries that risk.

**What `update` may not send (#4039).** Only the person changes
Preferences, "Allow agent connections" among them, and answers an agent.
From every `Task` an extension's `update` returns (the extension's, a
panel's, a full-window surface's, a title bar item's, and the one answering
a `ContextChanged`, a `NewProjectClosed` or a `FullWindowSurfaceLeft`) the
application lets through, of
`Message::Preferences`, only `PreferencesMsg::Open`, `PreferencesMsg::Nav`
and, under `PreferencesMsg::Inner`, `PrefMsg::Nav`, `PrefMsg::NavSearchChanged`
and `PrefMsg::Noop`; it lets no `Message::Agent` through (an approval answer
among them). It also drops a panel toggle
(`ExtensionPanelKind::toggle_message`) of a panel another extension owns.
Each message withheld becomes the inert message and a log line. A Preferences Save, and a connected agent's mode, change nothing
while Preferences is closed, whoever sends them. This guard is an API
contract for the messages an extension sends, not a sandbox: extensions are
trusted code, built into the application.

While a branch switch's checkout runs, every `Message::Extension` is held and
reaches `update` once the checkout has reported back, in the order it came.
The app cannot tell an extension's own task result from an action, and a
dropped result (a lease taken by another user, say) would leave the lease
hook answering from stale state (#3076).

## The active context {#active-context}

An extension can read what the person is working on (#3085): the active
project, the document in front and its selection. It is an
`ExtensionContext`, read-only and built from state the application already
holds; reading it does no file or network IO, and nothing in it can change
the application.

| Field | What it holds |
|---|---|
| `project: Option<ActiveProject>` | The project export, ERC and annotate use. With a sheet in front, the project whose sheet list or hierarchy holds the sheet; a sheet that no project holds is loose, even one in a project's folder. With any other tab in front (board, symbol, footprint, component row, project, Gerber viewer, library browser, notebook), or no tab, the active project. `id` (the id in its `.snxprj`), `folder` and `name`. |
| `document: Option<FocusedDocument>` | The document in the main window's front tab: `id` (the id stored in it, which the catalog's read commands take), `kind` (`DocumentKind`: schematic, board, symbol, footprint, component row or project), `path` (`None` for a component row) and `revision` (a sheet's or a board's, as `read_document` reports it; `None` for the other kinds). `None` while the tab in front holds no document (Gerber viewer, library browser, notebook). |
| `selection: Vec<SelectedObject>` | That document's selection: `SelectedObject::Sheet` (a `SelectedItem`: a sheet object's uuid and `SelectedKind`) or `SelectedObject::Board` (an `ItemRef`: a board item). All three types are re-exported from `signex_app::extension`. Empty for the other kinds. |

```rust
// in a view hook:
let count = cx.context.selection.len();
// in Extension::update:
if let Some(changed) = message.payload::<ContextChanged>() {
    self.document = changed.context().document.clone();
}
```

- **In a view hook.** `ViewContext::context` borrows the context while the
  view is drawn. The host reads it after each update, so a view drawn after a
  change shows the change.
- **In `update`.** A change of the project, the document in front, its
  revision or its selection reaches each installed extension's own `update`
  as a `Message::Extension` with a `ContextChanged` payload.
  `changed.context()` is the context after the change; the extension keeps
  what it needs from it. A committed edit to the document in front changes
  its revision, so it sends a message too, which tells an extension that read
  the document to read it again. The changes of one frame make one message,
  so an extension never polls and is not called for every mouse move. Only
  the application makes a `ContextChanged`.
- **Ids, not data.** For more detail about a document or a selected object,
  an extension runs the read-only catalog commands (`document_info`,
  `read_document` and the like) with the ids it got here.
- **No project, no context.** While a loose sheet is in front, or another
  tab or no tab is in front and no project is active, the context is empty:
  no project, no document and no selection, and a change in that document
  sends nothing. Bringing a loose sheet to the front, or a project closing
  with none left, sends one message with the empty context.
- **The front tab only.** A selection in a tab behind the front one, in a
  tile pane that is not focused or in a window of its own is not the
  context's selection.
- **Headless runs** draw no frame, so no `ContextChanged` is sent there.
- **Not read without extensions.** With no extension installed the context
  is never read, so the application does no work for it.
- **Agent connections are not part of it.** Whether "Allow agent
  connections" is on and whether a command client can attach reach an
  extension as their own `AgentConnectionsChanged` notice, at the same frame
  after the `ContextChanged` (see "When agent connections change" under
  "Asking for agent connections").

## Reading open documents {#reading-open-documents}

A view that shows a read-only copy of an open document reads it through
`ViewContext::documents` (#3891), a `DocumentReader`. It is a view's read,
not a command: it writes no Command Log row, is not attributed to an agent,
does not need "Allow agent connections" and reads no file.

```rust
// in a full-window surface's view:
if let Some(read) = cx.documents.read(self.document) {
    if let DocumentContent::Sheet(sheet) = read.content {
        // draw `sheet`, e.g. with `document_viewer::view`, passing `read.revision`
    }
}
```

| Item | What it is |
|---|---|
| `DocumentReader::read(id) -> Option<DocumentSnapshot>` | The open document with that `DocumentId`, as it is now. `None` when no open document has the id, or it holds no data to read: a component row, a block diagram, or a board a project names that is not open (the reader does no file IO). |
| `DocumentReader::revision(id) -> Option<u64>` | The document's revision alone. |
| `DocumentSnapshot` | `id`, `kind` (`DocumentKind`), `revision` and `content`. |
| `DocumentSnapshot::revision` | The change counter `read_document` reports: a sheet's or a board's revision, which moves with every committed edit, undo and redo. `None` for the other kinds. A view that keeps something derived from the data (a layout, a cache) builds it again when the revision differs from the one it built from. |
| `DocumentContent` | The data, borrowed: `Sheet(&SchematicSheet)`, `Board(&PcbBoard)`, `Symbol(&SymbolFile)`, `Footprint(&FootprintFile)` or `Project(&ProjectData)`. `#[non_exhaustive]`. `to_json()` gives the value `read_document` pages through, in the serialisation the domain types carry. |

- **Read-only by construction.** The reader, a snapshot and its content are
  `Copy` and hold shared borrows only; none has a method that changes
  anything. An edit goes through a catalog command, as before.
- **The same data as `read_document`.** One lookup serves both, so a view and
  an agent reading the same document at the same revision see the same
  content. `read_document` still pages and narrows; the reader hands the
  whole document.
- **Ids.** A document's id comes from the active context
  (`FocusedDocument::id`, which a full-window view gets as well) or from
  anything else that names one.
- **Where it reads.** A full-window surface's view, the title bar item and
  its popover, a New Project step and a Project Options section read the
  open documents. A dock panel and a Start-screen section get a reader that
  reads nothing in this version.
- **No IO, no wait.** The data is what the application holds in memory; a
  read never blocks the view.
- **Cost.** Each `read` and `revision` builds the list of open documents
  again, so a view reads the few ids it shows, not every document each
  frame.

## Writing documents {#writing-documents}

An extension changes a document by returning an ask from `update` (#4043,
#4045). Each ask is a `Message::Extension` made by one of the functions
below; the host runs it under the permissions of whoever started the
request (see "Who asked") and answers with one reply message to the
extension's own `update`. Nothing is written behind the application's back:
every write goes through the path the application's own edits and saves
take.

| Ask | What it does | Reply |
|---|---|---|
| `submit_board_commands(owner, BoardCommandsRequest)` | Applies engine commands (`signex_engine::pcb::BoardCommand`) to one open board, named by its `DocumentId`, as one undo step labelled `label`, through `Signex::execute_board_commands` with a `CheckedStep`: the document lease, the read-only state and `expected_revision` are checked as for the application's own board edits. All commands apply, or none do. | `BoardCommandsApplied`: the board's new revision, or the refusal. |
| `open_document_from_content(owner, path, LibraryContent)` | Opens a symbol (`SymbolFile`) or footprint (`FootprintFile`) as a normal editor tab at `path`: unwritten (nothing is on disk until a save), with undo and a revision. The read API and the catalog's read and edit commands see it, and it reads as unsaved until a save. | `DocumentOpened`: the document's revision, or the refusal. |
| `replace_document_content(owner, path, LibraryContent, expected_revision)` | Replaces the whole content of a document the extension opened, as one undo step, keeping the document's own file id. Refused when the document moved past `expected_revision`, so the person's own edits are never overwritten. | `DocumentContentReplaced`: the new revision, or the refusal. |
| `save_document(owner, path)` | Saves a document the extension opened through the normal save path: the library write target, confinement, server libraries and the project-local rule. A command client's save meets the rules a command client's save meets (an unlisted library is refused, not just warned about), also when the extension asks from a deferred task. | `DocumentSaved`, sent once the write has finished (not when it starts). |

- **Refusals.** `WriteRefused` (`#[non_exhaustive]`) is `NotPermitted`
  (the request was let in for less than the write needs), `Board` (the
  board's own refusal, unchanged: a stale revision, a read-only or leased
  board, an outline the board sketch owns, a command that fails) or
  `Refused` (any other refusal; its text names the path). A refused write
  changes nothing and adds no undo step; a refused save writes no file.
- **Boards only take engine commands.** A command that replaces the whole
  board (`ReplaceBoard`) is refused: it skips the engine's own checks. A
  schematic sheet does not take engine commands from an extension in this
  version: its edits are a different command set (`signex_engine::Command`)
  with its own checks, so they are left to a later version.
- **Opening refuses**, naming the path: a path that is not absolute, a path
  whose extension does not match the content (`.snxsym`, `.snxfpt`),
  content with no symbol or footprint, a file or folder already at the path,
  a path another open or listed document holds, and the stock library.
- **Revisions of a library document.** The revision of a symbol or footprint
  document comes in the replies (`DocumentOpened`,
  `DocumentContentReplaced`); `DocumentReader` reports it for sheets and
  boards only.
- **Only the extension's own documents.** A replace or a save names a
  document the same extension opened from content; any other path, and a
  document another extension opened, is refused. When the document's last
  tab closes the extension no longer owns it, even when its unsaved draft
  stays in the background: what opens at the path later is not the
  extension's. The same holds when the person moves the document (a rename
  or a Save As): what opens at either path afterwards is not the
  extension's.
- **The first save looks first.** A document no save of the extension has
  written yet is saved only while nothing is at its path, so the write
  never merges into a file that appeared since the open. A save while
  another save of the same document is running is refused. A document the
  person saved first with their own Save is refused too (the file at its
  path is the person's); this version does not tell the two apart.

### Who asked {#requester}

`ExtensionMsg::requester()` says who started the request a message belongs
to: `Requester::Person`, or `Requester::CommandClient { admitted }` for a
request on the local socket or a headless run, where `admitted` is the
`PermissionClass` its command was let in for (`Read`, `Edit` or
`DiskWrite`, from the command's catalog row, as the permission mode or the
person's answer let it in).

- A message an extension makes carries the person. The host stamps the
  requester on every `Message::Extension` an `update` returns, and on every
  extension message inside another message that runs it (a dock message,
  also one scoped to a window, and a row menu pick), at once or from a
  deferred task, so a request the extension
  passes to itself, through any number of its own messages, keeps the
  original requester. A stamp is never looser than what the message
  carried.
- A write needs `Edit` (a board step, an open, a replace) or `DiskWrite` (a
  save). A command client's request let in for less is refused with
  `WriteRefused::NotPermitted`; it never asks the person a second time.
- An extension command's message carries the requester of the run that
  dispatched it. A message that arrives while a command client's request
  runs and carries the person is that client's, for reads.

### Adding a part to a library {#adding-a-part}

`add_library_part(owner, NewPartRequest)` adds a new part to an open,
writable project library as one library write (#4126): a symbol file, a
footprint file and the row that binds both. The request names the library
by its `.snxlib` file (`library`), an existing `table`, the new row's
`part_number`, its `class` (empty is `generic`) and `description`, and the
two files: `symbol`, a `SymbolFile` holding exactly one symbol, and
`footprint`, a `FootprintFile` holding exactly one footprint. The reply,
`LibraryPartAdded`, comes once the write has finished, with the library,
the part number and either a `NewPart` (the table, the new row's `RowId`,
its part number, the two files written and the row's revision) or the
refusal.

- **One write.** The write takes the library's write queue, after every
  earlier write of that library, as the Library Browser's own row writes do.
  The adapter writes the symbol file at `symbols/<symbol uuid>.snxsym` and
  the footprint file at `footprints/<footprint uuid>.snxfpt` under the
  library's write lock, inside the row write, and one commit takes the
  row and both files. The new row is a draft bound to the part's symbol and
  footprint, at their versions. As for every library save, the files on disk
  are the write: when the commit fails after the `.snxlib` is written, the
  part has still landed and its three files stay listed as uncommitted
  changes until a later commit takes them. Once the part has landed, a
  revision that cannot be read back gives a `NewPart` whose `revision` is
  `None`, never a refusal.
- **Capability.** The write needs `library-write`, which is
  `PermissionClass::DiskWrite`. A command client's request let in for less
  is refused with `WriteRefused::NotPermitted`; the reply carries the
  original requester, as every reply does.
- **Refusals**, each a `WriteRefused::Refused` whose text names the
  `.snxlib` file and the reason: a library that is not open, the stock
  library, a read-only library, an empty part number, a part number a row of
  the library already holds, a table the library does not have, a symbol or
  footprint file that does not hold exactly one, a library that keeps no
  files (a library on a server), a library a document lease hook holds (its
  reason, as for an edit), and, from the write itself, a symbol the
  library already holds, a symbol an unreadable symbol file may hold (the
  same check a symbol save makes) or a file already at either path.
- **No half part.** A refused write changes nothing on disk. A write that
  fails part way (a file, the `.snxlib`) removes every file and folder it
  made before it answers, while it still holds the library's write lock
  when the failure comes before the `.snxlib` is encoded; the reply names
  any file it could not remove.

## Revealing objects {#revealing-objects}

```rust
// in update:
Task::done(reveal_objects(&owner, sheet_id, vec![part, wire]))
```

An extension moves the view to objects of a sheet or a board (#3896).
`reveal_objects(owner, document, objects)` makes the ask: `document` is the
`DocumentId` `DocumentReader` reads it by, `objects` the ids of its objects
(a sheet object, or any object a board can select, as for canvas marks).
The host focuses the document's tab, or opens the document when an open
project only lists it, and frames its canvas so every object is in view.
The framing is Jump to's: a box 2 mm larger than the objects on every
side and at least 16 mm on a side, centred on them, so one sheet object
is framed exactly as Jump to frames it (a 16 mm square on the point Jump
to centres on). Several sheet objects count with their outlines, as the
selection draws them, so a part's body is not cut off at the edge; a
sheet object with no single point (a sheet symbol, bus entry, drawing or
harness part) counts with its outline also when it is the only one. On a
board an item counts with its outline, as its mark draws it. The
selection is not changed. The owner's `update` receives one
`ObjectsRevealed`, naming the document and the objects, with `Ok(())` or
the refusal.

- **Gone objects.** Every object is looked up before anything moves. When
  the document does not hold one of them (any more), the reply is
  `RevealRefused::Gone` with those ids in the order the request named them,
  and the view stays where it was, also for the objects that are still
  there.
- **Refusals.** `RevealRefused` (`#[non_exhaustive]`) is also
  `UnknownDocument` (no open or listed document has the id), `NotACanvas`
  (a symbol, footprint, project, component row or block diagram),
  `NoObjects` (an empty list) and `NotShown` (the document cannot be shown
  in the main window now, for example while a window shows another sheet,
  or an open it started did not finish in time, or the objects have no
  extent to frame; its text says why).
- **A document that is not open** is opened through the normal open path,
  and the objects are looked up once it shows. When the read is not done
  by then (another route was already opening the file), the reply is
  `NotShown`; ask again once the document shows. A sheet or a board whose
  tab was closed with unsaved edits gets its tab back with those edits,
  and is revealed.
- **Any requester.** A reveal only moves the view, so it needs no
  permission class: a command client's request let in for reads may reveal.

## Extension points

`register` fills one `ExtensionPoints` per extension, kept apart from every
other extension's. Each point is a field with a file of its own under
`crates/signex-app/src/extension/points/`.

| Point | Field | Boundary (ADR-0006) | Status in version 1 |
|---|---|---|---|
| Catalog commands | `commands: CatalogCommands` | Seen by the application core: names no iced type | open, see "Catalog commands" |
| Dock panels | `panels: Panels` | GUI adapter, outside `app/core/` | open |
| Menu bar and Active Bar rows | `menu_rows: MenuRows` | GUI adapter, outside `app/core/` | open |
| Start-screen sections | `start_screen: StartScreenSections` | GUI adapter, outside `app/core/` | open |
| Preferences | `preferences: Preferences` | GUI adapter, outside `app/core/` | open |
| Message files | `messages: Messages` | GUI adapter, outside `app/core/` | open, see "Messages an extension ships" |
| Canvas marks | `canvas_marks: CanvasMarks` | GUI adapter, outside `app/core/` | open, see "Canvas marks" |
| Canvas overlays | `canvas_overlays: CanvasOverlays` | GUI adapter, outside `app/core/` | open, see "Canvas overlays" |
| Canvas legend | `canvas_legend: CanvasLegends` | GUI adapter, outside `app/core/` | open, see "Canvas legend" |
| Full-window surfaces | `full_window: FullWindowSurfaces` | GUI adapter, outside `app/core/` | open, see "Full-window surfaces" |
| Title bar items | `title_bar: TitleBarItems` | GUI adapter, outside `app/core/` | open, see "Title bar item" |
| New Project steps | `new_project: NewProjectSteps` | GUI adapter, outside `app/core/` | open, see "New Project steps and Project Options sections" |
| Project Options sections | `project_options: ProjectOptionsSections` | GUI adapter, outside `app/core/` | open, see "New Project steps and Project Options sections" |

A new point gets a file of its own with its entry type and its `add` method,
and a line under "Changes by version". The rules each point follows are set
in #2495:

- **Catalog commands.** A command has a core handler or is GUI-only, as the
  core's rules say for every command. Open; see "Catalog commands" below.
- **Dock panels.** A panel has a stable layout key, a title id, a home dock
  region and its view and update hooks. A saved layout that names a panel key
  no installed extension registered keeps that key (`docs/DECISIONS.md`,
  2026-11-25).
- **Menu and Active Bar rows.** A row runs a command by id through the same
  path as a built-in row, so one command keeps one behaviour on every
  surface. Built-in rows keep their order.
- **Start-screen sections.** Two named slots on Home, at its top and at its
  end; with no extension installed, or each section hidden, the Start screen
  renders nothing there.
- **Canvas marks.** Marks are view state only: the host keeps them, the
  canvas draws them, no document, history or file ever holds them.
- **Canvas overlays.** The same for free geometry: view state the host keeps
  and the canvas draws, never in a document, history or file.
- **Canvas legend.** One small legend per extension in a canvas's
  bottom-left corner: view state too, anchored to the screen (#4150).

Text an extension shows goes through the `.ftl` catalogs like the rest of the
application, its own messages included (see "Messages an extension ships");
sizes come from the theme and the font size, never fixed pixels.

Every `add` checks the id against the owner's `ext.<name>.` prefix and the
id rule (see "Ids") and refuses one added twice. Every point refuses with one
type, `RegisterError`. A refusal is also recorded, and install then refuses
the whole set with `InstallError::Refused`, naming the extension and the
first refusal, so a binary never runs with half an extension.

### Views: panels and sections

A panel and a Start-screen section are drawn by an `ExtensionView`, an object
that is the surface's state:

| Method | Called | Default |
|---|---|---|
| `view(&self, cx: ViewContext) -> Element<ExtensionMsg>` | While the surface is on screen. Pure: no IO, no mutation. | none, required |
| `update(&mut self, message: ExtensionMsg) -> Task<Message>` | For each message addressed to the surface's key. | does nothing |
| `is_hidden(&self, cx: ViewContext) -> bool` | A Start-screen section only, each time the Start screen is drawn (#3890). Pure, like `view`. | `false`, shown |
| `escape(&self, cx: ViewContext) -> Option<ExtensionMsg>` | On Esc, and only for a full-window surface on screen or a shown dock panel; a Start-screen section is never asked (#4039; see "Esc in a surface"). Pure, like `view`. | `None`, the Esc goes on |
| `file_dropped(&self, cx: ViewContext, path: &Path) -> Option<ExtensionMsg>` | For each file dropped on a window, and only for the view in front: a full-window surface on screen, else a shown dock panel (see "Files dropped on a surface"). Pure, like `view`. | `None`, the Gerber Viewer gets the file |
| `key_pressed(&self, cx: ViewContext, press: &KeyPress) -> Option<ExtensionMsg>` | For a key press nothing else took, and only for the view that has the keyboard: a full-window surface on screen, a shown dock panel under the pointer, or a panel in its own window (#4151; see "Keys in a view"). Pure, like `view`. | `None`, the key goes on to the keymap |

`ViewContext` carries the theme tokens and the language the window draws in,
and the active context (`cx.context`, see "The active context"). It also
carries the editor's text scale, `cx.text_scale()` (#4084): the text sizes
(`type_scale`), spacing steps (`spacing`) and chrome lengths (`chrome_px`)
the app's own views draw with at the Text size preference, the Preferences
draft while the dialog previews one. A view sizes its text and gaps from it
rather than from `TypeScale::DEFAULT`, so it follows the preference. The
type is `extension::styles::TextScale`. A panel, a full-window surface, a
Project Options section, a New Project step and a title bar item read the
live scale; a Start-screen section reads the default size for now. A title
bar item's control box and frame stay fixed in pixels (see "Control width"
and "Round"); only what the item draws inside them follows the scale. The
approval card parts (`approval_card`, `approval_card_body`,
`approval_answer_row`, `headed_card`) take their body text size from the
caller: pass `cx.text_scale().type_scale.body` so they follow the
preference. A message the
view sends is made with `ExtensionMsg::for_view(owner, key, payload)`; the
update loop hands it to that surface's `update`. A key the extension did not
register sends it to the extension's own `update`. A panel and a section of
one extension share one key space.

In a panel, a full-window surface, a Start-screen section, a title bar item
and its popover, `ViewContext` also says what of the extensions' chrome is
on screen (#4039), as read after the last update. `cx.panel_shown(key)` is
whether the panel `key`, one of the extension's own, is on screen: in a
window of its own, floating, or the front tab of an expanded dock region
while no full-window surface takes the docks' place. It is `false` for a
panel docked behind another tab, in a collapsed region or not open, and for
any other extension's panel, shown or not: a view learns nothing of another
extension's panels. `cx.surface` is the key of the full-window surface on
screen, any extension's, or `None`. A New Project step and a Project
Options section both read as nothing shown.

A title bar item and its popover also read `cx.page`, the page the main
window shows (#4039), as read after the last update: `Page::Home` while the
Start screen is up, on any of its pages (no project is active and no tab is
open), and `Page::Editor` otherwise, a document or page tab or the active
project's hint while it has no tab open: no tab is not Home. A tab undocked
into a window of its own stays main's active tab while no docked tab is
left, and main goes on showing it, so the page reads `Page::Editor` then
too. `cx.page` names the page under any full-window surface: a surface
entered from the Start screen leaves it `Page::Home`; read `cx.surface` to
know a surface covers the page. Every other view, a panel, a full-window
surface, a Start-screen section, a New Project step and a Project Options
section, reads the default, `Page::Editor`. `Page` is `#[non_exhaustive]`:
match it with a `_` arm.

Every hook of a title bar item (`control`, `popover`, `text`, `is_hidden`,
`is_on`) also reads `cx.item_open`: `true` while that item's popover is
open, so the control can draw its own open look (a ring around an avatar,
say); the popover, drawn only while open, reads `true`. Every other view
reads `false`. The title bar still draws its own hover fill behind an open
square, as before; a round item gets its open ring from the title bar
(see "Round" below).

Only the host makes a `ViewContext`. A test that draws a view hook itself
(a whole panel page, say, in an `iced_test::Simulator`) makes one with
`ViewContext::for_tests(&tokens, &i18n)` under the `__internal_tests`
feature (#3945): an empty active context, no New Project draft, no open
documents, and agent connections off and not listening. Like
`RequestSurface::window_for_tests`, it is for tests, not part of the
extension contract. `crates/signex-app/tests/extension_view_context.rs`
draws a page this way.

#### Esc in a surface {#surface-escape}

`ExtensionView::escape` lets a surface close something of its own on Esc,
an open menu or a picker, before the host acts on the key (#4039). The host
asks it once per press, and at most one surface answers. In the main window
Esc goes, in this order:

1. The host's own popups: a title bar item's popover, a dialog, a menu, as
   before.
2. The full-window surface on screen, if any: `Some(message)` sends that
   message instead of leaving the surface; `None` goes on.
3. With a surface on screen, the leave. With none, first the host's panel
   menus and the editor's own dialogs, cards, menus and edit boxes: a
   footprint's Import DXF card, Align…, right-click menu, Active Bar
   dropdown, Guides + menu, sketch constraint menu and value edit, and
   parameters table (its import card, delete question, rename box and row
   menu, then the table); the same on a board in sketch mode, with its
   Import DXF card and discard question; a symbol's Move Selection By and
   right-click menu. While a footprint's placement is paused with no
   right-click menu open, only the Import DXF card and Align… close here
   (the Active Bar dropdown also leaves the editor tool, as before); Esc resumes the
   placement in step 4, as before. Then the extension panels on screen (see
   `cx.panel_shown`), in install order and then in the order each
   extension added them: the first `Some(message)` takes the Esc, so the
   editor's tool and the canvas tool are left as they are. Only the panels
   the main window shows are asked: docked in front of an expanded region,
   or floating. A panel not on screen, docked behind another tab, in a
   collapsed region or under a full-window surface, is not asked, nor is a
   panel in a window of its own.
4. The editor's tool, then the canvas tool reset.

An Esc typed in a panel's own window, once that window's own menus have
closed, asks that panel alone, if it is an extension's; nothing else is
asked there.

The message is routed as one the view sent: make it with
`ExtensionMsg::for_view(owner, key, payload)` to reach the surface's own
`update`. A task that `update` returns passes the same guard as any other
(see "What `update` may not send"). Return `None` while nothing of the
surface's own is open, or the Esc never leaves the surface and never resets
the tool. A Start-screen section is not asked. A full-window surface that
only resets its state when it is left reads `FullWindowSurfaceLeft` in its
`update` (see "Full-window surfaces") and returns `None` from `escape`.

#### Files dropped on a surface {#surface-file-drop}

`ExtensionView::file_dropped` lets a surface take a file dragged onto the
window. Until a view answers, every dropped file goes to the Gerber Viewer.
The host asks once per dropped file, and at most one view answers, the same
views in the same order as an Esc (see "Esc in a surface"):

1. In the main window, the full-window surface on screen, if any.
2. With none, the extension panels the main window shows, in install order
   and then in the order each extension added them. A panel not on screen,
   docked behind another tab, in a collapsed region or under a full-window
   surface is not asked.
3. A file dropped on a panel's own window asks that panel alone. A file
   dropped on any other window of its own (an undocked tab, a detached
   dialog, a Component Preview, a host panel) asks no view.

`Some(message)` takes the file: it is routed as a message the view sent
(make it with `ExtensionMsg::for_view(owner, key, payload)`, carrying the
path if the view needs it) and the Gerber Viewer does not see the file.
`None`, the default, leaves it to the Gerber Viewer, so a view that does not
implement the method changes nothing. A drop carries no pointer position in
iced 0.14, so a view cannot tell where on the window the file landed: it
takes the file for the whole window or not at all. The hover that comes
before a drop is not forwarded; the Gerber Viewer keeps counting it.

#### Keys in a view {#surface-keys}

`ExtensionView::key_pressed` lets the view that has the keyboard act on a
key, F2 to rename its open row for example (#4151). The host asks once per
key press, and only one view has the keyboard:

1. In the main window, the full-window surface on screen, if any.
2. With none, the extension panel whose body the pointer is over, while
   the main window shows it (docked in front of an expanded region, or
   floating). The panel's header and tab are not its body; the whole area
   between them is, below a short scrolled content too. A panel hidden,
   closed or covered by a full-window surface loses the keyboard until the
   pointer enters its body again.
3. A key typed in a panel's own window asks that panel. A key typed in any
   other window of its own (an undocked tab, a detached dialog, a Component
   Preview) asks no view.

Only a key nothing else took is asked, after the host's own keys and
before the keymap: a focused text field keeps the keys it captures, as
before; Esc goes to `escape` (see "Esc in a surface"); F1, Ctrl/Alt+1-8,
the keys of an open dialog, menu or picker and the host panels' own keys
(the Modules panel's F2, the Components table's arrows) come first. In the
main window no view is asked while a dialog, card or menu is open over it.
A bare modifier is never asked, nor the key that finishes a pending
multi-key shortcut. `KeyPress` carries the key with the layout applied,
the modifiers held and whether the press is a key repeat. It is
`#[non_exhaustive]`, so it can grow: an extension's own test builds one
with `KeyPress::new(key, modifiers).with_repeat(repeat)`.

`Some(message)` uses the key: it is routed as a message the view sent
(make it with `ExtensionMsg::for_view(owner, key, payload)`) and the keymap
does not see the key. `None`, the default, leaves it to the keymap, so a
view that does not implement the method changes nothing. A Start-screen
section, a title bar item and a Project Options section are not asked.

#### The text pointer {#surface-text-pointer}

An extension's text boxes get the app's text pointer with nothing to do
(#4194). On Windows, when the person has no text pointer of their own, the
host shows its own outlined I-beam over every widget in any window that asks
for `mouse::Interaction::Text` (`text_input`, `text_editor`, a combo box), in
a dropdown or menu the view opens too. A view does not set the pointer itself
for a text box; a view that asks for another pointer keeps it, except in a
nested or overlapping sibling overlay over a text box (a known limit:
`docs/RENDERING_RULES.md`, "Text pointer").

### Dock panels

```rust
let notes = points.panels.add("ext.sample.notes", title_id, PanelPosition::Right, NotesView::default())?;
```

`add` returns the panel's `ExtensionPanelKind`: its layout key, its title
(a catalog `MessageId`) and its home region. The dock holds it as
`PanelKind::Extension(kind)`, so a docked, floating or detached extension
panel behaves like a built-in one: tabs, collapse, close, drag and the
layout's change detection. `ExtensionPanelKind::open_message` is the message
that opens it, docked in its home region when it is not open yet; an
extension returns it from `update` as `Task::done(kind.open_message())`.
`ExtensionPanelKind::close_message` hides it wherever it is (#4039): closed
in the dock whether it is the front tab or behind another one, docked or
floating, and nothing when it is not open. A panel in a window of its own
has that window closed and is not docked again, so it is hidden there too.
`ExtensionPanelKind::toggle_message` toggles it as a panel shortcut does
(#4039): it opens the panel when it is not open, closes it when it is open
and in front, and brings it to the front when it is open behind another tab.
It is for the extension's own panels only: the host drops a toggle of
another extension's panel from an extension's `Task`, with a warning in the
log, as it drops the messages of "What `update` may not send".

**The panel's body (#4039).** By default (`PanelBodyMode::Scrolled`) the
host puts the body in the panel's scroller: it gets an unbounded height and
rows below the fold are reachable. A panel that pins rows to its bottom (an
input line, a status row) takes the body over with `PanelBodyMode::Fill`:

```rust
let chat = points.panels.add("ext.sample.chat", title_id, PanelPosition::Right, ChatView::default())?;
let chat = chat.with_body(PanelBodyMode::Fill);
points.panels.set(chat)?;
```

With `Fill` the body gets exactly the panel's height and is clipped to it,
docked, floating and in its own window alike. The host scrolls nothing: the
body must scroll its own rows (a `scrollable` with `Length::Fill` above the
pinned rows), or rows past the panel's height are cut off.
`ExtensionPanelKind::with_body` is the one way to choose the mode, and
`Panels::set` registers it. `set` changes a kind's options only: a key that
was not added, or a title or home other than the added ones, is refused with
`RegisterError::NotRegistered` naming the key (`NotOwned` outside the
extension's prefix), so `set` never moves or renames a panel. Like `add`,
it is reachable only from `Extension::register`, through the points the
host hands it. The body mode is not part of the panel's identity: two
copies of a kind with one key are the same panel, and the dock reads the
mode from the registered kind, so a copy kept from before `set` opens the
same panel with the registered mode, and a saved layout restores it at its
place.

**The panel's header (`PanelChrome`).** By default (`PanelChrome::Host`) the
host draws the panel's title bar: its name, its actions and the controls of
the place it is in. A panel that draws its own header in its body (a title
with a status, a mode switch) registers `PanelChrome::OwnHeader`:

```rust
let chat = points.panels.add("ext.sample.chat", title_id, PanelPosition::Right, ChatView::default())?;
points.panels.set(chat.with_chrome(PanelChrome::OwnHeader))?;
```

Such a panel implements `ExtensionView::view_with_header`, which returns its
header and its body:

```rust
fn view_with_header<'a>(&'a self, cx: ViewContext<'a>)
    -> (Option<PanelHeader<'a>>, Element<'a, ExtensionMsg>)
{
    let content = row![title, kit::icon_button(cx.tokens, glyph, Some(msg))];
    (Some(cx.own_header(content.into())), self.body(cx))
}
```

`PanelHeader` can only be made by `ViewContext::own_header(content)`: the
extension supplies the content of the row (a title, icon buttons from the
kit) and nothing else. The host lays the row out, so there is one row and no
host title bar: the content fills it, and the host's controls end it,
collapse and close when docked, close when floating, Dock back and close in
a panel window with no OS frame (a window the OS decorates has none to add).
A floating card and a panel window move by that row: a press on its empty
area starts the drag, and the content's own buttons keep their presses. A
panel with its own header therefore cannot lose its close or its drag; there
is nothing to leave out. The controls are the kit's own icon buttons
(`kit::icon_button`: 24 px squares) and follow the content at the kit's icon
gap (`kit::metrics::ICON_BUTTON_GAP`: none, as the buttons of a title bar sit
edge to edge), so a content that ends in icon buttons reads as one set with
them; the content carries no trailing padding.

`view_with_header` is called for a panel registered with `OwnHeader` only;
`view` is still what draws every other panel and is required by the trait
(`view_with_header`'s default returns no header and `view`'s body). A panel
that returns `None` gets the host's normal title bar. Use `OwnHeader` with
`PanelBodyMode::Fill` when the header should stay put: the header is not in
the body, so it does not scroll in either mode.

A collapsed panel is a tab on the rail, which never had a title bar; the
tab is named by the catalog title the panel was added with, as for every
panel. The tab strip of the dock is unchanged. `with_chrome` and `set`
work like `with_body`; the chrome is not part of the panel's identity, and
the dock reads it from the registered kind. `PanelChrome` is
`#[non_exhaustive]`.

**The tab strip of a lone panel (`PanelTabStrip`, #4151).** By default
(`PanelTabStrip::Always`) the dock draws the tab strip under a region
whatever it holds. A panel that fills its region by itself registers
`PanelTabStrip::HiddenWhenAlone`:

```rust
let chat = points.panels.add("ext.sample.chat", title_id, PanelPosition::Right, ChatView::default())?;
points.panels.set(chat.with_tab_strip(PanelTabStrip::HiddenWhenAlone))?;
```

While it is the only panel docked in its region, the region draws no tab
strip, and the body takes the strip's height. As soon as a second panel
joins the region the strip is drawn again, with both tabs, and it goes
again once the panel is alone. The title bar (or the panel's own header)
keeps its collapse and close. While alone the panel has no tab, so it is
not dragged out by its tab nor offered the tab's right-click menu. A
collapsed region keeps its rail, and a floating card and a panel window
have no strip to hide. Every other panel's region, and the default, draw
the strip as before. `with_tab_strip` and `set` work like `with_body`; the
option is not part of the panel's identity, and the dock reads it from the
registered kind.
`PanelTabStrip` is `#[non_exhaustive]`.

**The side dock's opening width (#4152).** A panel that reads best wider
than the side dock's default (a conversation, say) asks for a width in
body text sizes:

```rust
let chat = points.panels.add("ext.sample.chat", title_id, PanelPosition::Right, ChatView::default())?;
points.panels.set(chat.with_preferred_width_em(40.0))?;
```

The width is the number times the body text size the window draws with,
so at the default 12 px text size `40.0` is 480 px, and it follows the
Text size preference (and its preview). The dock opens the side at it
only while the side has no width of the person's own: the side's width is
still the fresh-layout default (left 240 px, right 320 px), on a first
run, in a saved layout that never moved it, and after Window ▸ Layouts ▸
Reset or applying a built-in layout as shipped, which store the default.
Once the person drags the side, or a layout stored another width, that
width wins. A drag to any width, the default included, is the person's
own for the rest of the session; restoring a workspace snapshot, leaving
a full-window surface included, brings that back as it was when the
snapshot was taken. Panels sharing a side that ask different
widths open it at the widest; a side with no such panel keeps its
default, so Properties alone keeps 320 px, and closing, floating or
detaching the last panel that asks a width returns the side to its
default. The asked width is never stored: the saved layout keeps the
default, and a layout saved before this loads and writes back unchanged.
The window still fits the side to its size, as for any width. A width that
is not a positive number is ignored. `with_preferred_width_em` and `set`
work like `with_body`; the width is not part of the panel's identity, and
the dock reads it from the registered kind.

Every installed extension's panels are listed in the status bar's panel
list, in an Extensions group after the built-in groups, and in the View menu,
in a View ▸ Extensions submenu after the built-in panel rows, each row
checked while its panel is open (`docs/DECISIONS.md`, 2026-11-25). The
command palette offers "Open Panel: <title>" for them too. With no extension
installed neither group is shown, so the Community list and menu are the
built-in ones, row for row.

A saved layout (`prefs.json` and the workspace layouts) stores the panel
under its key. A key in some extension's namespace that no installed
extension registered is kept at its place among the region's entries and
written back unchanged, so a layout saved by a binary with more extensions
survives a run without them (`docs/DECISIONS.md`, 2026-11-25). Once the
extension is installed, the key loads as its panel at that place. A key
outside the `ext.` namespace that names no panel is still dropped, as before.

### Menu bar and Active Bar rows

```rust
points.menu_rows.add_menu_row(MenuRoot::Tools, label_id, "ext.sample.say_hello")?;
points.menu_rows.add_active_bar_row(PcbBarGroup::Route, label_id, "ext.sample.say_hello")?;
```

A menu row goes at the end of its root menu, after every built-in row and
below one separator; an Active Bar row goes at the end of a PCB Active Bar
tool group's dropdown, below one separator. The command must be the
extension's own (`ext.<name>.<snake_case>`, which `AppCommandId` accepts),
and one it added with `CatalogCommands::add`, before or after the row:
install refuses a row whose command was never added
(`RegisterError::NotRegistered`).
A click sends `MenuMessage::Command` (an Active Bar row: the group's
`CommandPicked`), the message a built-in row sends, so the command runs
through `dispatch_command`, the Command Log records it, the row greys by the
same gate, and its shortcut text comes from the active keymap. With no row
added, every menu and dropdown is the built-in one.

### Start-screen sections

```rust
points.start_screen.add("ext.sample.welcome", heading_id, StartScreenSlot::HomeEnd, WelcomeView)?;
```

The slot `StartScreenSlot::HomeEnd` is on the Home page below the reference
design and the project lists. Each section is drawn under its heading, in
install order. With no section added the slot adds nothing to the page.

#### Hidden sections and the top of Home (#3890)

```rust
points.start_screen.add("ext.sample.notice", label_id, StartScreenSlot::HomeTop, NoticeRow)?;
```

A section with nothing to show reports itself hidden: its `is_hidden`
returns `true` (see "Views: panels and sections"). A hidden section draws
nothing, neither its heading nor its body nor the spacing around them, so a
slot whose sections are all hidden leaves the page as it is with no
extension. The answer is asked each time the Start screen is drawn, so a
section shows again once its own state says so; its key still receives its
messages while it is hidden.

`StartScreenSlot::HomeTop` is at the top of Home, above the hero, for a short
row an extension wants seen first. It takes one row per extension: a second
`add` to it is refused with `RegisterError::SlotTaken`, naming the first row.
The row is drawn without its heading (the `title` still names it), one row
per extension in install order. With no row added, or each one hidden, the
slot adds nothing to the page.

### Title bar item

```rust
points.title_bar.add("ext.sample.status", label_id, StatusItem::default())?;
```

`add` adds an extension's first title bar item (a second `add` is refused
with `RegisterError::SlotTaken`). The items sit on the right of the title
bar, after the theme toggle and before the window controls, in install order.
Each item is a `TitleBarView`: `control` draws the inside of a fixed square the
title bar owns (an icon, a short text, a badge), clipped to it so it never
draws over the built-in chrome; a press on the square opens the item's
`popover` below it, and a press outside the popover, Esc or a second press
closes it. The control's own presses are not delivered; the popover's
controls send `ExtensionMsg::for_view(owner, key, payload)`, which reaches
the item's `update`. The label is the square's tooltip. The search field and
button make room for the items as they do for the window controls, so the
title bar holds at narrow widths. With no item added the title bar is the
built-in one (`docs/DECISIONS.md`, 2026-11-26).

The key shares the key space of panels and Start-screen sections.

#### More than one item {#title-bar-items}

```rust
points.title_bar.add("ext.sample.mode", mode_label, ModeItem::default())?;
points.title_bar.add_next("ext.sample.action", action_label, ActionItem::default())?;
```

An extension that needs more than one item, for example a mode indicator and
an action, adds the first with `add` and each further one with
`TitleBarItems::add_next` (#3892). Its items are drawn left to right in the
order it added them, after the items of the extensions installed before it.
Every item follows the rules above: its own fixed square, its own popover and
`update`, a key under the owner's prefix that no other item, panel, section,
mark layer or full-window surface of the extension uses. `add` after any
item is refused with `RegisterError::SlotTaken`, as before. An extension with
one item, added with `add`, behaves as it did. `TitleBarItems::keys` lists
the keys in order; `TitleBarItems::key` is the first.

#### Items sized to their content, and split items {#title-bar-item-shapes}

```rust
use signex_app::extension::TitleBarItemShape;

let mode = TitleBarItemShape::SQUARE.with_text(mode_text);
points.title_bar.add_shaped("ext.sample.mode", mode_label, mode, ModeItem::default())?;
let run = TitleBarItemShape::SQUARE.with_text(run_text).split();
points.title_bar.add_next_shaped("ext.sample.run", run_label, run, RunItem::default())?;
```

`add_shaped` and `add_next_shaped` add an item as `add` and `add_next` do,
with the same refusals, drawn in a `TitleBarItemShape` (#4039).
`TitleBarItemShape::SQUARE` is the fixed square `add` and `add_next` give,
so those two behave as before.

- **Sized to its content.** `with_text(id)` draws the control in its square,
  then the catalog message `id` at the body size in the title bar's ink; the
  item is as wide as both. The label stays the tooltip.
- **Split.** `split()` adds a menu arrow right of the item's body. A press on
  the body sends `TitleBarBodyPressed` to the item's `update` (with the
  item's key as the message's view key) and leaves the popover as it is; a
  press on the arrow opens the popover, and the arrow, a press outside or Esc
  closes it, as for a square. An item that is not split opens its popover
  on a press anywhere on it.
- **The arrow's label.** `with_menu_label(id)` gives a split item's arrow a
  label of its own (a catalog message): the arrow's tooltip, and the name
  the host keeps for it (`menu_label`), for example "Run checks options"
  beside a body labelled "Run checks". Without one the arrow takes the
  item's label, as before; the body always does. The title bar has no
  accessibility tree yet, so the tooltip is where the name shows.
  `TitleBarItemShape::menu_label` reads it back.
- **Press-only.** `press_only()` makes the whole item one press: a press
  anywhere on it sends `TitleBarBodyPressed` to the item's `update`, as a
  split item's body press does. It has no arrow and its popover never
  opens, so `popover` is not drawn. With `with_text` it is sized to its
  content like any other; without, it is the square. `split()` and
  `press_only()` exclude each other: the last one called wins.
  `TitleBarItemShape::is_press_only` reads it back.
- **A minimum text.** `with_min_text(id)` names the text whose width sets
  the item's minimum width: an item shown with its text is as wide as the
  wider of the text it shows now (see `TitleBarView::text`) and the catalog
  message `id`, measured the same way. Pass a message without arguments: it
  is measured with none. Give it the longest of the
  texts the item swaps between, so a swap does not move the search field or
  the other items. It changes only the width: the text drawn is the item's
  own. An item without `with_text` ignores it, and so does an item dropped
  back to its square in a narrow window: the square is its fixed width. The
  width budget below counts the wider width, so such an item drops its text
  at the width its widest text would. `TitleBarItemShape::min_text` reads
  it back.
- **Control width.** `with_control_width(px)` makes the control `px`
  logical pixels wide in every shape; the width budget counts it. A bare
  control, drawn alone (also one dropped back from its text), stays as
  high as it is wide; the control of a framed or split item keeps the
  frame's 24 px height. `px` is clamped to 16 ..= 34
  (`TitleBarItemShape::MIN_CONTROL_WIDTH`, `MAX_CONTROL_WIDTH`): the
  38 px title bar less room for a 2 px ring above and below. Without it
  the control is the theme toggle's 28 px wide at the text-field height,
  as before. `TitleBarItemShape::control_width` reads it back, clamped.
  These lengths are fixed pixels and do not follow the editor's text
  scale: size what the control draws from `cx.text_scale()` so it still
  fits the box at the largest Text size.
- **Round.** `round()` draws a bare control round: its hover fill, and
  its fill while the popover is open, is a circle as wide as the control
  (28 px by default, or the `with_control_width` width), and the control
  is as high as it is wide. While the popover is open the title bar adds
  a 2 px ring in the theme's selected colour (`selected`) just outside
  that circle. The ring is drawn over the gap around the item and takes
  no width, so the item stays its control width and its neighbours do
  not move. A framed or split item keeps its frame. Without it the
  control is the rounded square it always was, with no ring.
  `TitleBarItemShape::is_round` reads it back.
- **Popover without padding.** `without_popover_padding()` drops the
  popover card's own padding, so the popover's content sits against the
  card's edge and gives its own padding (a full-width strip, say). The
  card then clips the content to its bounds. The clip is the card's
  rectangle, not its rounded corners: content drawn into a corner shows
  past the curve, so round or inset whatever reaches a corner. The card's
  corner radius is 10 px (the card radius) inside a 1 px border, so a
  strip at a corner matches it with a 9 px radius. Without it
  the card pads its content as before.
  `TitleBarItemShape::has_popover_padding` reads it back.
- **Menu popover.** `with_menu_popover()` is for a popover that is a list
  of menu rows (#4171): the card pads its content by 4 px on every side,
  the inset of a menu's rows, instead of the padding it gives other
  content, and does not clip. It is a third choice beside the padded card
  (the default) and `without_popover_padding()`; the later of the two
  calls wins. `TitleBarItemShape::is_menu_popover` reads it back.
- **Popover card.** Every item's popover card is a floating card, like the
  floating menus: the raised fill (`raised`, white in the light theme)
  inside a 1 px border, corner radius 10, the floating shadow. Its top
  edge is 34 px from the window's top, over the title bar's bottom 4 px.
- **Look.** An item drawn with its text, or split, is one framed control
  24 px tall, like a text field: the field fill inside a 1 px border of the
  field border colour, corner radius 6. A split item's body and arrow share
  that one fill and outline, with a 1 px line between them; each part shows
  its own hover and press inside it. With its text, the item is 8 px from
  its frame to a 14 px icon centred in the default control, 5 px from the
  icon to the text and 8 px after the text: the text's width plus 35. A
  control added with its own width gives up 1 px beside the text in the
  same way, but its cell beside the text is never narrower than the 14 px
  icon with 5 px either side: a control narrower than 28 px is as wide as
  the default one beside its text (the text's width plus 35), so its icon
  is never clipped. A split item's arrow is 23 px wide: the 1 px line, 4 px, a
  14 px chevron, 4 px. A square item, and an item dropped back to its
  square, has no frame or fill at rest; a square item keeps its 28 px
  square.
- **Narrow windows.** With items on the bar, the title bar runs out of room
  in this order: the search field leaves the window's centre and moves
  left; it shrinks from 400 px to 330 px; the items sized to their content
  drop their text, all of them together, and fall back to their squares (a
  split item keeps its arrow); the field shrinks further, never wider than
  330 px again; and below its minimum it becomes the search button. While
  the search is the field, an item shows its text while the room for the
  field beside it is at least 330 px. The search collapses on its own: its
  minimum is the field's measured content at the current text size (its
  whole placeholder, its key cap, padding, icon and gaps), and wherever
  the room is below that the search is its button, at whichever step the
  window is. Once the search is its button, the items are measured against
  the room left beside the button: they show their text wherever the
  button, its gap and the items with their text still clear the menu row,
  and drop it only below that. Each window width has one layout. At the
  default English text size the field's minimum is above 330 px, so the
  search becomes its button while the items still show
  their text, the "shrinks further" step does not happen, and the items
  keep their text beside the button until it no longer fits; at a 1024 px
  window with two such items and two squares the search is the button and
  the items keep their text. Where the minimum is below 330 px (a smaller
  text size), the items drop their text for the field first, and the text
  comes back beside the button once the field collapses. Once the search
  is its button it never comes back as a field on a narrower window, and
  the field never widens as the window narrows. The field never runs
  under the menu row or the window controls. On a 1400 px window and
  wider, two such items with a short text each keep their text and the
  search field. The items stay inside the strip down to a 480 px window.
- **Search field and button lengths.** At the default text size the
  field's icon sits 8 px inside its 1 px border and its key cap 4 px
  inside it at the other end, with 6 px between icon, input and key cap,
  and the key cap's text sits 5 px inside the cap's own 1 px border; the
  button it collapses to is 28 px wide, as tall as the field (26 px), faced
  like the field (its fill, border and corner radius) with the field's
  icon colour, 12 px left of the next control. Every length scales with
  the text size (the 1 px borders stay 1 px), and the field's minimum is
  the sum of the lengths it is drawn with, borders included.
- **Item budget and the menu row.** With items on the bar, the budget
  measures the menu row: the visible root titles in the current language,
  in the font and at the size they are drawn with, plus the mark, the
  edition label and the real paddings. It is measured once per language,
  edition label, UI font and interface scale and kept in the app state, not
  per frame. Without items, the title bar keeps the estimated menu row it
  has always been laid out by, pixel for pixel.

`TitleBarItems::shape(key)` returns an item's shape.

#### Text and visibility that follow the context {#title-bar-item-state}

These `TitleBarView` methods, each with a default, let an item change with
what its `ViewContext` reads (#4039). Each is pure, like `control`.

| Method | Called | Default |
|---|---|---|
| `text(&self, cx: ViewContext) -> Option<Localized>` | Each time the title bar is drawn and measured, for an item added with a text. | `None`: the text the item was added with |
| `is_hidden(&self, cx: ViewContext) -> bool` | After each update. | `false`, shown |
| `is_on(&self, cx: ViewContext) -> bool` | Each time the title bar is drawn. | `false`, off |
| `tooltip(&self, cx: ViewContext) -> Option<Localized>` | Each time the title bar is drawn. | `None`: the catalog label |

- **Text.** What `text` returns replaces the item's added text; the width
  budget measures it each time, so the item is as wide as the text it shows
  now. An item added without a text (`with_text`) is not asked. Word it
  through the catalogs (`t!(cx.i18n, id)` or `cx.i18n.message(id, args)`).
- **Hidden.** A hidden item takes no width in the title bar, so the search
  field and the other items close up; it draws nothing, takes no focus and
  gets no press: the host drops a press of its square, arrow or body and a
  command's `TitleBarItemInvoked` for it. An open popover of an item that
  becomes hidden closes. The host asks after each update, so an item hides
  or shows again at the next update after what it reads changes.
- **On.** An item that is on, for a mode that is on, is drawn in the
  theme's selected fill and ink (`selected`, `selected_ink`), the look of a
  selected chip or tab: the square, or the one frame of an item sized to
  its content or split, its text and arrow in the selected ink. A framed
  item that is on shows the selected fill alone, with no outline round it;
  a split item keeps the line between body and arrow (#4171). Off, the
  default, a square has no fill and a framed item the field fill. Hovered,
  pressed or with its popover open, a part of a framed item that is on
  takes the theme's hover for a selected fill (`selected_hover`) over the
  selected fill, so its ink stays legible; off, the plain hover colour.
  Where a theme's selected hover is the selected fill itself, an item that
  is on shows no hover, as a square item that is on.
- **Tooltip.** What `tooltip` returns is shown as the tooltip of the
  item's square or body instead of its catalog label, for a text known
  only at run time (a name, say); word it through the catalogs
  (`cx.i18n.message(id, args)`). The host only shows it as the tooltip:
  it never logs it and never puts it in Messages. A split item's arrow
  keeps its menu label, and the item's catalog label stays its name
  everywhere else; a menu row (in Help, say) keeps its own catalog label.

#### Split items and the keyboard {#title-bar-item-keys}

The title bar's items take no keyboard focus: Tab does not reach them. An
extension puts an item on the keyboard with its own catalog commands, which
the palette lists and a key can be bound to (see "Catalog commands"). A
handler that returns `TitleBarItemInvoked` presses an item of the extension:

```rust
static RUN_PRESS: CommandMetadata = CommandMetadata {
    id: "ext.sample.run",
    category: "sample",
    flags: CommandFlags::GUI_ONLY,
    ..CommandMetadata::DEFAULT
};
static RUN_MENU: CommandMetadata = CommandMetadata {
    id: "ext.sample.run_menu",
    category: "sample",
    flags: CommandFlags::GUI_ONLY,
    ..CommandMetadata::DEFAULT
};

points.commands.add(&RUN_PRESS, |_| Ok(TitleBarItemInvoked::body("ext.sample.run")))?;
points.commands.add(&RUN_MENU, |_| Ok(TitleBarItemInvoked::menu("ext.sample.run")))?;
```

- `TitleBarItemInvoked::body(key)` acts as a press on the item's body: a
  split or press-only item's `update` receives `TitleBarBodyPressed`,
  exactly as from the mouse; any other item opens or closes its popover.
- `TitleBarItemInvoked::menu(key)` opens the item's popover, or closes it
  when it is open. It does nothing for a press-only item, which has no
  popover.
- The host acts on the payload and does not hand it to the extension's
  `update`. A key the extension did not add as a title bar item is dropped,
  with a warning in the log. `TitleBarItemInvoked::{key, part}` and
  `TitleBarItemPart` (`Body`, `Menu`; `#[non_exhaustive]`) read it back.
- Name the commands after what the item does, with the item's label, for
  example "Run checks" and "Run checks options"; register them
  `CommandFlags::GUI_ONLY`, since the title bar exists only in a window.

### New Project steps and Project Options sections

```rust
points.new_project.add("ext.sample.board", title_id, BoardStep)?;
points.project_options.add("ext.sample.options", title_id, BoardOptions)?;
```

A step and a section are `ProjectDataView`s. They edit the extension's
project data (see "Project data"): `view` receives the stored value (`None`
while there is none) and every message it sends is the whole new value. The
value lives in the application model, not in the view.

- **New Project.** The steps follow the dialog's own page, in install order.
  Next on the dialog's own page needs what Create needs; Next (and Enter)
  stands where Create does until the last page, and the footer says which
  page of how many. Skip puts the extension's value back as it was when the
  step was entered and moves on; Back keeps a step's edits. Create writes
  each value into the new project in its first write.
- **Project Options.** The sections are listed under an Extensions group
  after the built-in groups of the Project tab. The values a section sends
  in a row join one undo step of the tab, as typing in a field does, until
  the user switches section or tab, undoes, or makes another edit. A new
  value dirties the project, and Save writes it.

With no step or section added both dialogs are the built-in ones
(`docs/DECISIONS.md`, 2026-11-26).

#### When a step shows, the draft, and how the flow ended {#new-project-step-hooks}

```rust
points.new_project.add_shown_when("ext.sample.service", title_id, ServiceStep, {
    let signed_in = Arc::clone(&signed_in);
    move |_draft: &NewProjectDraft| signed_in.load(Ordering::Relaxed)
})?;
```

- **Visibility hook.** `NewProjectSteps::add_shown_when` adds a step that is
  shown only while its hook answers `true` for the `NewProjectDraft`. The
  application asks every hook when the dialog opens, after each message of
  the dialog (a typed name, a picked folder, a step's new value, Next, Back)
  and after each `Message::Extension` while the dialog is open, so a hook
  that reads the extension's own state (shared with the extension, as above)
  is asked again once the extension's `update` has run. A hidden step is
  skipped by Next and Back and is not counted in the footer's "page of how
  many". A step hidden while it is shown gives way to the shown page before
  it. Its extension's value stays in the draft, and Create writes it as it
  writes every value. The hook is called inside the update loop: it answers
  from what it holds, with no IO, and never blocks. A step added with `add`
  has no hook and is always shown, as before.
- **The draft.** While a step is drawn, `ViewContext::new_project` is
  `Some(&NewProjectDraft)`: `name` is the project name as typed, without
  surrounding spaces, and `folder` is the folder the `.snxprj` goes in
  (`None` while the name or the location cannot make a project). It is
  `None` for every other view. The hook receives the same draft.
- **How the flow ended.** Each extension that added a New Project step
  receives a `Message::Extension` in its own `update` with a
  `NewProjectClosed` payload when the dialog closes:
  `NewProjectClosed::Cancelled` for Cancel, Esc or the dialog's window
  closed, and `NewProjectClosed::Created { project }` once Create has
  written the project, with the path of its `.snxprj`. A Create whose
  writes fail keeps the dialog open and sends nothing. Only the
  application makes a `NewProjectClosed`; an extension with no step
  receives none.

```rust
// in Extension::update:
if let Some(NewProjectClosed::Created { project }) = message.payload::<NewProjectClosed>() {
    self.made = Some(project.clone());
}
```

### Project data

An extension keeps its project data in the `.snxprj`, in the `extensions`
object, under its name: `{"extensions": {"sample": {...}}}` (#3074). The
value is opaque: Signex never reads it, and writes back the exact text it
read, byte for byte, whether or not the extension is installed. A value a
step or section stores is written as compact JSON. The object is left out
while empty, and no format token changes: a build that predates it keeps it
as an unknown key. An `extensions` entry that is not an object is kept as
read and refuses every store. In code it is `ProjectData::extensions`
(`signex_types::project::ExtensionData`), changed through
`ProjectData::set_extension_data`.

#### Opening its own section {#project-options-request}

```rust
// in Extension::update, for the press of a notice's action:
return Task::done(project_options_request(&self.owner, "ext.sample.options"));
```

`project_options_request(owner, section)` makes the message that opens
Project Options at one of the extension's own sections (#3902). `owner` is
the id from `ExtensionPoints::owner`; `section` is a key the extension
added with `ProjectOptionsSections::add`. The application opens or focuses
the Project tab of the project in front (the one the document in front
belongs to, else the active project) and selects the section. Nothing in
the project changes, and nothing is saved. The extension's `update` does
not receive the message. A key the extension did not add, another
extension's section among them, opens nothing, as does a request while no
project is open.

#### When a save writes the data {#project-data-saved}

```rust
// in Extension::update:
if let Some(saved) = message.payload::<ProjectDataSaved>() {
    self.shown = saved.value.clone();
}
```

Once a Project Options section of the extension has stored a value in a
project, each save of that project that writes a different value of the
extension's data than the file held tells the extension, once, with a
`Message::Extension` carrying a `ProjectDataSaved` (#3901): `project` is
the `.snxprj` written, `value` the extension's value the file now holds
(`None` when it holds none, after an undo for example). A save that writes
the value the file already held tells nothing, a failed save tells nothing,
and another extension's data never tells it. Only the application makes a
`ProjectDataSaved`.

### Preferences

```rust
let label = points.messages.id("ext-sample-greeting").expect("an own id");
let help = points.messages.id("ext-sample-greeting-help");
points.preferences.add("ext.sample.greeting", label, help, serde_json::json!("hi"))?;
```

A preference has a label and, optionally, a help text: both are messages of
the extension's own `.ftl` files (see "Messages an extension ships"), so both
ids start with `ext-<name>-`. Install refuses any other id, a built-in one or
another extension's, with `RegisterError::ForeignMessage`
(`docs/DECISIONS.md`, 2026-11-25). `Preferences::texts(key)` gives a
preference's label and help.

The values live in `prefs.json`, in its `extensions` object, under their full
keys (`{"extensions": {"ext.sample.greeting": "hello"}}`). At launch, after
install and before the first window, `Extension::preferences_loaded` receives
the value of each key the extension added (the stored one, else its default);
a stored key it did not add is not read. The extension keeps those
`PreferenceValues` to save later: `values.save(key, value)` returns the `Task`
that writes one value on a blocking worker, in the order the saves were made
(the quit path waits for it), and answers the extension with a
`PreferenceSaved` payload (the key, the value and whether the write landed).
It refuses a key outside the extension's prefix (`NotOwned`) and a key it did
not add with `Preferences::add` (`NotRegistered`).

Each installed extension that added preferences gets a Preferences page of
its own, named after it, under an Extensions group after the built-in pages
(`docs/DECISIONS.md`, 2026-11-25). The page is built from the same building
blocks as the built-in pages: a heading, a section and one setting row per
preference, with the preference's label, its help under it, a pill naming the
kind of value it holds (text, number, on or off, list, group or empty) and
its value. The row shows the raw key only when the label does not resolve
(the extension's files lack that message); a help that does not resolve is
left out. It shows
the value loaded at launch, or the last one a save landed for; it holds no
draft, so its footer offers Close. The values stay in the one `extensions`
object of `prefs.json`.

#### Asking for agent connections {#agent-connections-request}

An extension cannot turn "Allow agent connections" on (see "What `update`
may not send"); it can ask the person to (#4039):

```rust
fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
    // ...
    Task::done(signex_app::extension::agent_connections_request())
}
```

`agent_connections_request()` (also at `extension::requests`) returns the
message that opens the application's own "Allow agent connections?" confirm:
the setting's Preferences help text, Cancel and Turn on. Esc is Cancel and
Enter does nothing. Turn on is greyed and takes no click for 400 ms after the
confirm opens, so a click meant for what was under it does not answer it.
Only the person's Turn on turns agent connections on, and it saves the
choice as Preferences Save does. An extension's task cannot send the answer:
it is withheld like the other Preferences messages. What the answer did
reaches every installed extension as a notice, the same as a change made in
Preferences (see "When agent connections change" below).

The ask does nothing while agent connections are on or the confirm is open.
Once the person presses Cancel (or Esc) after those 400 ms, no extension's
ask opens the confirm again for the rest of the session: the refusal is for
every extension, not only the one that asked, since the ask does not say which
extension sent it. Each refused ask adds one line to Messages naming where
the setting is (Preferences ▸ System ▸ General ▸ Allow agent connections)
and opens nothing. Turning agent connections on in Preferences clears the
refusal. Cancel and Esc are never greyed, so they close the confirm at once
even within the 400 ms; a Cancel that lands then may be a stray second click
and refuses no later ask, so the next ask opens the confirm again.

The ask is also refused (a log line, no confirm) when the `update` that
returned it ran for an agent: a command an agent ran on the socket or in a
headless run. Whether it ran for an agent is captured when the host calls
`update`, so a `Task` from that `update` that sends the ask later is refused
too. The origin does not travel with a `Message::Extension`, though: when an
extension relays its own `Message::Extension` from such an `update`, or its
`update` is reached through a context change, an agent connections notice
or a branch switch's replay, that `update` runs as the person's, and an ask
from it opens the confirm (the person still has to press Turn on). Carrying
the origin on `Message::Extension` closes this gap (#4043, #4045).

##### When agent connections change {#agent-connections-changed}

Each installed extension's `update` receives a `Message::Extension` with an
`AgentConnectionsChanged` payload when "Allow agent connections" or its
listener changes (#4179). Its fields:

| Field | What it holds |
|---|---|
| `on: bool` | The setting as committed: by Preferences Save or the confirm's Turn on. A draft not saved, and the confirm's Cancel, change nothing. |
| `listening: bool` | A command client can attach now: the listener is up and the registry entries name it, so a client that attaches on the notice finds it. |

- **Order.** Turning the setting on sends `{ on: true, listening: false }`,
  then `{ on: true, listening: true }` once a client can attach. Turning it
  off sends one notice, `{ on: false, listening: false }`. A listener that
  fails while the app listens sends `{ on: true, listening: false }` (one
  that fails before its first registry write lands sends nothing, as
  nothing changed); its restart sends
  `{ on: true, listening: true }` again once its registry entries are
  written. A registry write that fails while the app listens takes nothing
  back.
- **Timing.** Like the context change, a notice is sent at the next frame,
  after that frame's `ContextChanged`. One notice per change of either
  value: a change undone within a frame, and a restart attempt that changes
  nothing, send nothing.
- **At start.** The values begin as off and not listening, so with the
  setting on at launch the first notice is `{ on: true, listening: false }`,
  then `{ on: true, listening: true }` once the app listens. An app that
  lists no projects, such as a headless run, never listens.
- **The current values.** `ViewContext::agent_connections()` gives them to
  every view the host draws or asks: a panel, a full-window surface and its
  status readout, a Start-screen row or section, a title bar item and its
  popover, a New Project step, a Project Options section, and the Esc, key
  and file drop answers. No view reads "off, not listening" because the
  host left the values out; only `ViewContext::for_tests` reads that
  default. `ExtensionHost::agent_connections()` gives them to the code
  that holds the host. Both return an `AgentConnections` with the same two
  fields.
- **Made by the application.** Both structs carry `#[non_exhaustive]`: an
  extension reads their fields by name, with `..`, and cannot make one.
- **Not read without extensions.** With no extension installed the values
  are never read and nothing is sent.

```rust
use signex_app::extension::AgentConnectionsChanged;

fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
    if let Some(&AgentConnectionsChanged { on, listening, .. }) = message.payload() {
        self.agent = (on, listening);
        return if listening { self.read_again() } else { Task::none() };
    }
    Task::none()
}
```

An extension that shows a "turn on agent connections" state reads again on
`listening: true`, on either path, with no polling of the registry.

### Canvas marks

```rust
let review = points.canvas_marks.add("ext.sample.review")?;
// later, in update:
let mark = CanvasMark::new(MarkAnchor::Object(wire), MarkStyle::Outline, MarkTone::Warning);
Task::done(review.set(sheet_path, vec![mark]))
```

An extension marks objects or points of a sheet or a board (#3068). `add`
registers a mark layer under the extension's prefix; a layer key shares the
key space of the extension's panels and sections. The returned
`CanvasMarkLayer` makes the messages that change the layer's marks:
`set(document, marks)` replaces its marks on the document at that path (a
sheet or a board file; an empty list clears them), `clear(document)` and
`clear_all()` remove them. The extension returns them from `update` as
`Task::done`; the host applies them and the extension's `update` never
receives them.

A `CanvasMark` has an anchor, a style and a tone:

- **Anchor.** `MarkAnchor::Object(uuid)`: a sheet object, or any object a
  board can select (a footprint, pad, track, via, zone, text, arc,
  dimension, drawing or room); a mark on an id the
  document does not hold is not drawn. `MarkAnchor::Point { x_mm, y_mm }`: a
  point of the document. `MarkAnchor::Ghost { min_x_mm, min_y_mm,
  max_x_mm, max_y_mm }` (#3896): where a removed object was, its last
  outline as a box in document mm (see "Ghost marks").
  `MarkAnchor::Objects(vec![a, b, …])`: several objects framed together,
  one box around every one the document holds, so one `Group` mark spans
  them all, each part with its shown texts, in the look of a group on one
  object. Ids the document does not hold are left out; with none held the
  mark is not drawn.
- **Style.** `Outline` (a line around the object, a ring around a point),
  `Tint` (a wash over the object, a dot on a point), `Badge(text)` (a pill at
  the object's top right, filled with the tone, its label in the theme's
  on-accent ink) and `Note(text)` (a pin and the text in a box
  beside it). Texts are `Translatable`s, rendered in the window's language.
  `Group` (#4150) draws a faint wash of the tone (about 9 % alpha) inside a
  1 px box in the tone, dashed 4 on 3 off (finer than the 5 / 3 of the
  other dashed marks), with rounded corners (8 px at the default Text
  size). Its box stands well clear of the object, about 17 px at the
  default Text size, and on a part it takes in the shown designator, value
  and parameter texts with the body, so it frames the part rather than
  tracing the body; both grow with the Text size preference.
  It marks a group of objects, such as edits a command client made that
  the person has not kept yet. On a point it is a ring. On the schematic
  canvas the wash is drawn under the content, so the objects keep their
  own colours, and the dashed line over it (#4189); on the board canvas
  the wash stays over the content. On both, all `Group` marks of one ink
  are one area: their washes are filled once, so an overlap is no darker,
  and boxes that meet share one dashed line around the area they cover,
  with none inside it; marks of different inks keep their own areas. An
  area's line is drawn in the place of its last `Group` mark, so a mark
  listed between two joined groups lies under the line.
- **Tone.** `Accent` (the default), `Info`, `Warning`, `Error` or
  `Success` (#4039): the Graphite theme's status tokens, so marks follow
  the theme. `Success` is the theme's `success` ink with its soft fill
  (`ok_soft`).

The schematic and board canvases draw the marks of the document they show on
a layer of their own, above the content and below the selection (the
schematic canvas draws the `Group` washes on a layer under the content),
placed with
the canvas's camera every frame, so they follow zoom and pan. With no mark
on a document no layer is drawn. Marks are never written to the document,
its undo history or any file, and a save, an undo or a revision never sees
them. Two spellings of one file name one document, by the rule open and
save use to tell whether two paths are one file; the rule is asked when
the marks are read, so a case probe that answers later keeps them. Marks follow their
document through a rename or a Save As, and go when its last tab closes, so
a file opened again starts unmarked; the extension is not told (version 1
has no document events).

#### Ghost marks {#ghost-marks}

```rust
// before the part is removed: its outline, from the board it is on
let r = pcb_geom::item_box(board, part)?;
let gone = MarkAnchor::Ghost {
    min_x_mm: pcb_geom::nm_to_mm(r.min.x),
    min_y_mm: pcb_geom::nm_to_mm(r.min.y),
    max_x_mm: pcb_geom::nm_to_mm(r.max.x),
    max_y_mm: pcb_geom::nm_to_mm(r.max.y),
};
let mark = CanvasMark::new(gone, MarkStyle::Outline, MarkTone::Warning);
```

A ghost mark shows where an object was before it was removed (#3896). Its
anchor is the object's last outline, which the extension keeps from a read
made before the removal: the document no longer holds the object, so the
host has nothing to look up. An `Outline` or a `Tint` on a ghost draws the
ghost: a dashed box crossed corner to corner over a faint wash of the
tone's soft ink, with square corners, so it never reads as a mark on a live
object (a solid rounded line, or a wash with no edge). A `Badge` or a
`Note` on a ghost sits at the box's top right, as on an object. A ghost is
one of its layer's marks: `set` replaces it, and `clear`, `clear_all` and
the document's last tab closing remove it with the layer's other marks. A
box given with its corners in any order frames the same area; a box with a
non-finite corner is not drawn.

### Canvas overlays

```rust
let guide = points.canvas_overlays.add("ext.sample.guide")?;
// later, in update:
let at = OverlayPoint::new(12.0, 8.0);
let pointer = CanvasOverlay::new(
    OverlayShape::Pointer { at, label: Some(Translatable::new(GUIDE_BADGE)) },
    OverlayStroke::Solid,
    MarkTone::Accent,
);
let ghost = CanvasOverlay::new(
    OverlayShape::ObjectGhost { object: part, offset_mm: OverlayPoint::new(2.5, 0.0) },
    OverlayStroke::Dashed,
    MarkTone::Info,
);
Task::done(guide.set(sheet_path, vec![pointer, ghost]))
```

The twin of canvas marks for geometry that is not on an object: a second
pointer, a line, an outline, or an object drawn at the place it would move
to. `add` registers an overlay layer under the extension's prefix; its key
shares the key space of the extension's panels, sections, title bar items,
mark layers and full-window surfaces. The returned `CanvasOverlayLayer`
makes the messages that change the layer: `set(document, overlays)`
replaces its overlays on the document at that path (a sheet or a board
file; an empty list clears them), `clear(document)` and `clear_all()`
remove them. The extension returns them from `update` as `Task::done`; the
host applies them and the extension's `update` never receives them.

A `CanvasOverlay` has a shape, a stroke and a tone. Positions are document
mm, as for a `MarkAnchor::Point`:

- **Shape.** `Pointer { at, label }` (an arrow with its tip at `at` and an
  optional `Translatable` label in a pill beside it), `Polyline { points,
  width_mm }` (an open line; never thinner than the canvas's hairline),
  `Polygon { points }` (a closed outline with a light wash), `Rect { min,
  max }` (the corners in any order) and `ObjectGhost { object, offset_mm }`
  (the box of the object with that id, moved by the offset; an id the
  document does not hold draws nothing). A ghost is the object's box, not a
  redrawn symbol or footprint. A line of fewer than two points, an outline
  of fewer than three and a coordinate that is not a number draw nothing.
- **Stroke.** `OverlayStroke::Solid` (the default) or `Dashed`, with the
  dash canvas marks draw a stand-in font's outline with. A solid pointer is
  filled; a dashed one is only outlined.
- **Tone.** `MarkTone`, as for marks.

The schematic and board canvases draw the overlays of the document they
show on a layer of their own, above the content and the marks and below the
selection, placed with the canvas's camera every frame, so they follow zoom
and pan. With no overlay on a document no layer is drawn. Overlays are
never written to the document, its undo history or any file. Like marks,
they follow their document through a rename or a Save As and go when its
last tab closes.

**An extension that stops.** When an extension is turned off or faults,
whatever turns it off or catches its fault calls
`ExtensionHost::extension_stopped(&id)` (or `Signex::extension_stopped`),
which empties every overlay layer of that extension on every document and
leaves the other extensions' alone. The host has no switch of its own to
turn an extension off, so it does not call this by itself; an extension
that ends a task early clears its own layers with `clear_all()`.

`ViewerState::set_overlay(overlays)` makes the document viewer ("Document
viewer") draw the same list above the document and its highlights, with the
viewer's own camera; an empty list clears them. The viewer shows pointer
labels in English, as it holds no language.

### Canvas legend

```rust
let legend = points.canvas_legend.add("ext.sample.legend")?;
// later, in update:
let pending = CanvasLegend::new(LegendIcon::Swatch, Translatable::new(PENDING), MarkTone::Info);
Task::done(legend.set(sheet_path, pending))
```

A short legend in the bottom-left corner of a sheet or board canvas, such as
"Added by the sample extension, not kept yet" next to a swatch in the look
of the `Group` marks it explains (#4150). Marks anchor to objects and
overlays to millimetres; a legend anchors to the screen, so it stays in the
corner through zoom and pan. `add` registers the extension's one legend
slot: a second `add` is refused with `RegisterError::SlotTaken`, and its
key shares the key space of the extension's panels, sections, title bar
items, mark and overlay layers and full-window surfaces. The returned
`CanvasLegendSlot` makes the messages that change it: `set(document,
legend)` shows `legend` on the canvas of the document at that path (a sheet
or a board file), replacing the one shown there, and `clear(document)` and
`clear_all()` remove it. As for marks, the extension returns them from
`update` as `Task::done`; the host applies them and the extension's `update`
never receives them.

A `CanvasLegend` has an icon, a text and a tone. `LegendIcon::Swatch` is a
small box, a little wider than tall with slightly rounded corners, with the
faint wash and the dashed line of a `Group` mark;
`LegendIcon::Svg(bytes)` is a monochrome SVG glyph. Both are drawn in the
tone's ink (`MarkTone`, as for marks); the text is a `Translatable`, in the
window's language and the theme's secondary text colour, at the caption
size of the Text size preference. The card is the canvas chrome's raised
fill and hairline at the small (chip) radius, 6 px, with its gaps taken
from the spacing scale. With several extensions showing a legend
on one canvas, their cards stack upwards in install order, the first on
top. Nothing in a legend takes a press: a click falls through to the canvas.
On a canvas with the zoom pill and the Home button in its bottom-right
corner (the main window's sheet or 2D board, or a tiled window's focused
pane) the legend keeps clear of both (#4191): its right edge stops one
body size left of Home, and a row too long for that room wraps; on a
canvas too narrow for a legend beside them (less room than the two take),
the cards stack above them instead. On a canvas wide enough for both, and
on one with no zoom pill, the legend is laid out as before.
An extension's own view (a panel, a surface, a viewer it stacks a legend
on) draws the same cards with `kit::canvas_legend` (see "Graphite kit
pieces").

A legend is view state, like marks and overlays: never in the document,
its undo history or any file. It follows its document through a rename or a
Save As, goes when the document's last tab closes, and goes when the
extension stops (`ExtensionHost::extension_stopped`, see "Canvas overlays").

### Messages an extension ships

```rust
points.messages.add("en-US", include_str!("en-US.ftl"))?;
let title = points.messages.id("ext-sample-notes-title").expect("an own id");
points.panels.add("ext.sample.notes", title, PanelPosition::Right, NotesView::default())?;
```

An extension may ship its own `.ftl` files, one per locale
(`docs/DECISIONS.md`, 2026-11-25). Every message id a file defines starts
with `ext-<name>-` (a term: `-ext-<name>-`), so it cannot shadow a built-in
message or another extension's; no built-in id starts with `ext-`. Install
refuses a file that does not parse (`RegisterError::InvalidMessages`) or that
defines any other id (`NotOwned`). `Messages::id` hands out a `MessageId` for
the extension's own ids only; `MessageId::extension` is the `const` form, for
a catalog row in a `static`, and accepts nothing outside `ext-`.

The files join the app's catalog when the extensions are installed and every
time the language changes, so a panel title, a row label, a section heading
or a command label that names one follows the app language like a built-in
message. A message the active language's files lack falls back to the en-US
file, as a built-in message falls back to en-US; the pseudolocale reads the
en-US files.

### Full-window surfaces {#full-window-surfaces}

```rust
let review = points.full_window.add("ext.sample.review", title_id, ReviewView::default())?;
// later, in update:
return Task::done(review.enter_message());
```

A full-window surface (#3070) takes the main window's working area for a
focused mode: the document tabs, every dock and the documents make way for
it, under the menu bar and above the status bar. A header strip above it
shows its title, "Esc leaves and puts the workspace back" and a Leave
button. It is drawn by an `ExtensionView`, like a panel; its key shares one
key space with the extension's panels and Start-screen sections.

- `FullWindowSurfaceKind::enter_message` shows it. Entering keeps a
  workspace snapshot (`docs/WORKSPACE_LAYOUTS.md`, "Workspace snapshot").
- One surface is on screen at a time: entering another replaces it, and the
  snapshot kept is still the one from before the first.
- Esc, the `leave_full_window_surface` command, the header's Leave and
  `FullWindowSurfaceKind::leave_message()` leave it and restore that
  snapshot, so the dock, its sizes, the split, the tab order and the
  document in front are as they were. A dialog or menu open over it takes
  the Esc first, and then the surface's own `escape` answer, if it gives
  one (see "Esc in a surface"). The command is enabled only while a surface
  is on screen.
- The surface that stops being on screen is told (#4178), by any of those
  leaves or when entering another surface replaces it: its own view
  `update` receives a `Message::Extension` addressed to its key with a
  `FullWindowSurfaceLeft` payload, whose `surface` names it. It comes once
  per leave, after the workspace is put back, and only from the
  application: the struct is `#[non_exhaustive]`, so an extension cannot
  make one. The surface entered, a surface entered again while it is on
  screen, a leave with no surface on screen and an Esc the surface's
  `escape` takes send nothing; `Extension::update` and other extensions
  receive nothing. The task the `update` returns passes the same guard as
  any other (see "What `update` may not send"). A surface that keeps state
  for one visit resets it there:

  ```rust
  fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
      if message.payload::<FullWindowSurfaceLeft>().is_some() {
          *self = ReviewView::default(); // drop this visit's menu, picker, draft
          return Task::none();
      }
  ```
- The documents behind a surface are hidden, so a key typed in the main
  window does not reach them: only global shortcuts resolve there, and one
  whose command changes a document (Delete, Undo, Paste and the like) does
  nothing. The document tabs' own keys, the in-place editor's Tab and the
  selection-memory keys are ignored too. Global keys that change no document
  (panels, dialogs, Save) stay live, and so does an undocked document window.
- Every other route to those documents is closed too (#3175). A command
  flagged `mutates_doc` is greyed in the menu bar, left out of the palette
  and refused with "A full-window view hides the documents; leave it to edit
  them." when it comes from the main window, a detached panel, a detached
  dialog or a Component Preview; from the ERC dialog only its Undo and Redo,
  which step the rule history, stay live. An agent request that names no
  document, a command that picks its own project and a Command Log Replay
  are refused the same way. The menu rows that name no
  command but edit the active document (Edit ▸ Arrange, Place ▸ Text, the
  annotation rows, Tools ▸ New Part, Remove Part and Document Options, Place
  Component) are greyed and refused from every window. Reads stay live, and
  so do a request that names its document and an undocked document window.
- `Signex::full_window_surface` names the surface on screen;
  `ExtensionHost::full_window_surface` finds a registered one by key.
- While a surface covers the main window the status bar shows only what the
  surface supplies, and none of the editor behind it (#4109): not its zoom
  and cursor, and not its Grid and Snap, tool, selection, layer, variant,
  notebook or missing-library and missing-asset segments, nor the Panels
  button. `ExtensionView::status_readout` returns a
  `StatusReadout::new().with_left(text).with_right(text).with_zoom_percent(z)
  .with_cursor_mm(x, y)`: a text at the left, a text at the right (before
  the zoom), and the zoom and the cursor of the view the surface draws. The
  texts are catalog messages (`impl Into<Translatable>`, the extension's own
  included). A value it leaves out is not on the bar, and a surface that
  returns `None` (the default) gets an empty bar. Leaving the surface gives
  the editor's bar back unchanged. `StatusReadout` is `#[non_exhaustive]`, so
  it can grow. Work the app runs is not the editor's and stays on the bar
  (#4143): a save in progress, and a running import or STEP export, which a
  click cancels, come after the cursor and before the left text, so a long
  text never hides them. With no work running the bar is as above.

#### A surface without the header {#full-window-chrome}

```rust
let review = points.full_window.add_with(
    "ext.sample.review",
    title_id,
    SurfaceChrome::None,
    ReviewView::default(),
)?;
```

`FullWindowSurfaces::add_with` adds a surface as `add` does, with the same
refusals, and with a `SurfaceChrome` (#4039): what the host draws around
it. `SurfaceChrome::Header`, the default and what `add` gives, is the
header strip above. With `SurfaceChrome::None` the surface's view is drawn
alone over the whole working area: no title, no Esc hint and no Leave
button. Esc and the `leave_full_window_surface` command still leave it, and
nothing else changes. The host adds no other way out, so a surface with no
header must offer its own: a control, in the surface or in a title bar item
of the extension, that returns `FullWindowSurfaceKind::leave_message()`.
`FullWindowSurfaceKind::chrome` reads it back. `SurfaceChrome` is
`#[non_exhaustive]`.

#### Notices {#full-window-notices}

```rust
// in the surface's update:
return Task::done(review.notice_message(entering_id));
```

A surface shows a short notice ("entering the view", "expanded") through the
application's own toasts (#3892, `docs/TOASTS.md`).
`FullWindowSurfaceKind::notice_message(text)` takes a catalog message, the
extension's own included (`text: impl Into<Translatable>`, so a message with
arguments too), and posts it as a shell toast: the same card in the same place
as every shell toast, the same six-second timeout, the same stack of at most
three. It has no Undo and no link. It is posted whether or not the surface
is on screen, so a notice sent with `leave_message` still shows; a kind no
installed extension adds posts nothing and logs a warning, as entering it
does.

### Document viewer {#document-viewer}

`signex_app::document_viewer` is a read-only view of a schematic sheet or a
board (#3071), or of a library symbol or a footprint (#4127, see "A library
symbol or a footprint"), for a full-window surface, a panel or a dialog:

```rust
use signex_app::document_viewer::{self, ViewedDocument, ViewerState};

// in the surface's state: `viewer: ViewerState`, `sheet: SchematicSheet`
document_viewer::view(ViewedDocument::Schematic(&self.sheet), 0, &self.viewer, colors, wheel_mode)
    .map(|gesture| ExtensionMsg::for_view(owner.clone(), KEY, ViewerMoved(gesture)))
// in update: self.viewer.update(gesture, zoom_step);
```

It borrows the document and publishes only `ViewerMsg` gestures (wheel and
pinch zoom, a left drag pans, a double click fits), so it can never change
the document: a click or a key that would edit on an editor canvas does
nothing here. `ViewerState::highlight` outlines objects by uuid in the
canvas selection colour; `follow_selection` highlights them and frames them
until `stop_following`. `document_viewer::highlight_boxes` gives the boxes.
`ViewerState::centre_on(bounds, zoom)` centres the view on the given bounds
(`[min_x, min_y, max_x, max_y]`, mm in the document's own coordinates) at
the given zoom, in pixels per mm, instead of on the whole document, and
never changes the zoom to fit them: one small item in a large sheet shows at
that zoom in the middle of the view, and what does not fit the box at that
zoom is cut off evenly at its edges. `document_viewer::default_zoom()` is
the zoom the editor opens a document at (its own camera's default), the
usual `zoom` to pass. The zoom and pan gestures work from this view and a
double click returns to it; `follow_selection` and `stop_following` replace
it. A zoom that is not a positive number changes nothing.
A sheet is drawn as the editor draws it: its paper, grid, sheet frame with
zone marks and title block (filled from the sheet's title block fields; the
file name fields are filled when the document is given its path with
`ViewedDocument::with_path`, else empty), then its
objects. A board's copper and drawings are drawn,
without its ratsnest, DRC markers or board texts. The drawing is kept until
the view, the highlight, the overlays or the `revision` argument changes: a
caller showing a document that changes passes its revision.
`ViewerState::set_highlight_style(HighlightStyle::AwaitingReview)` draws the
highlights as a dashed 1 px outline over a light tint of the outline colour
(the dash of the canvas marks), for items waiting for review; the default,
`HighlightStyle::Selected`, is the solid outline.
`ViewerState::set_highlight_tint_alpha(alpha)` sets that tint's alpha, 0 to
1 (#4150): 0.09 draws the review highlight as faintly as a canvas `Group`
mark. Until it is set the tint is the canvas marks' (0.35); a value outside
0 to 1 is held to it, and one that is not a number changes nothing.
`ViewerState::highlight_tint_alpha` reads it.
`ViewerState::set_highlight_style(HighlightStyle::ReviewGroup)` draws each
highlight as the editor canvas draws a `Group` mark: the same faint wash
inside the same 1 px box dashed 4 on 3 off, with rounded corners, standing
as far off the object, and on a part taking in its shown designator, value
and parameter texts with the body. The pad and corners are sized at the
text scale `ViewerState::set_text_scale` sets (pass `cx.text_scale()`);
until one is set they are an outline's. The tint alpha does not apply to
it. On a sheet and a board the wash is drawn under the drawing, so a
symbol's body and lines keep their colours, and the dashed line over the
drawing; groups whose boxes meet are one area with one wash and one dashed
line around it, as on the canvas (#4189). A single library footprint,
drawn with its backdrop in one pass, still takes the wash over it; a
library symbol takes no highlight, its pins and graphics carrying no uuid.
`ViewerState::set_highlight_ink(Some(color))` draws the highlights of
any style in that ink, a review group's wash included; `None`, the
default, draws them in the canvas selection colour.
`ViewerState::highlight_ink` reads it.
`ViewerState::set_highlight_tone(Some(MarkTone::Success))` draws the
highlights of any style in the theme's ink of that `MarkTone` (the strong
ink a canvas mark of that tone takes), worked out each time the highlights
are drawn, as the editor canvas's marks are: the tone is the dark theme's
when the paper of the `CanvasColors` passed to `view` is dark (its WCAG
relative luminance under 0.5, whichever theme the colours come from), else
the light theme's, so a theme change recolours them with no further call.
The viewer's overlays and a board's ground take their theme by the same
rule. An ink set with `set_highlight_ink` wins over the
tone; with neither, the canvas selection colour. `None`, the default, sets
no tone. `ViewerState::highlight_tone` reads it (#4171).
`ViewerState::set_sheet_style(SheetStyle::Plain)` draws a sheet without its
frame, zone marks and title block, and without the paper's fill and border,
over a dotted grid that covers the whole viewer (#4188): the grid keeps the
paper's origin, so a stop on the paper is where the framed sheet has it, and
its pitch is the one the framed sheet picks for the paper in view, never
coarser (with no paper in view, the one picked for the viewer). The default,
`SheetStyle::Framed`, is the sheet as above, its grid on the paper only. A
board ignores it.
A host drives the view from its own keys or buttons with two constructors of
`ViewerMsg`, fed to `ViewerState::update` like a published gesture:
`ViewerMsg::pan_by(dx, dy)` pans by `dx`, `dy` screen pixels, and
`ViewerMsg::zoom_at(point, factor)` zooms by `factor` about `point` (pixels
in the viewer's box; above 1 zooms in) so the document point under `point`
stays under it. One message holds `factor` to 0.5 to 2.0, as a pinch does; a
value that is not a number changes nothing.
`ViewerState::set_overlay` draws a list of canvas overlays (see "Canvas
overlays") above the document and its highlights.

#### A library symbol or a footprint {#document-viewer-parts}

The viewer also draws a library symbol, `ViewedDocument::Symbol(&LibSymbol)`,
and a footprint, `ViewedDocument::Footprint(&PreviewFootprint)` (#4127), with
the same zoom, pan, highlight, overlays and `revision` as a sheet. Each is
drawn by the Components panel preview's own drawing: a symbol as the Symbol
preview draws it (unit 1, normal body, placed near the middle of a default
paper, over the grid at the editor's default pitch, in the grid style of the
`SheetStyle`), and a footprint as the footprint preview draws it, on the
board ground with the board palette, without the preview's size readout and
scale bar. The fit frames a symbol's body with its pins, and a footprint's
pads, courtyard, silk and fab; an empty footprint is shown at the empty
extent a sheet with nothing to fit is.

The content comes from a file or from what the caller holds. The viewer
reads no file: the caller reads a `.snxsym` or a `.snxfpt` in a `Task` and
passes the text to `document_viewer::symbols_from_file_text` or
`document_viewer::footprints_from_file_text`, which give every symbol or
footprint of the file in its order, or the library's error for a file it
refuses. A symbol the caller holds and has not saved is passed as it is; a
footprint (`signex_library::primitive::Footprint`) is built once with
`PreviewFootprint::build` and kept in the caller's state, so it is not
rebuilt on every draw. `PreviewFootprint` is re-exported from
`signex_app::document_viewer`. A caller that changes the content it holds
passes a new `revision`, as for a sheet.

A footprint's own uuid (the one in its file) highlights the whole footprint;
no other uuid names anything in it. A library symbol's pins and graphics
carry no uuid, so nothing in a symbol highlights; `centre_on` and the
overlays work on both. The viewer still has no method that changes a
document: every case is a shared borrow, and no public function takes or
returns a mutable one.

## One request path

Every surface runs a catalog command through one function,
`Signex::run_command_request(surface, subject, request)` in
`crates/signex-app/src/app/command/request/` (also exported from
`signex_app::headless`). The application's surfaces and its tests call it. No
extension hook receives a `&mut Signex`, so an extension cannot, and it is
not part of the extension contract (ADR-0006 plans one core `execute` for it).
An extension runs a command by returning `Message::Menu(MenuMessage::Command(id))`
from `update`, which takes the same path a menu click does; `Message`,
`MenuMessage` and `AppCommandId` are all reached through
`signex_app::extension`.

- **`CommandRequest`**: the command id, its `CommandArgs` and an optional
  `if_revision`.
- **`RequestSurface`**: `Gui { window }` (menu rows, keys, the palette and
  context-menu rows, through `dispatch_command`; only `signex-app` makes
  one, and a test outside it uses `RequestSurface::window_for_tests` under the
  `__internal_tests` feature), `Headless` (`signex-cli`, through
  `dispatch_command_headless`) or `Agent` (the agent socket, once a request
  has passed the channel's token, allowlist and document checks; only the
  agent channel can make this one).
- **`Subject`** (`signex_commands::admission`): who the request comes from,
  stamped by the surface's adapter.
- **`RequestOutcome`**: `Answered(data)`, `Ran`, `Refused { reason, cause }`,
  `Failed(reason)`, or `Waiting { ticket }` for a command that waits for its
  own file reads and answers later. `RefusalCause` says why nothing ran:
  `NoSuchCommand`, `NotAvailable`, `Revision`, or `Denied(rule)` when
  admission denied it.

Each surface keeps its own checks in front of the function and its own runner
behind it. What the function adds for all of them is the subject step of
admission, the revision check and one reading of the outcome.
`headless::outcome_verdict` is that reading as the `status`, `reason` and
`data` of a reply line.

**Admission** (ADR-0008 D3, D6, D7, D13; #3720). The surface's adapter
stamps the request's subject and passes it in: the window stamps the app's
one person (`Signex::window_subject`), the agent socket and a headless run an
agent acting for that person (`Signex::agent_subject`); nothing in the
request picks it. Before the revision check, a request is refused with
`RefusalCause::Denied(rule)` and the rule id in its reason when the core
holds no ceiling (`no-ceiling`), the acting user is not a member
(`not-a-member`) or has no project read (`no-project-read`), the subject
does not match its surface (`default-deny`: `Person` only through `Gui`, and
`Gui` only for `Person`), the command's row has no capability
(`unclassified-row`), the ceiling does not hold its group
(`outside-ceiling`), or it is a session-wide command without the ceiling's
session-wide flag (`session-wide`). A command with no catalog row is refused
by its runner, as before, with `NoSuchCommand`. No permission mode applies
here: the agent socket decides its mode in the same admission before it
calls the function. The desktop, the CLI and the tests boot with
`unrestricted()`, so none of these refuses there. The rule ids are listed in
`docs/AGENT_SOCKET.md`, "Admission".

**`if_revision`.** A request with `if_revision = N` runs only while the
document its `document` operand names is still at revision `N`, the revision
`read_document` reports. If the document moved, or has no revision (a
library file, a project), or the request names no `document`, the request is
refused with `RefusalCause::Revision` before any runner sees it, and nothing
changes. On the agent socket `if_revision` is a top-level request field
(`docs/AGENT_SOCKET.md`). `apply_edits` keeps its own `expect_revision`
operand, which also checks the other sheets its edits name.

After its tasks settle, a request can leave an error notice.
`RequestOutcome::after_notice` turns a `Ran`, or a `NotAvailable` refusal the
app explained in a notice, into `Failed`, as the headless runner reports it.

An extension command takes the same path: the request reaches
`dispatch_command` (or `dispatch_command_headless`), which hands an installed
`ext.` id to the extension's handler.

The agent socket's window-layout commands (Tile and Untile) run through the
`Agent` runner too: they name no document, so their `if_revision` is refused
as for any request without one.

**Documented exception: a waiting request's second run.** A command that
waits for its own work (an edit that reads the disk, a check run, a command
that waits for a project read) answers `Waiting { ticket }`, and when that
work lands it runs again outside `run_command_request`, in
`app/agent/deferred.rs`. That second run meets the same checks again first:
the agent gate (connections on, the session token unchanged, the document
one of an open project's) and the request's `if_revision`. A request whose
document moved meanwhile is refused with the revision reason, nothing runs
and no edit-journal line is written, as at request time.

## Document lease hook

`Extension::document_lease(&self, request: &EditRequest) -> Result<(), LeaseRefused>`
is asked before a document is edited, undone or redone (#3076): a schematic
sheet, a board, a symbol or footprint file in a library, a library (its
tables and rows, asked by the `.snxlib` path), a project file (its
settings and the files it lists, asked by the `.snxprj` path) and a block
diagram (`.snxblk`, #3174). `EditRequest` carries the document's
path and an `EditKind` (`Edit`, `Undo`, `Redo`). The path is one fixed
spelling of the file: the spelling the application holds the document
under, so on a case-insensitive volume (or one whose rule is not probed
yet) two spellings of one file are one request, and one refusal line in
Messages.
`Err(LeaseRefused::new(reason))` refuses: nothing changes, and the editor
shows "Not changed: <file> cannot be edited now. <reason>" in Messages, once
per document while that line is still shown (an edit of it granted again, or
Messages cleared, shows it once more). On the agent socket and the command
line the same line is the
request's refusal reason. The reason is a `Translatable`: one of the
extension's own messages, or verbatim text.

- **Default.** The default method grants everything, so an extension that
  does not override it, and the Community binary with no extension at all,
  behave as before. With several extensions installed they are asked in
  install order and the first refusal wins.
- **Save is never asked.** Save, Save As, Save All and the close and quit
  prompts' saves write a held document as they write any other.
- **`&self`, inside the update loop.** The hook answers from the extension's
  own state (updated in `Extension::update`, for example from a `Task` that
  talks to a lease server) and never blocks.

The edit paths that ask, by where they check:

| Path | Where it asks | Kind |
|---|---|---|
| Schematic gateway (every canvas, panel and menu edit of the active sheet, an agent's edit list and every agent or command-line operand edit run on its target) | `mutation_gateway.rs`, `apply_engine_commands_reporting` and `apply_engine_command_recording` | Edit |
| Edits made outside an engine command that check the sheet first (field and drawing-field edits, the Parameter Manager, placement extras, Autoplace, sheet sync, the document operands, `apply_edits` for every sheet it names, panel controls) | `read_only_refusal.rs`, `refuse_if_read_only_at` | Edit |
| By-path edit and step of a sheet (agent socket, command line) | `sheet_on.rs`, `execute_on_sheet` and `step_sheet_on` | Edit, Undo, Redo |
| Undo and redo of the active sheet, its net-class picks and grouped steps | `mutation_gateway.rs`, `apply_engine_step`; `pick_undo.rs`, `step_net_class_pick` | Undo, Redo |
| Board edits, undo and redo, grouped board steps | `handlers/pcb_edit.rs`, `execute_board_commands`, `execute_board_commands_grouped`, `step_board_once`; `undo_groups.rs`, `step_board_undo_group` | Edit, Undo, Redo |
| Multi-sheet runs (sheet sync, rail rename, sheet numbering, the Parameter Manager's write, Reset Duplicates' write) | `sheet_write.rs`, `write_sheets_as_group` | Edit |
| Assign Footprints, Replace All across sheets, a footprint swap's linked parts, pin and gate swap, Clear All Net Colors on a sheet that is not active, a library update of a sheet that is not active, a harness type rename | each run's own check before it changes a sheet | Edit |
| Annotate, Re-prefix and Reset Duplicates | the passes keep a held sheet as they keep a read-only one | Edit |
| An agent's `revert` | `agent_edits/revert.rs`, every sheet of the group | Undo |
| A parent sheet's reference to a renamed child: a rename is refused before the file moves; a Save As leaves a held parent's reference as it is | `rename.rs`, `refuse_rename_of_held_parents`; `sheet_references.rs`, `drop_held_parents`, `disk_parent_candidates` and `apply_one_rewrite` | Edit |
| Symbol and footprint editors: their edits, their own Undo and Redo, Ctrl+Z and Ctrl+Y, the Properties panel | `rename_guard.rs`, `primitive_edit_refusal` and `editor_step_refusal` (`editor_edit_allowed`, `editor_step_allowed`) | Edit, Undo, Redo |
| A library's tables and rows (the Library Browser, row edits and pricing, primitive picks, New Component, a Component editor's edits and its Undo and Redo, a part an extension adds) | `read_only.rs`, `refuse_read_only_write`; `extension/writes/part.rs`, `add`; `rename_guard.rs`, `preview_edit_refusal`; `component_history.rs`, `step_component_editor_at` | Edit, Undo, Redo |
| The project file's settings (the Project tab's sections and its Undo and Redo, requirements, rails, BOM alternates, the Design Checklist, fonts, rules and their steps, net classes and their steps and picks, the board's net classes, fab outputs, differential pair classes) | each settings write: `apply_project_general`, `apply_project_section`, `apply_project_requirement`, `apply_project_rail`, `apply_bom_alternate`, `apply_project_checklist`, `apply_project_font` (a held refusal keeps the tab's typed text and shows the reason there; an added font file is not copied while the project file is held, and a copy made before the hold began is removed), `replace_rule_state_of`, `step_rules_of`, `step_project_tab_history`, `handle_net_class_message_on`, `edit_board_net_classes`, `step_board_net_classes`, `refuse_pick_if_project_leased`, `store_fab_kinds`, `apply_diff_pair_classes` | Edit, Undo, Redo |
| The project file's library symbol body table: a sheet save that would hold the sheet's bodies in it (the sheet embeds them instead, so the save loses nothing and adds no Messages line), an Update from library of every placement, which would make a body the table's current one: asked once per Update, before any sheet is written, so a held project file leaves every sheet as it was | `project_bodies.rs`, `prepare_project_bodies` and `adopt_into_project_table`; `updates.rs`, `apply_reads`; `updates/project.rs`, `adopt_across_project` | Edit |
| The project file's structure, before any file is copied, written, moved or deleted (Add New, Add Existing and a copy that lands after the hold began, Remove from Project and Delete, the rename of a file, a library or the project, New PCB when it names the board or seeds a fab tier, Create child sheet and Use existing file, New Library, a new symbol or footprint library file and its landing, the ERC waivers a new sheet id re-keys, Remove from Project and Locate of a missing library, a Save As that would re-point the project or attach a library to it) | `read_only_project.rs`, `refuse_file_list_change`; `add.rs`, `handle_add_existing_files_copied` and `register_written_schematic`; `rename.rs`, `handle_rename_submit`; `new_pcb.rs`, `new_pcb_path_checked`; `child_sheet_create.rs`, `refuse_child_sheet_if_project_leased`; `registration.rs`, `handle_create_library_at_path`, `write_new_library_file` and `register_standalone_library_on_project`; `document_ids/waivers.rs`, `follow_waivers`; `recovery.rs`, `held_projects_listing`; `save_as_project.rs`, `follow_save_as_in_project`; `save.rs`, `attach_library_for_path` | Edit |
| A branch switch that would change a held project file, or a held open sheet, board, library (by its `.snxlib`) or block diagram, is refused before the tree moves; a project held after the switch began is not reopened from the changed file, though the checkout has already written it | `project_git/switch.rs`, `start_branch_switch` (`leased_documents_under`); `project_git/reopen.rs`, `reopen_project` | Edit |
| Restore of a recovery copy into a held document of any kind: a sheet, a board, a symbol or footprint file, a Component editor's row (asked by its library) or a project file. The copy is offered again | `autosave_recovery.rs`, `restore_loaded` | Edit |
| History-panel Restore of a held document, before the restore is armed or the file is written | `document_files/history.rs`, `handle_history_restore_clicked` | Edit |
| A child sheet an agent's `sync_sheet_entries direction=to_sheet` writes, which the edit list does not name | `agent_edits/joined.rs`, `join_agent_step` | Edit |
| A block diagram (#3174): every edit from its tab (toolbar, canvas, Properties) and the `block_*` commands, its Undo and Redo (the tab, Ctrl+Z, the toast's Undo, `undo`/`redo document=`), applying the Re-sync review, a Re-sync landing in the tab, and a generate or applied regenerate that would write or merge into it. An edit that leaves the diagram as it was, and an undo or redo with no step to take, are not asked. A held diagram keeps its review open, and Properties keeps the typed text. A generate or regenerate is asked when it starts, and a Re-sync again when it lands in the tab; a hold taken while a generate or an applied regenerate of a diagram that is not open is running does not stop its write of the file | `block_diagram/edit.rs`, `edit_block_diagram` and `try_step_block_diagram`; `block_diagram/review.rs`, `apply_review`; `block_diagram_sync/tab_merge.rs`, `merge_into_tab`; `block_diagram_sync/operands.rs`, `block_diagram_sync_job` | Edit, Undo, Redo |

Every function that writes a project file is listed in
`crates/signex-app/src/app/project_file_writers_tests.rs` with the function
that asks the hook for it, or with the reason it is exempt; a source scan
fails the tests when a writer is missing from that list. Every function that
moves a block diagram's history or writes its file is listed the same way in
`crates/signex-app/src/app/block_diagram_writers_tests.rs`. No block diagram
path writes a project file (a diagram is not listed in `.snxprj`).

Load-time repairs the app makes when a sheet opens go through the gateway,
so a held sheet opens as it is on disk.

## Document holders

`query_document_holders document=<id or path>` (#4147) is a read-only
catalog command (capability `read`, so its admission class is a read): it
says whether the document is editable here and, when it is not, what holds
it. It asks the facts an edit of the document meets, the way the edit asks
them, and changes nothing: no Messages line, no lease note.

```json
{"id": "…", "name": "power", "kind": "schematic", "loaded": true,
 "editable": false,
 "holders": [{"kind": "lease", "by": "acme_pdm", "reason": "Not changed: …"}]}
```

| `kind` | Source | Fields |
|---|---|---|
| `lease` | An installed extension's lease hook refuses an edit of the document: another editor's checkout or lock. Asked under the spelling the app holds the document by, as an edit asks it | `by` (the extension's name), `reason` (the edit's refusal line) |
| `newer_format` | A loaded sheet or board written by a newer format, which this build opens read-only | `format` (the token), `reason` |
| `read_only` | A loaded library device sheet (edited in its library), or a sheet whose symbol bodies wait for its project | `library` for a device sheet, `reason` |

A document that is not loaded is listed with `loaded: false`; its format is
not read until it opens, so only a lease can hold it then. From a command
client the document must belong to an open project, as for any request.

## Opening a document from a command client

From a command client, `open_document path=<absolute path>
[behind=true|false]` (#4147) opens an existing sheet or board of an open
project. The path is resolved as a `document` is: it must be a sheet or a
board the open project lists or holds, so a path with a `.` or `..`
segment, a path outside every open project, a file the project does not
list and a loose sheet are refused before anything is read. The open then
reads the resolved document's own path, never the client's spelling of it.
It never creates, saves or closes anything; the open runs the open path the
person's File ▸ Open runs, and its capability stays `read`, the admission
class of the catalog row.

`behind` defaults to `true` for a command client: the document loads with
its tab behind the person's tab, and the active tab, the view, the
selection, the text being typed and focus stay as they are. Another
spelling of a document the app holds (letter case on a volume that folds
it) is that document. A document that already has a tab is left where it
is. A board or a sheet parked by its closed dirty tab gets its tab back
behind, nothing read. `behind=false` brings the document to the front, as
the person's open does.

A sheet opened behind skips the Library Updates scan, which may open a
dialog; the library drift check still runs. The Library Updates offer for
that sheet comes when one of its libraries mounts or the sheet is opened
again after its tab closed, not when its tab is first shown.

The request answers `ran` once the read has started; the document appears
in `list_documents` as loaded when its read lands. A refusal before the
read is the request's `refused` reason; a read that fails afterwards is a
Messages line. Neither raises the Open Failed card over the person's work.
On the command line and in a headless run `behind` defaults to `false`.

## Unreviewed work on close {#unreviewed-work}

`Extension::unreviewed_work_later(&self, closing: &Closing, reply: UnreviewedWorkReply)`
is asked when a project closes and when the application quits (#3897,
#4149). `Closing::Project { name, folder, .. }` names the closing project;
`Closing::App` is a quit. `Closing` and its `Project` variant are
`#[non_exhaustive]`, so a match needs a `_` arm and a `..` in the project
pattern.
The extension answers with `reply.send(answer)`, before the hook returns or
later: `Some(UnreviewedWork::new(reason))` says it holds work the person
has not reviewed, `None` that it holds none. The reason is a short line
("3 suggested edits on Power.snxsch"), of which the first line is shown,
cut at 160 characters. `UnreviewedWorkReply` is `Send`, so the extension
can keep it (behind a `Mutex`, since the hook has `&self`) and send it from
`Extension::update` or from a worker of its own once the answer is known.

- **One prompt, in the close prompt's place.** Every installed extension is
  asked, in install order. When one or more answer `Some`, the Close Project
  or Exit prompt opens on their reasons first, each beside its extension's
  name, with Close anyway (at the left), Cancel and Review. Nothing closes
  until the person picks one.
- **Close anyway always closes.** It waives the listed reasons and the close
  or quit goes on as if no extension had objected: unsaved edits are asked
  about next, in the same prompt, as always. The listed extensions are not
  asked again during that close, even when their reason would read
  differently now; a new close (a Close Project the person starts again, or
  a quit started after the last one ended without exiting) asks afresh.
- **Review** cancels the close or quit and sends each listed extension a
  `CloseReviewRequested` (the reason it gave, and whether it was a quit) in
  an `ExtensionMsg` addressed to the extension itself, so it can show the
  work. **Cancel** cancels and sends nothing.
- **An extension never blocks closing by itself.** It only answers; the
  person decides. An extension whose hook panics, whose reply is dropped
  unanswered, or whose answer comes more than 200 ms after the ask is
  ignored, the close goes on as if it had answered `None`, and Messages
  says so for a panic or a late answer.
- **The host waits at most 200 ms** (#4149). Answers sent before the hook
  returns are read at once. When one is still owed, the close waits for it
  off the update loop, through a `Task` with a 200 ms deadline from the
  ask; the application stays responsive meanwhile, and no prompt shows
  until the wait ends. An answer in time can still stop the close (the
  prompt opens on its reason); at the deadline the close goes on with the
  answers that came, and a reply sent after it is dropped. A second close
  of the same project, or a second quit, during the wait waits with it
  (the before-close Export Jobs do not run again). A wait whose answers
  never reach the application is taken as lost 5 s past the deadline, and
  the next close asks afresh.
- **Asked once per close.** An extension that answered `None`, or did not
  answer in time, is not asked again in the steps of the same close or
  quit (after Close anyway, Save All, a wait); a new close asks afresh.
- **`&self`, inside the update loop.** Never block in the hook: hand the
  reply to whatever knows the answer and return.
- **The synchronous hook is deprecated.** `Extension::unreviewed_work(&self,
  closing: &Closing) -> Option<UnreviewedWork>`, the version 1 hook, still
  works: the default `unreviewed_work_later` calls it and sends what it
  returns. It is unbounded: the host can ignore an answer that returns
  after 200 ms, but cannot stop a call that never returns, and the
  application waits with it. An extension that implements
  `unreviewed_work_later` is not asked through `unreviewed_work`.

## Catalog commands

An extension adds a command with one catalog row and one handler:

```rust
use signex_app::extension::{
    CommandFlags, CommandMetadata, Extension, ExtensionMsg, ExtensionPoints, Message,
};

static SAY_HELLO: CommandMetadata = CommandMetadata {
    id: "ext.sample.say_hello",
    category: "sample",
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};

#[derive(Debug)]
struct HelloSaid;

impl Extension for Sample {
    fn name(&self) -> &str {
        "sample"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let added = points.commands.add(&SAY_HELLO, |_args| Ok(HelloSaid));
        debug_assert!(added.is_ok(), "{added:?}");
    }

    fn update(&mut self, message: ExtensionMsg) -> iced::Task<Message> {
        if message.payload::<HelloSaid>().is_some() { /* ... */ }
        iced::Task::none()
    }
}
```

- **One command path.** A command runs through `dispatch_command`, as a
  built-in one does, from every surface that names it by id: a key binding,
  a menu row and a headless run (`Signex::dispatch_command_headless`). Each
  run writes its Command Log row. Its handler is called with the run's
  `CommandArgs` and returns the payload of the `ExtensionMsg` its
  extension's `update` then receives, or a `Translatable` reason, which is
  reported as `CommandOutcome::Disabled` and reaches no `update`.
- **The handler is UI-free.** It reads only the arguments, names no iced type
  and no GUI state; the core sees it with the row (ADR-0006). Work beyond
  making the message is the job of `update`, as for any other message.
- **Headless parity.** The row decides it, as for a built-in row: exactly one
  of `CommandFlags::GUI_ONLY` and `CommandFlags::RUNS_HEADLESS`. A headless
  run refuses a GUI-only command with the reason every headless surface
  gives (`` `<id>` only works in a window ``) and runs the other.
- **What `add` refuses**, with a `RegisterError`:
  - `ShadowsBuiltIn`: the id is a built-in id;
  - `NotOwned`: the id is not under the extension's own `ext.<name>.`
    prefix;
  - `InvalidId`: the `<command>` part is not one snake_case segment
    (`AppCommandId::new`);
  - `Duplicate`: the extension already added the id;
  - `HeadlessUndecided`: the flags set neither or both of `gui_only` and
    `runs_headless`;
  - `TakesOperands` and `MutatesDocument`: this version gives an extension
    command no operands and `mutates_doc = false` (see "Messages" for what
    its `update` may still send).

  A refused row is not added, and install then refuses the whole set with
  `InstallError::Refused`, naming the extension and the first refusal.
- **Ids.** `AppCommandId` accepts `ext.<name>.<command>` next to the built-in
  snake_case ids. Built-in ids never start with `ext.` (a test in
  `signex-commands` pins it) and stay locked by `scripts/catalog-ids.txt`;
  extension ids are never listed there. `Signex::command_metadata` finds a
  row of either kind.
- **Not on the agent socket.** The agent socket refuses every `ext.` id,
  installed or not, with "extension commands are not open to the agent
  socket in version 1".
- **The palette and the keyboard shortcuts.** An installed extension's
  command is listed in the command palette and in the keyboard shortcuts
  (the Preferences page and the Help sheet) as "<extension>: <label>", under
  its row's category, with its shortcut (`docs/DECISIONS.md`, 2026-11-25).
  It can be bound to a key like a built-in command: a custom profile's
  binding names the `ext.` id, the binding is saved under that id in
  `keyboard_shortcuts.toml`, and the key runs the command through
  `dispatch_command`. A binding to an extension command that no installed
  extension adds stays in its profile (the TOML parses ext ids) and is
  listed as "<id> (unavailable: extension not installed)"; its key does
  nothing.
- **Not listed elsewhere.** `docs/COMMANDS.md` and the `signex commands`
  output describe the Community build and list built-in commands only, and
  `signex-cli` installs no extension, so it refuses an `ext.` id as an
  unknown command.

### Behaviour changes

- `AppCommandId` now accepts `ext.<name>.<command>` ids. Where an id is read
  from a file (a keymap profile's TOML, a saved layout or any other saved
  data that holds a command id), such an id used to be refused when the file
  was parsed; it now parses, and is refused later as an unknown command when
  no installed extension added it. A malformed `ext.` id is still refused at
  parse, with a message that names the `ext.<name>.<command>` form.

## Walkthrough: an example extension

`crates/signex-app/tests/example_extension/extension.rs` is a whole
extension written against the public API only, as a binary built on
`signex-app` would write it; `crates/signex-app/tests/example_extension.rs`
drives it and runs under `cargo test --workspace`. It adds one dock panel,
one Tools menu row, one catalog command, an Active Bar row in the Text
group, a Start-screen section and a preference it saves with
`PreferenceValues::save`, and its tests drive each one through
`Signex::update`.

The extension names `signex_app` only through `signex_app::extension`: its
`Message`, `PanelPosition` and `MessageId` come from there too (#3086). The
test `the_example_names_only_extension_paths` reads the extension's source
and fails on any other `signex_app::` path, `signex_app::app` and
`signex_app::dock` among them. The driving code, which plays the user and
the window, reaches the rest of the crate.

**1. Name and ids.** The extension is named `example`, so each id it adds
is `ext.example.` and one snake_case segment: the panel key
`ext.example.notes` and the command `ext.example.say_hello`.

**2. The command's row and message.** The command is a `static`
`CommandMetadata` with no operands, `mutates_doc = false` and
`CommandFlags::RUNS_HEADLESS`, so it runs from a window and headless alike.
Its handler returns the past-tense payload `HelloSaid`.

**3. The panel.** `Notes` implements `ExtensionView`: `view` draws one
button whose press is `ExtensionMsg::for_view(owner, NOTES, NotesPressed)`,
and `update` counts the presses. The object is the panel's state.

**4. Its own messages.** `tests/example_extension/en-US.ftl` holds the
panel's title, the button's text, the command's label and the label and
help of its one preference, each under `ext-example-`. The ids are `const`
(`MessageId::extension`), so the command's `static` row names its label
directly.

**5. Registering.** `Extension::register` adds the message file, then the
panel, the command, the menu row and the preference:

```rust
points.messages.add("en-US", MESSAGES)?;
points.panels.add(NOTES, TITLE, PanelPosition::Right, notes)?;
points.commands.add(&SAY_HELLO_ROW, |_args| Ok(HelloSaid))?;
points.menu_rows.add_menu_row(MenuRoot::Tools, LABEL, SAY_HELLO)?;
points.preferences.add(GREETING, GREETING_LABEL, Some(GREETING_HELP), json!("hello"))?;
```

Its Preferences page names the preference "Greeting", with "The word the
example says hello with." under it.

A test installs the extension with `ExtensionHost::install` and hands the
host to `Signex::new()` through `with_extensions`; a binary passes the same
`Vec<Box<dyn Extension>>` to `launch::run`.

**6. Driving it.**

- *Open the panel.* `app.extensions().panel(NOTES)` gives its
  `ExtensionPanelKind`, titled "Notes" from the example's own file;
  `app.update(kind.open_message())` docks it in its home region, the right
  dock. A `Message::Extension` addressed to the
  panel's key reaches `Notes::update`, not the extension's own `update`.
  The test reads the extension's id off `app.extensions().ids()`, since
  outside the crate an id comes only from install.
- *Pick the menu row.* `menu_bar_model` built with
  `MenuContext::default().with_extension_rows(app.extensions().menu_rows())`
  in the app's language, the model the window draws, ends Tools with a
  separator and the row, "Say hello". The
  row's `MenuMessage::Command` is what a click sends; `app.update` runs the
  command through `dispatch_command`, and the extension receives `HelloSaid`.
- *Run the command from the extension.* On its own `HelloAsked` the
  extension's `update` returns
  `Task::done(Message::Menu(MenuMessage::Command(id)))`, and the command
  runs as the menu row's does.
- *Add a Start-screen section, an Active Bar row and a saved preference.*
  The section registers under `StartScreenSlot::HomeEnd`, and a message for
  its key reaches its own `update`. The Active Bar row (Text group) is
  picked with `Message::Pcb(PcbMsg::Bar(PcbBarMsg::CommandPicked(id)))` and
  runs the command. The extension keeps the `PreferenceValues` of
  `preferences_loaded`, saves with `values.save(GREETING, value)` and returns
  the `Task`; the `PreferenceSaved` that comes back reaches its `update`
  and the Preferences page shows the value. That test runs in the child
  process too, since the save writes `prefs.json`.
- *Run the command through the request path (the test driver's, not the
  extension's).*
  `run_command_request(RequestSurface::Gui { window: None }, request)`
  answers `RequestOutcome::Ran`. An id in the extension's namespace that it
  did not add is refused with `RefusalCause::NoSuchCommand`.
- *Run it headless.* In a child process with its own config root override
  (the override is process-wide), `Signex::boot_headless`, then
  `with_extensions`, then both `dispatch_command_headless` and
  `run_command_request(RequestSurface::Headless, request)` answer `Ran`.

## Card-style actions

An extension panel that shows a card-style action draws it with
`signex_widgets::cards::card_button(content, face, on_press, metrics)`
(#3888), the helper every card button of `signex_widgets::cards` is built
with, so its buttons look like the cards' own and do not drift.

- `face` is the variant, a `ButtonFace` the panel takes from the app's
  button kit: the `primary` face for the one main action, `secondary` for
  every other, `danger` for a stop or other destructive action (the three
  fields of `ButtonFaces`).
- `metrics` is `CardMetrics::from_text_size(body)`: the button is
  `CardMetrics::button_height` tall with `CardMetrics::button_pad_h` at
  each side, and `content` is centred upright in it.
- `on_press` is the message a press sends, as for any widget in the
  panel's view.

It is a widget, not an extension point: it registers nothing and does not
change `API_VERSION`. The tests in `crates/signex-widgets/tests/card_button.rs`
pin its size and press.

## Change sets

`signex_widgets::cards::change_set(rows, faces, tokens, body)` draws the
rows of the changes a turn made, each with a kind mark, its label and two
answers, Keep and Undo (or Keep removed and Restore). By default it looks as
it always did: the kind's glyph on a tinted square, Keep before Undo. Three
options, in `ChangeSetOptions` (every default is today's look), change what
a row draws; `change_set_with(rows, faces, tokens, body, options)` takes them:

- `kind_mark(KindMark::Sign)` draws the kind as its sign in the kind's
  colour, `+` added, `~` changed, `−` removed (`ChangeKind::sign`), with no
  square, in the width of the square so the rows keep their layout.
  `KindMark::Box` is the default. The `!` of an unverified change stays.
- `action_order(ActionOrder::UndoFirst)` puts Undo before Keep.
  `ActionOrder::KeepFirst` is the default. Each answer keeps its own
  message; only the places swap.
- `header_counts(true)` adds, to the header of each group, the number of
  changes of each kind it holds, `+8 ~1`, in the kinds' colours. A kind with
  none is left out. Groups come from
  `change_groups(groups, faces, tokens, body, options)`, one `ChangeGroup`
  per document: its title and its rows, with a hairline under the header
  and between groups. Without `header_counts` the header is the title
  alone; `change_set` has no header. `ChangeGroup::count_labels` and
  `counts_text` say what the header draws.

These are widgets and values, not extension points: they register nothing
and do not change `API_VERSION`. The tests in
`crates/signex-widgets/tests/change_set_press.rs` and the unit tests of
`signex_widgets::cards` pin the layout and the options.

## Sub-tabs

`signex_widgets::doc_tab_shell::SubTab` is one page of the sub-tab strip of a
document tab: its label, an optional trailing tag (`SubTab::tag`) and an
optional leading icon, `SubTab::icon(handle)`, an `iced::widget::svg::Handle`
like the one `kit::icon_chip` takes. The icon is one text size square, in
the sub-tab's ink, and sits the strip's inner gap before the label, so the
label moves right by the icon and the gap and keeps its place on the line.
A sub-tab with no icon is drawn as before. `SubTab::count(i18n, n)` adds a
count pill after the label and before any tag, one inner gap from each: the
count in the locale's digits, capped at "999+" as the chips cap it, in the
pill the tab chips draw a count in (`chips::count_pill`), at the badge
height. A sub-tab with no count has no pill. It is a widget, not an extension
point, and does not change `API_VERSION`.

## Input-method composition

`signex_widgets::composing_watch::ComposingWatch::new(editor, composing,
on_change)` wraps a text editor and sends `on_change(now)` when an input
method starts or stops composing text (a non-empty preedit composes; an empty
one, a commit and a close end it). The editor keeps that state to itself, so
a panel that sends on Enter uses it to hold the send back while a
composition lasts. `composing` is the state the panel last heard. The editor
sees every event unchanged. It is a widget, not an extension point, and does
not change `API_VERSION`; the unit tests in
`crates/signex-widgets/src/composing_watch.rs` pin it.

## Data table

`signex_widgets::data_table::data_table(table, tokens, scale)` draws a
read-only table (#4128): a header band over body rows, the rows in a
vertical scroller under a header that stays in place. `scale` is the
`TextScale` a view reads from `ViewContext::text_scale`; the sizes come from
it (`DataTableMetrics`) and the colours from the theme tokens
(`DataTableStyle`), so a panel sets no size or colour of its own.

- `DataTable::new(columns)` takes the columns; `DataTable::row(cells)` adds
  a body row. A row holds one cell per column: a short row ends in
  `Cell::Empty`, cells past the last column are dropped.
- `TableColumn::content(header)` is as wide as the widest of its header and
  cells, in the header and the rows alike. `TableColumn::fixed(header, ems)`
  is `ems` body text sizes wide (`ColumnWidth::Fixed`), so it follows the
  Text size preference; text too long for it ends in an ellipsis.
- `Cell::text(label)` is one line of text, `Cell::link(label, message)` is
  text in the link colour that sends `message` when pressed, and
  `Cell::pill(label, tone)` is a read-only pill in a `chips::ChipTone`,
  drawn by `chips::kind_chip`.

The table fills the room it is given; columns wider than it are cut at its
right edge. It is a widget, not an extension point, and does not change
`API_VERSION`; the unit tests in `crates/signex-widgets/src/data_table/`
pin its widths, presses and scrolling.

## Graphite kit pieces

An extension draws its lists, notices and choices with the app's own
Graphite kit (#3903), so it looks like the app and does not copy it. Each
module mirrors the application path it re-exports from and holds only the
items below; they are the application's own items, the same look and
behaviour:

- `signex_app::extension::kit::{callout, card, canvas_chip_shell, chip,
  ghost, icon_button_of, key_cap, preview_frame}`: at the kit's root, as the
  app names them: a one-line notice, a card, the canvas chip shell, a chip
  with an optional count, the ghost button face, an icon button, a key cap,
  and a captioned preview frame.
- `signex_app::extension::kit::icon_chip(tokens, i18n, glyph, label, count,
  is_on, on_press)`: the same chip with a monochrome glyph (an
  `iced::widget::svg::Handle`) before the label. The glyph is tinted with
  the chip's ink, so it follows the on, off and disabled colours of `chip`;
  the colours come from the one chip style of the kit, not from the caller.
  The pill is the same height as `chip`.
- `signex_app::extension::kit::floating_card(tokens)`: the container style
  of a card that floats over a view, the face the app's own menus and
  popovers wear: the raised fill inside a 1 px border at the card radius,
  with the floating shadow (#4190). Where `card` is the flat panel fill,
  this is the face for an extension's menus and popovers, so they match
  the app's beside them and follow a theme change with them. It is the
  app's `signex_app::kit::chrome_faces::strips::floating_card_face`.
- `signex_app::extension::kit::list_box::{list_box, status_pill,
  tone_pill}`: a list box of rows with dividers, the neutral status pill of
  a row, and a pill in a `PillTone`.
- `signex_app::extension::kit::row_button::style`: the face of a selectable
  row button (`style(tokens, selected)`), square (`DEFAULT_RADIUS`, 0).
  `style_with_radius(tokens, selected, radius)` is the same face with its
  fill's corners rounded to `radius` px; fills and inks are the same.
- `signex_app::extension::kit::canvas_legend::{canvas_legend, LegendRow,
  LegendGlyph}`: the canvas legend's cards (see "Canvas legend"), for an
  extension's own view: `canvas_legend(tokens, text_scale, rows)` stacks one
  card per `LegendRow` (its `glyph`, `text` and `ink`) in the bottom-left
  corner of the area it fills, the first on top, and takes no press.
  `LegendGlyph::Swatch` is the group mark's small dashed box,
  `LegendGlyph::Svg(handle)` a monochrome glyph tinted with the row's ink.
- `signex_app::extension::kit::callout::callout`: a one-line notice with
  its `DialogIcon`.
- `signex_app::extension::kit::canvas_chip_shell(tokens)`: the container
  style of the chrome that floats on a canvas at the chip radius, the shell
  of the canvas legend's cards: the raised fill inside the border hairline
  at the small radius (6 px), for `container(..).style(..)` (#4171). It
  is the app's `signex_app::kit::surface::canvas_chip_shell`.
- The card and the callout are thin wrappers over the shared widgets
  (#3879): the card is `signex_widgets::cards::card_with` at
  `CardWidth::Content` with the body ink, the callout is
  `signex_widgets::callout::callout` with the icon's glyph and tone. A panel
  that builds on `signex_widgets` directly draws the same card.
- `signex_app::extension::kit::segmented::{Segment, segmented}`: a
  segmented control and one of its options.
- `signex_app::extension::kit::check_pip::{PipMark, check_pip}`: a check
  pip, and its mark: on, mixed or off.
- `signex_app::extension::kit::button::{primary, secondary, danger}`: the
  app's button faces, the ones `card_button` takes (see above).
- `signex_app::extension::kit::button::{small, small_labelled}`: the small
  button face, and a small button with a label in a given face.
- `signex_app::extension::kit::button::small_primary`: the primary face
  (its fill and ink in every state) at the small button's corner radius,
  the main action beside small buttons (#4171). It is the app's
  `signex_app::kit::button::small_primary`.
- `signex_app::extension::kit::unit_field::unit_field`: a value field with
  its unit.
- `signex_app::extension::kit::form_face::checkbox_face`: the face of a
  form checkbox.
- `signex_app::extension::kit::button_faces::tab_close(tokens)`: the face
  of the editor tab's close button (#4125), the one the tab bar draws its
  cross with: no fill at rest, the theme's hover fill while hovered or
  pressed, at the small radius. An extension's own tab strip puts it on its
  close button so its tabs look like the editor's; a unit test of the tab
  bar checks every style value against the tab bar's own.
- `signex_app::extension::styles::{DialogIcon, PillTone}`: a notice's icon
  and a pill's tone.
- `signex_app::extension::styles::{TextScale, TypeScale, Spacing}`: the
  editor's text scale a view reads from `ViewContext::text_scale` (#4084),
  and its text-size and spacing steps.
- `signex_app::extension::project_thumbnail::sheet_canvas`: a sheet
  canvas's colours in a theme (`signex_types::theme::CanvasColors`).

They are widgets and style values, not extension points: they register
nothing. Adding them does not change `API_VERSION`.
`crates/signex-app/tests/extension_kit.rs` uses each one through its public
path.

## Versioning

`signex_app::extension::API_VERSION` is the version of this API. It goes up by
one in the release that changes the API in a way an extension written for the
previous version might not compile against, or might behave differently with.
Adding to the API (a new point, a new method with a default) does not raise it.
Each version has a section below, and the release's changelog names the
change.

`InstallError`, `MenuRoot` and `PcbBarGroup` are `#[non_exhaustive]`, like
the enums `signex_app::extension` defines itself (`StartScreenSlot`,
`RegisterError`, `EditKind`, `SelectedObject`, `NewProjectClosed`,
`TitleBarItemPart`, `SurfaceChrome`, `PanelChrome`, the canvas mark enums,
`PanelTabStrip`, `LegendIcon`,
`Requester`, `LibraryContent`, `WriteRefused`, `Closing`) and
`DocumentContent` and the kit's `LegendGlyph`, which it re-exports, so a
new variant is an addition: a `match` on one of them from another crate
needs a `_` arm, and one without it does not compile. (The repository has no
`compile_fail` doctest for this; the attribute is the guard.)

The application's own enums the API re-exports or names, the root `Message`,
`PanelPosition`, `SelectedKind`, `ItemRef`, `ViewedDocument`, `PrefNav`,
`PanelGroup`, `MenuMessage`, and the kit's `DialogIcon`, `PillTone` and
`PipMark` (#3903), are not (#3513): the application matches
them exhaustively across its own crates. The application adds variants to
them, so an extension that matches one gives the `match` a `_` arm.
`extension_api_doc::the_versioning_section_says_which_enums_are_exhaustive`
checks this paragraph against the source.

A new built-in command is a catalog addition and does not raise the version.
It cannot refuse an installed extension: install compares a command id whole
against the catalog, and an extension id starts with `ext.<name>.`, which no
built-in id does.

An extension that wants to fail its build on a version it was not written for
can check the constant at compile time:

```rust
const _: () = assert!(signex_app::extension::API_VERSION == 1);
```

## Changes by version

### v-next

Additions since version 1; none raises `API_VERSION`.

- `signex_widgets::data_table`: a read-only data table with text, link and
  pill cells, content or fixed column widths, and a header that stays in
  place over scrolling rows (#4128, see "Data table").
- The agent connections notice and the current values, an addition; none
  raises `API_VERSION`: the payload `AgentConnectionsChanged`, sent to every
  installed extension's `update` when "Allow agent connections" or its
  listener changes, `AgentConnections`, `ViewContext::agent_connections` and
  `ExtensionHost::agent_connections` (#4179, see "When agent connections
  change"). Both structs carry `#[non_exhaustive]`; no trait or existing
  signature changes.

### Version 1

- The `Extension` trait (`name`, `register`, `update`), `ExtensionId` (no
  public constructor), `ExtensionMsg`, `ExtensionHost`, `InstallError`, `launch::run`,
  `launch::run_with`, `Branding` (`Branding::new`) and `Signex::with_extensions`.
- Only `Message::Extension` of the root `Message` is versioned. `update` may
  send any `Message`, but a variant other than `Message::Extension` (and the
  items named in this list) can change in any release without a version bump.
- `Message::Extension`, routed to the owning extension alone.
- `ExtensionPoints` with seven points: catalog commands, dock panels,
  menu rows, Start-screen sections, preferences, message files and canvas
  marks.
- An extension's own `.ftl` files: `Messages::{add, id, prefix, files}`,
  `MessageId::extension`, `ExtensionMessages`, `RegisterError::InvalidMessages`,
  `I18n::has_message`; `Preferences::add` takes a label and an optional help
  message (`PreferenceTexts`, `Preferences::texts`,
  `RegisterError::ForeignMessage`)
  (`signex_i18n::{ExtensionMessages, ftl_entry_ids}`,
  `I18n::with_extension_messages`).
- Extension panels in the panel list and under View ▸ Extensions
  (`ExtensionHost::panels`, `MenuContext::with_extension_panels`,
  `MenuMessage::OpenExtensionPanel`, `PanelGroup::Extensions`); extension
  commands in the palette and the keyboard shortcuts
  (`ExtensionHost::command_names`, `keymap::ExtensionCommandNames`,
  `KeymapEditorModel::rows_in_with`, `build_sections_with`); a Preferences
  page per extension (`ExtensionHost::{preference_pages, preference_page,
  name_at}`, `PreferencePage`, `PrefNav::Extension`).
- Catalog commands: `CatalogCommands::add`, `ExtensionCommand`,
  `ExtensionHost::{command, commands}`, `Signex::command_metadata`, and
  `AppCommandId` accepting `ext.<name>.<command>`
  (`AppCommandId::{is_extension, extension_local}`,
  `signex_commands::{EXTENSION_ID_PREFIX, is_extension_id,
  is_extension_name}`, `is_extension_id` re-exported from
  `signex_app::extension`).
- Dock panels (`Panels::add`, `ExtensionPanelKind`, `PanelKind::Extension`),
  menu and Active Bar rows (`MenuRows::add_menu_row`, `add_active_bar_row`,
  `MenuRoot`), Start-screen sections (`StartScreenSections::add`,
  `StartScreenSlot::HomeEnd`) and preferences (`Preferences::add`,
  `PreferenceValues` with `owner` and `save`, `PreferenceSaved`); the
  `ExtensionView` trait and `ViewContext`; `ExtensionMsg::for_view`;
  `Extension::preferences_loaded`; `ExtensionHost::{panel, menu_rows,
  active_bar_rows, load_preferences}`.
- One refusal type for every point, `RegisterError` (with `NotRegistered`
  for a row whose command, or a saved preference whose key, was never
  added), and `InstallError::Refused`.
- `MenuContext::with_extension_rows`, so code outside the crate builds the
  menu model a window draws; and the example extension
  (`crates/signex-app/tests/example_extension.rs`).
- An extension runs a command by returning
  `Message::Menu(MenuMessage::Command(id))` from `update`, with
  `MenuMessage` and `AppCommandId` re-exported from `signex_app::extension`
  (#3513; the example's `HelloAsked` does it). The request path
  (`Signex::run_command_request` and its types) is for the surfaces of the
  application and its tests; it is not part of the extension contract (see
  "One request path").
- Canvas marks (#3068): `ExtensionPoints::canvas_marks`, `CanvasMarks::add`,
  `CanvasMarkLayer` with `set`, `clear` and `clear_all`, `CanvasMark`,
  `MarkAnchor`, `MarkStyle` and `MarkTone`. Added without raising the
  version.
- Canvas overlays: `ExtensionPoints::canvas_overlays`, `CanvasOverlays::add`,
  `CanvasOverlayLayer` with `set`, `clear` and `clear_all`, `CanvasOverlay`,
  `OverlayShape`, `OverlayStroke` and `OverlayPoint`,
  `ExtensionHost::extension_stopped` and `ViewerState::set_overlay`. Added
  without raising the version.
- Added within version 1 (an addition, so the version stays 1): full-window
  surfaces (`ExtensionPoints::full_window`, `FullWindowSurfaces::add`,
  `FullWindowSurfaceKind` with `enter_message` and `leave_message`,
  `ExtensionHost::full_window_surface`, `Signex::full_window_surface`,
  #3070) and the read-only document viewer (`document_viewer::{view,
  ViewedDocument, ViewerState, ViewerMsg, highlight_boxes}`, #3071).
- Added without raising the version: the title bar item point
  (`TitleBarItems`, `TitleBarView`, `RegisterError::SlotTaken`, #3072), the
  New Project step and Project Options section points (`NewProjectSteps`,
  `ProjectOptionsSections`, `ProjectDataView`, #3073) and extension project
  data in the `.snxprj` (`signex_types::project::ExtensionData`,
  `ProjectData::set_extension_data`, #3074).
- The document lease hook: `Extension::document_lease`, `EditRequest`,
  `EditKind` and `LeaseRefused` (#3076), with a default that grants every
  edit.
- Added within version 1 (an addition, so the version stays 1): the active
  context (`ExtensionContext`, `ActiveProject`, `FocusedDocument`,
  `DocumentKind`, `SelectedObject`, `ContextChanged`, `ViewContext::context`,
  `ExtensionHost::context`, and `SelectedItem`, `SelectedKind` and `ItemRef`
  re-exported, #3085), and `Message` and `PanelPosition` re-exported from
  `signex_app::extension` (#3086).
- Added within version 1 (an addition, so the version stays 1): the New
  Project step visibility hook (`NewProjectSteps::add_shown_when`), the
  draft in a step's view context (`NewProjectDraft`,
  `ViewContext::new_project`) and the `NewProjectClosed` message to the
  steps' extensions (#3889). A step added with `add` behaves as before.
- Added within version 1 (an addition, so the version stays 1): a
  Start-screen section can hide itself (`ExtensionView::is_hidden`, with a
  default that shows it), and the top-of-Home slot
  (`StartScreenSlot::HomeTop`, one row per extension, refused with
  `RegisterError::SlotTaken`, #3890). The text `SlotTaken` displays no longer
  names the title bar, since two slots now refuse with it.
- Added within version 1 (an addition, so the version stays 1): read-only
  access to the open documents for a view (`ViewContext::documents`,
  `DocumentReader` with `read` and `revision`, `DocumentSnapshot`,
  `DocumentContent`, #3891).
- Added within version 1 (an addition, so the version stays 1): a
  full-window surface's notice (`FullWindowSurfaceKind::notice_message`,
  #3892) and further title bar items per extension
  (`TitleBarItems::add_next` and `TitleBarItems::keys`, #3892). `add` and
  `key` behave as before.
- Added within version 1 (an addition, so the version stays 1): the
  Graphite kit pieces an extension draws with, under
  `signex_app::extension::{kit, styles, project_thumbnail}` (#3903; see
  "Graphite kit pieces").
- A behaviour change within version 1 (#4039): of the Preferences messages
  an extension's `Task` sends only opening the dialog and moving between its
  pages pass, no agent message passes, and a Preferences Save or a
  connection's mode does nothing while Preferences is closed (see "What
  `update` may not send").
- Added within version 1 (an addition, so the version stays 1): an
  extension asks the person to turn agent connections on
  (`extension::agent_connections_request`, `extension::requests`; #4039, see
  "Asking for agent connections").
- Added within version 1 (an addition, so the version stays 1): an
  extension hides its panel (`ExtensionPanelKind::close_message`), and its
  views read which panels and which full-window surface are on screen
  (`ViewContext::panel_shown`, `ViewContext::surface`; #4039).
- Added within version 1 (an addition, so the version stays 1): the edition
  label beside the title bar's mark (`Branding::with_edition`,
  `Branding::edition`, `menu_bar::approx_edition_width`,
  `menu_bar::approx_menu_bar_width_with_edition`, #4039; see "Edition
  label" under "Implementation notes"), and `menu_bar::view_with_edition`,
  the menu row with the label; `menu_bar::view` draws it without one, as
  before.
- Added within version 1 (an addition, so the version stays 1): title bar
  items sized to their content and split items
  (`TitleBarItems::{add_shaped, add_next_shaped, shape}`,
  `TitleBarItemShape` with `SQUARE`, `with_text`, `split`, `text` and
  `is_split`, `TitleBarBodyPressed`), and the keyboard path to an item's
  parts (`TitleBarItemInvoked` with `body`, `menu`, `key` and `part`,
  `TitleBarItemPart`), #4039; see "Items sized to their content, and split
  items". `add` and `add_next` behave as before.
- Added within version 1 (an addition, so the version stays 1): a title
  bar item and its popover read what is on screen, and a view reads only
  its own extension's panels (`ViewContext::panel_shown`, #4039).
- Added within version 1 (an addition, so the version stays 1):
  `TitleBarView::text` and `TitleBarView::is_hidden`, both with defaults
  that keep an item as before, and the re-export `extension::Localized`
  (#4039; see "Text and visibility that follow the context").
- Added within version 1 (an addition, so the version stays 1): the
  press-only item shape (`TitleBarItemShape::{press_only, is_press_only}`,
  #4039; see "Items sized to their content, and split items").
- Added within version 1 (an addition, so the version stays 1):
  `ExtensionPanelKind::toggle_message`, for the extension's own panels
  only, and `TitleBarView::is_on`, off by default (#4039; see "Dock panels"
  and "Text and visibility that follow the context").
- Added within version 1 (an addition, so the version stays 1): a split
  item's arrow label (`TitleBarItemShape::{with_menu_label, menu_label}`,
  #4039; see "Items sized to their content, and split items").
- Added within version 1 (an addition, so the version stays 1): a
  full-window surface without the header (`FullWindowSurfaces::add_with`,
  `SurfaceChrome`, `FullWindowSurfaceKind::chrome`, #4039; see "A surface
  without the header"). `add` behaves as before.
- Added within version 1 (an addition, so the version stays 1):
  `MarkTone::Success`; the default tone stays `Accent` (#4039; see "Canvas
  marks").
- Added within version 1 (an addition, so the version stays 1): a title
  bar item and its popover read the page the main window shows
  (`ViewContext::page`, `extension::Page` with `Home` and `Editor`; #4039,
  see "Views: panels and sections"). Every other view reads `Page::Editor`.
- Added within version 1 (an addition, so the version stays 1):
  `ExtensionView::escape`, `None` by default, which keeps Esc as before
  (#4039; see "Esc in a surface").
- Added within version 1 (an addition, so the version stays 1): a title
  bar item's minimum text (`TitleBarItemShape::{with_min_text, min_text}`,
  #4039; see "Items sized to their content, and split items").
- Added within version 1 (an addition, so the version stays 1): the
  editor's text scale, `ViewContext::text_scale`, and
  `extension::styles::{TextScale, TypeScale, Spacing}` (#4084; see "Views:
  panels and sections").
- Added within version 1 (an addition, so the version stays 1): whether a
  title bar item's popover is open, `ViewContext::item_open`, and the
  item's tooltip, `TitleBarView::tooltip` (#4039; see "Title bar item").
- Added within version 1 (an addition, so the version stays 1): a title
  bar control's width and shape (`TitleBarItemShape::{with_control_width,
  control_width, MIN_CONTROL_WIDTH, MAX_CONTROL_WIDTH, round, is_round,
  without_popover_padding, has_popover_padding}`, #4039; see "Title bar
  item").
- Added within version 1 (an addition, so the version stays 1): the kit's
  chip with an icon, `extension::kit::icon_chip` (#4090; see "Graphite kit
  pieces").
- Added within version 1 (an addition, so the version stays 1): a panel
  that draws its own header, `PanelChrome`,
  `ExtensionPanelKind::{with_chrome, chrome}`, and the header the panel
  gives, `ExtensionView::view_with_header`, `PanelHeader` and
  `ViewContext::own_header` (#4090; see "Dock panels").
- Added within version 1 (an addition, so the version stays 1): options of
  the change set, `cards::{ChangeSetOptions, KindMark, ActionOrder,
  change_set_with}`, and change sets grouped by document, `cards::{ChangeGroup,
  change_groups}` (#4090; see "Change sets").
- Added within version 1 (an addition, so the version stays 1): a leading
  icon on a sub-tab, `SubTab::icon`, and a count pill after its label,
  `SubTab::count` (#4090; see "Sub-tabs").
- Added within version 1 (an addition, so the version stays 1): the status
  bar readout of a full-window surface, `ExtensionView::status_readout` and
  `StatusReadout` (#4109; see "Full-window surfaces").
- Added within version 1 (an addition, so the version stays 1): centring the
  document viewer on given bounds at a given zoom, `ViewerState::centre_on`,
  and the editor's opening zoom, `document_viewer::default_zoom` (#4090; see
  "Document viewer").

### v-next

Additions in the next release; none raises the version.

- The document viewer draws a library symbol and a footprint
  (`ViewedDocument::Symbol`, `ViewedDocument::Footprint`,
  `document_viewer::{PreviewFootprint, symbols_from_file_text,
  footprints_from_file_text}`, #4127; see "A library symbol or a
  footprint"). An extension that matches `ViewedDocument` already has a `_`
  arm (see "Versioning").
- The face of the editor tab's close button,
  `signex_app::extension::kit::button_faces::tab_close(tokens)` (#4125; see
  "Graphite kit pieces").
- The canvas legend's cards for an extension's own view,
  `signex_app::extension::kit::canvas_legend::{canvas_legend, LegendRow,
  LegendGlyph}`, and a row button with rounded corners,
  `kit::row_button::{style_with_radius, DEFAULT_RADIUS}`; `style` stays
  square (see "Graphite kit pieces"). `LegendGlyph` is
  `#[non_exhaustive]`.
- Who started a request: `ExtensionMsg::requester`, `Requester` and the
  re-exported `PermissionClass` (#4045; see "Who asked"). Behaviour change:
  every `Message::Extension` an `update` returns now carries the requester
  that `update` ran for, so a message a command client's request led to is
  that client's when it comes back, also through several of the extension's
  own messages and from a deferred task. `agent_connections_request` sent
  from such a message is refused as one sent from the first `update`.
- Engine commands submitted to an open board as one undo step:
  `submit_board_commands`, `BoardCommandsRequest`, `BoardCommandsApplied`
  (#4045; see "Writing documents"). Sheets are not covered yet.
- A symbol or footprint document opened from content, its content replaced
  against a revision, and a save through the normal save path:
  `open_document_from_content`, `replace_document_content`, `save_document`,
  `LibraryContent`, `DocumentOpened`, `DocumentContentReplaced`,
  `DocumentSaved` (#4043; see "Writing documents").
- Why a write was refused: `WriteRefused` (#4043, #4045).
- A new part (symbol file, footprint file and binding row) added to a
  project library as one library write: `add_library_part`,
  `NewPartRequest`, `NewPart`, `LibraryPartAdded` (#4126; see "Adding a
  part to a library"). In `signex-library`, `LibraryAdapter::insert_part`
  (refused by default and by a read-only mount), `NewPartFiles` and
  `part_primitives`.
- Moving the view to objects of a sheet or a board, with Jump to's
  framing: `reveal_objects`, `ObjectsRevealed`, `RevealRefused` (#3896;
  see "Revealing objects").
- Ghost marks, where a removed object was: `MarkAnchor::Ghost` (#3896; see
  "Ghost marks"). `MarkAnchor` is `#[non_exhaustive]`, so an extension that
  matches it already has a `_` arm.
- Opening Project Options at one of the extension's own sections:
  `project_options_request` (#3902; see "Opening its own section").
- Being told when a save writes the extension's project data:
  `ProjectDataSaved` (#3901; see "When a save writes the data").
- The close and quit hook: `Extension::unreviewed_work` (a default method
  that holds nothing), `Closing`, `UnreviewedWork` and
  `CloseReviewRequested` (#3897; see "Unreviewed work on close").
- The deferred close and quit hook, `Extension::unreviewed_work_later`
  (a default method that answers what `unreviewed_work` returns), and
  `UnreviewedWorkReply` (#4149). The host waits for an owed answer at most
  200 ms, then the close goes on. `Extension::unreviewed_work` is
  `#[deprecated]`: an extension that implements it still builds, and only
  a call to it warns.
- The dock tab strip of a lone panel: `PanelTabStrip`,
  `ExtensionPanelKind::with_tab_strip` and `ExtensionPanelKind::tab_strip`
  (#4151; see "Dock panels"). The default, `PanelTabStrip::Always`, draws
  every region as before.
- Keys in a view: `ExtensionView::key_pressed` (a default method that
  leaves every key to the keymap) and `KeyPress` (#4151; see "Keys in a
  view").
- The group mark, `MarkStyle::Group`: a faint wash inside a dashed 1 px box
  around an object (#4150; see "Canvas marks"). `MarkStyle` is
  `#[non_exhaustive]`, so an extension that matches it already has a `_`
  arm.
- The canvas legend, one per extension in a canvas's bottom-left corner:
  `ExtensionPoints::canvas_legend`, `CanvasLegends`, `CanvasLegendSlot`,
  `CanvasLegend`, `LegendIcon` (#4150; see "Canvas legend").
- The document viewer's review tint alpha:
  `ViewerState::set_highlight_tint_alpha` and `highlight_tint_alpha`
  (#4150; see "Document viewer"). Behaviour change: the
  `HighlightStyle::AwaitingReview` outline is 1 px wide, was 2 px; its tint
  stays 0.35 until the alpha is set.
- A panel's preferred side dock width, in body text sizes:
  `ExtensionPanelKind::with_preferred_width_em` and
  `ExtensionPanelKind::preferred_width_em` (#4152; see "Dock panels"). A
  panel that asks none opens its side as before.
- A command client opens a sheet or a board of the open project with
  `open_document path=<path> [behind=…]`, behind the person's tab by
  default, and asks what holds a document with `query_document_holders`
  (#4147; see "Opening a document from a command client" and "Document
  holders"). Behaviour change: `open_document` is no longer refused for a
  command client, and the catalog row gains the optional `behind` operand.
- One mark on several objects, `MarkAnchor::Objects(ids)`: one box around
  all of them (see "Canvas marks"). `MarkAnchor` is `#[non_exhaustive]`,
  so an extension that matches it already has a `_` arm. Behaviour change:
  `MarkAnchor` is no longer `Copy` (it is `Clone`), since the new anchor
  holds a list; an anchor used twice is cloned.
- Behaviour change: a `Badge` mark's label is the theme's on-accent ink
  (`primary_ink`), which reads on the pill's strong fill; it was the accent
  text ink, copper on the copper pill. A canvas overlay pointer's label
  takes the same ink.
- The document viewer's review group, `HighlightStyle::ReviewGroup`, the
  highlight ink, `ViewerState::set_highlight_ink` and `highlight_ink`, and
  `ViewerState::set_text_scale` (see "Document viewer"). The defaults draw
  as before.
- A title bar popover of menu rows, padded 4 px:
  `TitleBarItemShape::{with_menu_popover, is_menu_popover}` (#4171; see
  "Title bar item"). The padded and the bare card keep their padding.
  Behaviour change: every title bar popover card is the raised fill at the
  card radius (10 px, was the dialog card's paper fill at 12 px), its top
  34 px from the window's top (was 2 px below the 38 px bar); an item with
  its text is the text plus 35 px wide (was plus 36.73), its icon 8 px
  from the frame and 5 px from the text; a split item's arrow is 23 px
  wide (was 16) with a 14 px chevron; a framed item that is on has no
  outline.
- The document viewer's highlight tone, `ViewerState::set_highlight_tone`
  and `highlight_tone` (#4171; see "Document viewer"): the theme's ink of a
  `MarkTone`, worked out when the highlights are drawn. A set ink wins;
  with neither, the selection colour as before.
- `signex_app::extension::kit::canvas_chip_shell`, the canvas chip shell,
  at the kit's root next to `card` and `callout` (#4171; see "Graphite kit
  pieces").
- `signex_app::extension::kit::button::small_primary`, the small primary
  button face, beside `primary`, `secondary` and `danger` (#4171; see
  "Graphite kit pieces").
- The document viewer decides the theme of its highlight tone, its overlays
  and a board's ground by the luminance of the canvas paper (#4171; see
  "Document viewer"). Behaviour change: a dark paper that is not the
  Graphite Dark paper now takes the dark theme's inks; before, only the
  Graphite Dark paper did.
- Being told a full-window surface stopped being on screen:
  `FullWindowSurfaceLeft` (#4178; see "Full-window surfaces").
- Behaviour change: a plain document viewer (`SheetStyle::Plain`) draws its
  grid over the whole viewer, aligned to the paper, and no paper fill or
  border; a framed sheet is unchanged (#4188; see "Document viewer").
- Behaviour change: a `Group` mark on the schematic canvas and a
  `HighlightStyle::ReviewGroup` highlight on a viewed sheet or board draw
  their wash under the drawing, the dashed line still over it; group boxes
  of one ink are one area, one wash and one dashed line around the boxes
  that meet, on the board canvas too, where the wash stays over the
  content. A viewed library footprint keeps the wash over it (#4189; see
  "Canvas marks" and "Document viewer"). No API type changes.
- `signex_app::extension::kit::floating_card`, the floating card face of
  the app's menus and popovers, at the kit's root next to `card` (#4190;
  see "Graphite kit pieces").
- Behaviour change: on a narrow sheet or board canvas, the canvas legend
  keeps clear of the zoom pill and the Home button, its long rows wrapped,
  or stacks above them when there is no room beside them; a wide canvas
  and a canvas with no zoom pill are unchanged (#4191; see "Canvas
  legend").

## Implementation notes (version 1 defaults)

What version 1 does where the decisions above leave a choice. Each is the
conservative default; a later version may change it, under the versioning
rule.

- **Stability.** Version 1 promises the versioning rule above and nothing
  more.
- **What an extension can read.** `update` receives only its own message,
  `ContextChanged` among them. An extension reads the active context (the
  active project, the document in front and its selection, as ids; see "The
  active context") and, through the read-only catalog commands, a document by
  its id; no other application state. A step or section reads only its own
  extension's project data.
- **Which context.** The project is the one the table under "The active
  context" names, the document is the main window's front tab (not a tile
  pane or a window of its own), and only a schematic sheet's and a board's
  selections are reported. While the front document belongs to no open
  project, or no tab is open and no project is active, the whole context is
  empty.
- **Boot work.** Install returns no `Task`, so an extension starts no
  background work at boot.
- **Headless runs.** `headless::boot_headless` and `signex-cli` install no
  extension; a headless caller installs a set with `with_extensions`.
- **Bench mode.** The pan/zoom bench (`SIGNEX_BENCH_PAN_ZOOM`) installs the
  binary's extensions too.
- **Install order.** Extensions register in the order the binary lists them,
  and their rows, panels, sections and pages appear in that order; an
  addition carries no position of its own.
- **Name rules.** A name is a lowercase ASCII identifier; no name is
  reserved.
- **Which bars.** Rows go to the end of a root menu and of a PCB Active Bar
  tool group's dropdown. A group with one row of its own (Text) gets its
  dropdown once an extension adds a row, so the row is reachable; the
  schematic Active Bar and the context menus take no rows.
- **Slots.** The Start screen has two slots, both on Home: one row per
  extension at its top, above the hero, and sections at its end (#3890).
- **Kept keys and workspace layouts.** Applying a workspace layout replaces
  the dock, so the keys the old arrangement kept are not carried over; a
  layout saved while keys were kept keeps them.
- **Preference pages are read-only.** An extension's page shows its values;
  the extension changes them with `PreferenceValues::save`.
- **A preference's label is checked by namespace, not by file.** Install
  refuses a label or help outside `ext-<name>-`; an id in the namespace that
  the extension's files lack is accepted and shows as the key (a help: not
  at all).
- **`if_revision` in `signex-cli`.** Only the agent socket takes
  `if_revision`; the `signex-cli` request line does not.
- **One revision.** `if_revision` checks the one document named by
  `document`; `apply_edits` keeps its own `expect_revisions` for more.
- **A revision refusal writes no journal line**, because nothing ran.
- **The GUI's revision refusal.** No GUI surface sets `if_revision`; a GUI
  refusal for the revision would add no Command Log row and log no Messages
  line.
- **A command id is compared whole against the catalog.** `undo` is
  refused; `ext.sample.undo` is not, so a built-in command added later never
  refuses an installed extension at launch. The palette and the Command Log
  show an extension command as `<extension>: <label>`, which keeps the two
  names apart.
- **Operands and document access.** An extension command takes no operands
  and is registered with `mutates_doc = false`. That is a rule about the
  command's row, not a fence: the `Task` its `update` returns may send any
  root `Message`, `Message::Edit(EditMsg::DeleteSelected)` among them, and
  the application runs it as it runs one from a menu (see "Messages").
- **Enablement.** A row's `enable` predicate is carried, not evaluated, as for
  every built-in row.
- **Extension commands on the agent socket** are refused.
- **Product name.** A binary names itself by launching through
  `signex_app::launch::run_with(Branding::new("Acme EDA", "acme-eda"), extensions)`
  instead of `run`. The product name replaces the `-brand-name` catalog term,
  so the window title, the macOS app menu, dialog titles such as Quit and
  Exit, About and the catalog messages that name the app show it
  (`every_en_us_value_names_the_app_through_the_brand_term` holds the
  catalog to it). The file family's name ("a { -brand-name } document") and
  the built-in title block's name ("{ -brand-name } default") take the
  product name too. Only the `~/Signex/Libraries` folder the code makes
  stays spelled out, because the code makes that folder under that fixed
  name; it is the one entry in `UNBRANDED` (DECISIONS, 2026-12-05, #3513).
  English-only lines written in Rust (some Messages reasons, the agent
  client's errors, file metadata) are not catalog messages and still say
  Signex. It also names the
  app in the first log line, About's copied version block and the
  read-only-document warning. The binary name is what `--help`, `--version`
  and the `[name]` prefix of a refused launch show. `run(extensions)` keeps
  the Signex defaults. A blank name falls back to the default. An extension's
  messages cannot define `-brand-name`: registration refuses it, and the
  launch's product name is the only override.
- **Edition label.** `Branding::with_edition(label)` names
  a short label the title bar draws right of the mark, before the first menu
  root, at the caption size, semibold, in the theme's secondary ink
  (`text_secondary`), so it reads in the light and the dark theme alike
  (#4039). It is drawn as an outlined mark: a 1 px outline in the theme's
  `line_strong`, a 4 px radius, padded 0 5 px, as tall as its text. Every
  edition label looks so; there is no style to choose. `Branding::edition` returns it. A blank label sets none, and
  without one the title bar is the built-in one, pixel for pixel. The label
  is not a catalog message: it is shown as given, in every language. The
  search field counts the label as part of the menu row
  (`menu_bar::approx_menu_bar_width_with_edition`), so it never slides under
  it. Where the macOS system menu bar carries the menus, the in-window row,
  mark and label included, is not drawn.
