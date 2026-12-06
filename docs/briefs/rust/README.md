# Rust, app and packaging briefs

The briefs for the Rust side of Remix Builder: the crates, the `remix` command line, the Lintel app and the packages. Each `WP-RMX-<n>.md` is one builder's whole brief; this page holds what they share — the order, who may run beside whom, the rules every builder follows, and the interface contracts (crate APIs, the engine boundary, events, error codes, exit codes and the exact JSON of `--json`). Owner calls still open and the contradictions with `SPEC.md` and `docs/` are in [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md).

Written on 2026-12-05 against `main` at `f397128`, under four owner directives that override the docs where they conflict:

1. **One repository for the whole builder.** A new Python engine lives in this repository under `engine/` (designed by the engine planner); `rl` from reactos-liminal is retired. The Rust side spawns the engine from this repository. The boundary stays the documented one: a command line, the `--events` JSON-lines protocol and a schema document equivalent to `rl schema --json`.
2. **The base is the Afterglow Remaster** built from source (the fork at `/mnt/games/afterglow-for-reactos`, branch `afterglow/0.4.16`). A locally built disc is the proxy until a release exists. The typography and Porchlight proposals stay undecided and are reached only through the schema.
3. **The finish line is packaging (WP-RMX-13), ready for Quill to adopt**: Quill's try-me page should run a custom remix of the Remaster. "The Quill contract" below is what the Rust side exposes for that.
4. **Disk.** Heavy scratch goes under `/mnt/games/scratch/remix-builder` (about 122 GB free); `/home` has about 48 GB. The app builds only locally against Lintel by path.

## Packages and order

| Package | Plain name | Brief | Estimate | Starts after |
|---|---|---|---|---|
| WP-RMX-5 | Rust workspace and the remix folder | [WP-RMX-5.md](WP-RMX-5.md) | 3.5 builder-days | now |
| WP-RMX-8 | Preview and wallpaper conversion | [WP-RMX-8.md](WP-RMX-8.md) | 2 days | now (the CLI wiring after WP-RMX-5 merges) |
| WP-RMX-4b | Licence package checker | [WP-RMX-4b.md](WP-RMX-4b.md) | 2 days | now |
| WP-RMX-17 | Licence manager and packaged sources | [WP-RMX-17.md](WP-RMX-17.md) | 3 days | WP-RMX-5; WP-RMX-4b for `licences check` |
| WP-RMX-7 | Build driver | [WP-RMX-7.md](WP-RMX-7.md) | 3 days | WP-RMX-5 |
| WP-RMX-6 | Patterns | [WP-RMX-6.md](WP-RMX-6.md) | 0.5 day | WP-RMX-5; the engine's schema for the resolve test |
| WP-RMX-10 | App shell and editing screens | [WP-RMX-10.md](WP-RMX-10.md) | 5 days | WP-RMX-5 and WP-RMX-8 |
| WP-RMX-11 | Licence manager, build and result screens | [WP-RMX-11.md](WP-RMX-11.md) | 4 days | WP-RMX-10, WP-RMX-7, WP-RMX-17 |
| WP-RMX-12 | Accessibility, keyboard and locales pass | [WP-RMX-12.md](WP-RMX-12.md) | 2 days | WP-RMX-10 and WP-RMX-11 |
| WP-RMX-13 | Packaging | [WP-RMX-13.md](WP-RMX-13.md) | 2.5 days | WP-RMX-7 (CLI bundle); WP-RMX-11 (app bundle) |

About 27.5 builder-days in all, plus about half a day of lead review per package.

### Dependency graph

```text
WP-RMX-5 ──┬──────────────► WP-RMX-17 ──┐
           ├──────────────► WP-RMX-7 ───┼──► WP-RMX-11 ──► WP-RMX-12
           ├──► WP-RMX-6               │        ▲
           └──┬───────────► WP-RMX-10 ──┴────────┘
WP-RMX-8 ─────┘ (CLI wiring after 5)      WP-RMX-7 ──► WP-RMX-13 (CLI bundle) ◄── WP-RMX-11 (app bundle)
WP-RMX-4b ────────────────► WP-RMX-17 (licences check), WP-RMX-7 (build check)

Engine packages (engine planner) feed: schema → WP-RMX-5's drift check and WP-RMX-6's resolve test;
remix-iso and remix-verify → WP-RMX-7's end-to-end run (a fake engine stands in until then);
inventory and sources.json → WP-RMX-4b and WP-RMX-17 goldens (fixtures stand in until then).
```

### Who may run together (at most three builders)

| Wave | Builders | Why they do not collide |
|---|---|---|
| 1 | WP-RMX-5, WP-RMX-8 (crate only), WP-RMX-4b | three different crates; only WP-RMX-5 touches `remix-cli`, the root `Cargo.toml` and `Cargo.lock` |
| 2 | WP-RMX-7, WP-RMX-17, WP-RMX-8 (CLI wiring, about an hour) | each owns its own `crates/remix-cli/src/cmd/*.rs` files and one line of the dispatch table; new crates were stubbed by WP-RMX-5 |
| 3 | WP-RMX-6, WP-RMX-10 | `patterns/` against `apps/remix-app/`; WP-RMX-6 is short, so a third slot stays free for an engine package |
| 4 | WP-RMX-11 | owns the S7 to S9 modules and the D4 to D6 dialogs; WP-RMX-10 must be merged |
| 5 | WP-RMX-12, WP-RMX-13 | the app's focus, shortcut and catalogue checks against `packaging/` and a new workflow |

Never together: WP-RMX-10 with WP-RMX-11 or WP-RMX-12 (one app), WP-RMX-7 with anything that edits `crates/remix-events` (WP-RMX-7 owns it after WP-RMX-5 hands it over), two packages that both add crates to the root `Cargo.toml`.

## Rules for every Rust builder

These hold in every brief; a brief only adds to them.

- **Read first:** `AGENTS.md`, `SPEC.md`, this page, your brief, and the docs your brief names. `AGENTS.md` wins on style: Canadian English, real em dashes, sentence case, no hard-wrapped markdown prose, SPDX header on every source, script, TOML, YAML and SVG file, hard tabs (`rustfmt.toml`), Conventional Commits written to a file and committed with `git commit -F`, never `git add -A`, never push.
- **Worktree.** One per package, at `~/source/worktrees/remix-builder/wp-rmx-<n>`, branch `feat/wp-rmx-<n>-<topic>` (or `docs/`, `build/`). Remove it with `git worktree remove` and `git worktree prune` once merged.
- **Target folder.** Three builders on one `target/` block each other on Cargo's lock, and `/home` is short of space, so each builder sets `CARGO_TARGET_DIR=/mnt/games/scratch/remix-builder/target/wp-rmx-<n>` (it overrides `apps/remix-app/.cargo/config.toml` too). Delete it when the package merges. Say so in the report (house rule: say what you redirected and why).
- **Scratch.** Small, short-lived test files in the test's own temporary folder (`tempfile`). Anything over about 100 MB, or kept after the session, under `/mnt/games/scratch/remix-builder/<package>/`. Never write into `~` or the repository outside your owned paths. A build of a real disc uses `REMIX_WORK=/mnt/games/scratch/remix-builder/work`.
- **Prefer `cargo check`.** Build only what the tests need.
- **Tests run capped.** Compile uncapped, then run capped, so the compiler's address-space reservations do not trip the limit:

	```sh
	export CARGO_TARGET_DIR=/mnt/games/scratch/remix-builder/target/wp-rmx-<n>
	cargo fmt --all -- --check
	timeout 1800 cargo clippy --workspace --all-targets --locked -- -D warnings
	timeout 1800 cargo test --workspace --locked --no-run
	( ulimit -v 4000000; timeout 900 cargo test --workspace --locked )
	bash scripts/check-headers.sh
	docker run --rm -v "$PWD:/workdir" davidanson/markdownlint-cli2:v0.17.2 "**/*.md"
	python3 scripts/check-ids.py && python3 -m unittest discover -s scripts/tests
	```

	The app adds `cargo check --manifest-path apps/remix-app/Cargo.toml` and its own tests (WP-RMX-10). `cargo-nextest` is installed but CI runs `cargo test` (RMX-56); do not switch.
- **No unsafe.** The workspace forbids `unsafe_code`. Process groups use `std::os::unix::process::CommandExt::process_group` (safe); signals use the `nix` crate's safe `kill` and `killpg`; signal handling uses `signal-hook`; file locks use `std::fs::File::try_lock` (stable since 1.89).
- **No network in tests.** A test that needs HTTP runs a server on `127.0.0.1` inside the test.
- **Dependencies.** Add a crate only with a line in the commit body saying why. Prefer what the workspace already has (see "Shared dependencies" in [WP-RMX-5.md](WP-RMX-5.md)). Every dependency must build on Linux and Windows except the Unix-only process code, which sits behind `#[cfg(unix)]`.
- **Cargo.lock.** On a conflict after rebasing, take `main`'s lock and run `cargo check --workspace` once to add your own dependencies back; never hand-edit it.
- **Docs in the same change.** Update `SPEC.md` and the topic doc your behaviour touches; append decision rows at the end of `docs/decisions.md` after reserving ids with `scripts/next-id.sh RMX COUNT WP-RMX-<n>` (fetch first). Owner calls are recorded as `OWNER DECISION: question | default taken | where to swap`.
- **Evidence** goes to `~/Documents/Liminal HQ/Remix builder/WP-RMX-<n>/`, each file with a line in `README.md` there saying what it shows and what it does not verify.
- **Report** with: done, evidence, not verified, owner decisions, next. State exactly which commands ran.

## Shared touch points

The few files more than one package edits, and the rule for each.

| File | Rule |
|---|---|
| `Cargo.toml` (root) | WP-RMX-5 adds every crate the Rust packages need — `remix-events` and `remix-sources` as stubs — and the `[workspace.dependencies]` table. Later packages add dependencies only to their own crate's `Cargo.toml` (as `dep.workspace = true` when the workspace already lists it, else a direct version) |
| `crates/remix-cli/src/cmd/mod.rs` | The dispatch table: one row per command, made by WP-RMX-5. A package changes only its own commands' rows (`preview` WP-RMX-8; `licences` WP-RMX-17; `check`, `build`, `verify` WP-RMX-7) from `not_built` to its handler. A conflict here is one line |
| `crates/remix-cli/tests/cli.rs` | The scaffold's contract test. A package that makes a command work removes that command from the "not built yet" list and adds its own test file `tests/<command>.rs` |
| `errors/catalogue.toml` | WP-RMX-5 creates it with every code in "Error codes" below; afterwards only WP-RMX-7 edits it. Another package that needs a new code asks WP-RMX-7's builder or the lead, who appends it |
| `crates/remix-events` | Created by WP-RMX-5 (types only), owned by WP-RMX-7 from then on |
| `SPEC.md`, `docs/*.md` | Each package edits only the sections about its behaviour; `docs/decisions.md` rows are appended at the end (union merge) |

## The engine boundary

The engine is Python, in this repository, designed by the engine planner. **Everything in this section is the Rust side's proposal, to be matched by the engine planner's contract; a difference is resolved in the engine's favour and changed in one place, `crates/remix-cli/src/engine.rs` (WP-RMX-5).**

- **Name.** `remix-engine`, the Python package `remix_engine` in `engine/remix_engine/`.
- **Invocation.** `python3 -P -m remix_engine COMMAND [ARGS...]`, run with a controlled environment: `PYTHONPATH=<engine root>` (the folder holding `remix_engine/`), `PYTHONNOUSERSITE=1`, `PYTHONDONTWRITEBYTECODE=1`, `PYTHONUTF8=1`, `PYTHONSAFEPATH=1`. Not `-I`: isolated mode ignores `PYTHONPATH`.
- **Finding it**, first match wins: the `REMIX_ENGINE` environment variable (a JSON array, the argument vector before `COMMAND`, for tests and fakes: `["/path/to/fake-engine"]`); `REMIX_PYTHON` (the interpreter, default `python3`) with the engine root from `REMIX_ENGINE_ROOT`; the bundled copy at `<exe dir>/../share/remix-builder/engine` (WP-RMX-13); the repository's `engine/` found by walking up from the executable (a development build). None found is the error `engine.missing`.
- **Handshake.** Every spawn but `version` is preceded, once per `remix` process, by `version --json`; a `protocol` the Rust side does not know is `engine.protocol`.
- **Work folder.** `REMIX_WORK`, else `$XDG_CACHE_HOME/remix-builder`, else `~/.cache/remix-builder` (replaces `RL_WORK`). Passed to the engine as `--work DIR`. Kits live at `WORK/kits/<base iso sha256>/`; packaged sources at `WORK/sources/<sha256>` (WP-RMX-17).
- **Events transport.** `--events -`: the engine writes event lines on standard output and nothing else there; its human log goes to standard error. (`docs/events.md` says `--events FD`; passing a second descriptor from Rust needs `unsafe` or the `command-fds` crate. Standard output is the default here; see OPEN-QUESTIONS.)
- **Memory cap (RMX-33).** The Rust side wraps the engine in `systemd-run --user --scope --quiet -p MemoryMax=<cap>` when a user manager answers, and always passes `--memory-max BYTES` so the engine can set `RLIMIT_AS` on itself when it is not under a scope.

| Engine command | Used by | Standard output | Exit |
|---|---|---|---|
| `version --json` | every spawn's handshake, `remix doctor` | `{"v":1,"engine":"remix-engine","version":"0.1.0","protocol":1,"schema_sha256":"<hex>"}` | 0 |
| `doctor --json` | `remix doctor`, `remix check` | `{"v":1,"ready":true,"tools":[{"id":"gcab","found":true,"version":"1.6","pinned":"1.6","ok":true,"package":"gcab"}]}` | 0 even when not ready |
| `schema --json` | the drift check, `.remix/schema.sha256` | the schema document ("The schema document" below) | 0 |
| `explain --folder DIR --work W --json` | `remix explain`, `remix diff` | `{"v":1,"resolved":{…},"changes":[{"key":"appearance.scheme","text":"Uses the Ember colours"}],"payload":null}`; `payload` is `{"added":[{"path":…,"size":…,"sha256":…}],"changed":[…],"removed":[…]}` when the kit is in the work folder | 0, or 1 with one `error` line |
| `lock --folder DIR --work W` | `remix lock` | `{"v":1,"lock":"remix.lock.json","sha256":"<hex>"}` (the engine writes `DIR/remix.lock.json`) | 0 / 1 |
| `kit --iso FILE --out DIR --events -` | the build's `base` stage when no kit is cached | events | 0 / 1 |
| `remix-iso --folder DIR --prepared P --out STAGE --work W [--install-cd] [--offline] --memory-max B --events -` | `remix build` | events; the engine writes the disc, its payload manifest and the licence package's generated files into `STAGE` | 0 built, 1 failed, 130 cancelled |
| `remix-verify --folder DIR --build OUT --out OUT/test-boot --work W --memory-max B --events -` | `remix verify` | events | 0 / 1 / 130 |

`--prepared P` is a folder the Rust side fills before the engine runs: `P/wallpapers/<name>.bmp` (each `[[wallpapers.extra]]` converted by `remix-preview`, RMX-34) and `P/prepared.json` (`{"v":1,"wallpapers":[{"name":"Lake","source":"wallpapers/lake.jpg","bmp":"wallpapers/Lake.bmp","sha256":"<hex>"}]}`).

## The schema document

What the Rust side reads from `schema --json` and keeps as `schema/recipe-schema.json` (committed, drift-checked in CI once the engine has the command). `remix-model` embeds the committed copy, so the app never spawns the engine to edit. Proposed shape:

```json
{
	"v": 1,
	"schema": 1,
	"engine": {"name": "remix-engine", "version": "0.1.0"},
	"base_kinds": ["remaster"],
	"tables": ["base", "remix", "appearance", "wallpapers", "settings", "regional", "typography", "welcome", "components", "files", "shortcuts", "startup", "boot", "iso", "sources"],
	"keys": [
		{"key": "appearance.scheme", "type": "choice", "choices": ["dusk", "dusk-light", "ember", "ember-light", "aurora", "aurora-light", "graphite", "graphite-light", "indigo", "indigo-light"], "default": "dusk", "bases": ["remaster"], "status": "stable", "summary": "Colour scheme"},
		{"key": "iso.volume", "type": "string", "pattern": "^[A-Za-z0-9 _]{1,32}$", "status": "stable"},
		{"key": "typography.contrast", "type": "int", "min": 1000, "max": 2200, "default": 1400, "bases": ["remaster"], "status": "proposed"},
		{"key": "sources.include", "type": "list", "items": {"type": "string"}, "default": []},
		{"key": "shortcuts", "type": "table-list", "identity": "name", "fields": [
			{"key": "name", "type": "string", "required": true},
			{"key": "target", "type": "string", "required": true},
			{"key": "icon", "type": "path", "under": "icons"}
		]}
	]
}
```

- **Types:** `string` (optional `pattern`, `max_len`), `bool`, `int` (`min`, `max`), `choice` (`choices`), `list` (`items`), `path` (a path inside the remix folder, `under` naming the folder), `sha256`, `table-list` (an array of tables with `fields` and an `identity` field that names an entry for `remove`).
- **`bases`** lists the base kinds a key applies to; a key absent for the folder's `[base] kind` is refused (`key.base`) and hidden in the app. This is how typography and Porchlight stay behind the schema.
- **`status`** `proposed` keys are accepted only with `--allow-proposed` on the CLI and a Preferences switch in the app, so an undecided key cannot reach a folder by accident.
- **`tables`** is the canonical table order in `remix.toml`.

## Crate APIs

The public surface each crate must have. Builders may add to it, not change it, without the lead. Signatures are given in Rust; error types are `thiserror` enums with a `code(&self) -> &'static str` that returns a code from "Error codes".

### `remix-events` (WP-RMX-5 creates, WP-RMX-7 owns)

```rust
pub const PROTOCOL: u32 = 1;

pub struct Envelope { pub v: u32, pub event: Event }       // serialized flat: {"v":1,"kind":…,…}

pub enum Event {                                           // #[serde(tag = "kind", rename_all = "lowercase")]
	Stage { id: String, n: u32, of: u32, title: String },
	Progress { id: String, done: u64, total: u64, unit: Unit },          // Unit: Bytes | Files
	Log { level: Level, text: String, source: Source },                  // Level: Debug | Info; Source: Engine | Remix | Qemu
	Warning { code: String, text: String, subject: Option<String> },
	Error(ErrorEvent),
	Artefact { artefact: ArtefactKind, path: String, sha256: Option<String> },
	Done { outcome: Outcome, receipt: Option<String> },                  // Outcome: Built | Verified | Failed | Cancelled
	Result(ResultEvent),                                                 // one-shot commands' answer (below)
}

pub struct ErrorEvent {
	pub code: String, pub message: String,
	pub detail: Option<String>, pub subject: Option<String>,
	pub args: BTreeMap<String, String>,                     // the catalogue's {placeholders}
	#[serde(flatten)] pub extra: BTreeMap<String, serde_json::Value>,   // e.g. "command", "package" on not-built
}

pub struct ResultEvent { pub command: String, pub data: serde_json::Value }

pub enum ArtefactKind { Iso, Payload, Package, Log, Screenshot, Receipt, Kit, V86Parts, DiskImage }  // kebab-case on the wire

pub fn parse_line(line: &str) -> Result<Envelope, ProtocolError>;   // a larger v → ProtocolError::Version; unknown fields ignored
pub fn to_line(envelope: &Envelope) -> String;                        // compact JSON, no trailing newline, keys in declaration order
pub struct LineReader<R: BufRead> { … }                              // Iterator<Item = Result<Envelope, ProtocolError>>, keeps going after a bad line

pub mod catalogue {                                                 // errors/catalogue.toml, embedded with include_str!
	pub struct Entry { pub code: &'static str, pub title: String, pub what_to_do: String, pub exit: u8 }
	pub fn lookup(code: &str) -> Option<&'static Entry>;
	pub fn render(template: &str, args: &BTreeMap<String, String>) -> String;   // {name} substitution, unknown names left as is
}
```

### `remix-model` (WP-RMX-5)

```rust
pub mod layout;   // exists
pub mod recipe;   // exists: Distribution, Target, WallpaperFit; Scheme becomes schema-driven (see WP-RMX-5)
pub mod schema;   // Schema::embedded(), Schema::from_json(&str), Schema::sha256(), Schema::key(&str) -> Option<&KeySpec>
pub mod safe;     // SafetyContext { home, work, repository: Option<PathBuf>, base_isos: Vec<PathBuf> }; check_target(&Path, &SafetyContext) -> Result<(), Unsafe>
pub mod stage;    // StagedOut::begin(&RemixFolder) / path() / promote() / abandon(); recover(&RemixFolder)
pub mod journal;  // Journal { entries: Vec<JournalEntry> }; JournalEntry { argv: Vec<String>, sha256: BTreeMap<String,String> }; to_shell_lines()
pub mod patterns; // Pattern { id, title, summary, needs, recipe: toml_edit::DocumentMut }; all() -> Vec<Pattern>; find(&str)
pub mod lockfile; // BuildLock::acquire(&RemixFolder) -> Result<BuildLock, ModelError /* build.locked, with pid */>

pub struct RemixFolder { … }
impl RemixFolder {
	pub fn init(dir: &Path, pattern: &Pattern, base: BaseSpec, schema: &Schema, ctx: &SafetyContext) -> Result<Self, ModelError>;
	pub fn open(dir: &Path) -> Result<Self, ModelError>;                  // folder.not-remix when .remix/owned is absent
	pub fn root(&self) -> &Path;
	pub fn recipe_text(&self) -> &str;
	pub fn get(&self, key: &str) -> Option<toml_edit::Item>;
	pub fn base(&self) -> BaseSpec;
	pub fn transaction<T>(&mut self, argv: Vec<String>, f: impl FnOnce(&mut Tx) -> Result<T, ModelError>) -> Result<T, ModelError>;
	pub fn snapshot(&self) -> Snapshot;                                  // recipe, journal and touched files, for the app's undo
	pub fn restore(&mut self, snapshot: Snapshot) -> Result<(), ModelError>;
	pub fn journal(&self) -> Result<Journal, ModelError>;
	pub fn schema_drift(&self, schema: &Schema) -> bool;
}
impl Tx<'_> {                                                          // every edit goes through a transaction; one journal entry per transaction
	pub fn set(&mut self, key: &str, value: &str) -> Result<Change, ModelError>;
	pub fn unset(&mut self, key: &str) -> Result<Change, ModelError>;
	pub fn add_file(&mut self, src: &Path, dest: &str, component: Option<&str>) -> Result<Change, ModelError>;
	pub fn add_wallpaper(&mut self, image: &Path, name: &str, component: Option<&str>, default: bool) -> Result<Change, ModelError>;
	pub fn add_shortcut(&mut self, spec: ShortcutSpec) -> Result<Change, ModelError>;
	pub fn add_startup(&mut self, name: &str, command: &str) -> Result<Change, ModelError>;
	pub fn upsert_component(&mut self, spec: ComponentSpec) -> Result<Change, ModelError>;
	pub fn set_component_of(&mut self, dest_or_name: &str, component: Option<&str>) -> Result<Change, ModelError>;
	pub fn remove(&mut self, kind: ItemKind, name: &str) -> Result<Change, ModelError>;
}
pub enum BaseSpec { IsoPath { path: PathBuf, sha256: String }, Release { tag: String, iso_sha256: Option<String> } }   // plus kind: "remaster"
```

### `remix-licence` (WP-RMX-4b)

```rust
pub fn check(input: &PackageInput) -> Report;              // the LIC-* checks over a package folder
pub fn warnings(facts: &RecipeFacts, inventory: &Inventory) -> Vec<Finding>;   // the WARN-* set, usable before a build
pub struct PackageInput<'a> { pub package: &'a Path, pub disc_tree: Option<&'a Path>, pub disc_notices: Option<&'a Path>, pub facts: &'a RecipeFacts }
pub struct RecipeFacts { pub distribution: Distribution, pub contact: Option<String>, pub sources_include: Vec<String>, pub user_components: Vec<UserComponent>, pub user_files: Vec<UserFile> }
pub struct Report { pub failures: Vec<Finding>, pub warnings: Vec<Finding> }
pub struct Finding { pub code: &'static str, pub subject: String, pub text: String }
pub mod inventory;                                          // Inventory::from_json; the inventory.json types
```

`remix-licence` depends on no other workspace crate (RMX-35); `Distribution` is its own copy.

### `remix-sources` (WP-RMX-17)

```rust
pub struct Catalogue { pub sources: Vec<SourceEntry> }      // from the kit's sources.json
pub struct SourceEntry { pub id: String, pub name: String, pub url: Option<String>, pub sha256: Option<String>, pub size: Option<u64>, pub licence: String, pub covers: Vec<String>, pub note: Option<String> }
pub struct Cache { … }                                      // WORK/sources
pub enum CacheState { Fetched, Partial(u64), Missing, NotAvailable }
pub trait Transport { fn get(&self, url: &str, from: u64) -> Result<Box<dyn Read>, FetchError>; }
pub struct HttpTransport;                                   // the only type that opens a socket
pub struct Offline;                                         // returns download.refused, never connects
pub fn fetch(entry: &SourceEntry, cache: &Cache, transport: &dyn Transport, progress: &mut dyn FnMut(u64, u64), cancel: &AtomicBool) -> Result<PathBuf, FetchError>;
pub fn plan(include: &[&SourceEntry], cache: &Cache, free: u64) -> SizePlan;   // total, to_fetch, free_after
pub fn folder_tar(folder: &Path, out: &Path) -> Result<String, SourcesError>;   // reproducible remix-folder tar; returns its SHA-256
pub fn write_package_sources(include: &[&SourceEntry], cache: &Cache, folder_tar: Option<&Path>, licences_out: &Path) -> Result<SourceManifest, SourcesError>;
```

### `remix-preview` (WP-RMX-8)

```rust
pub fn convert_wallpaper(image: &[u8], size: (u32, u32), fit: Fit) -> Result<Vec<u8>, PreviewError>;   // a 24-bit BMP file's bytes
pub fn render_desktop(spec: &DesktopSpec, scale: u32) -> Result<RgbaImage, PreviewError>;
pub fn ico_frames(ico: &[u8]) -> Result<Vec<IconFrame>, PreviewError>;     // the 32 and 16 px frames
pub fn encode_png(image: &RgbaImage) -> Vec<u8>;                            // deterministic bytes
pub fn scheme_colours(id: &str) -> Option<&'static SchemeColours>;
```

## Error codes

`errors/catalogue.toml` holds every code with a title, a "what to do" with `{placeholders}`, and the exit code. The strings for the first sixteen are in [app-screens.md](../../app-screens.md), dialog D5; the builder of WP-RMX-5 writes the others in the same voice.

| Code | From | Exit | Meaning |
|---|---|---|---|
| `usage` | `remix` | 2 | The command line was wrong (only as JSON, with `--json`) |
| `not-built` | `remix` | 1 | The command is not built yet (RMX-55) |
| `folder.unsafe` | `remix-model` | 1 | A folder `remix` refuses to write (args `path`, `reason`) |
| `folder.not-remix` | `remix-model` | 1 | No `.remix/owned` here |
| `folder.not-empty` | `remix-model` | 1 | `init` into a folder with files and no marker |
| `pattern.unknown`, `pattern.needs` | `remix-model` | 1 | No such pattern; the pattern needs a feature this base lacks (`trim-on-disc`) |
| `key.unknown`, `key.invalid`, `key.base`, `key.proposed` | `remix-model` | 1 | Not in the schema; value refused (args `key`, `reason`); not offered for this base kind; proposed and `--allow-proposed` not given |
| `item.exists`, `item.missing` | `remix-model` | 1 | `add` of a name already there; `remove` of one that is not |
| `schema.drift` | `remix-model` | 1 | The folder was written against another schema; `remix lock` or the app's upgrade fixes it |
| `lock.drift` | `remix` | 1 | `remix.lock.json` does not match the recipe and files |
| `file.missing` | `remix` | 1 | A file in the recipe is not in the folder |
| `engine.missing`, `engine.protocol`, `engine.failed` | `remix` | 1 | No engine found; it speaks an unknown protocol or wrote a bad line; it exited without an `error` or `done` |
| `tool.missing`, `tool.version` | engine | 3 | A tool is absent or not its pinned version |
| `kvm.absent` | `remix` | 3 | No KVM; the test boot would take hours |
| `disk.space` | `remix` | 3 | Less than the floor free (RMX-32) |
| `memory.cap` | `remix` | 1 | The build ran out of its allowance |
| `base.missing`, `base.mismatch`, `kit.missing`, `guard.mismatch` | engine | 1 | The base disc or its kit is absent or not the one named; a disc file is not the published one |
| `licence.failed` | `remix-licence` | 1 | A `LIC-*` check failed (args `check`, `detail`) |
| `licence.package` | `remix-licence` | 1 | `remix licences check` was given a folder that is not a package |
| `sources.unfetched` | `remix` | 1 | An included source is not in the cache and downloads are off |
| `download.refused`, `download.mismatch`, `download.failed` | `remix-sources` | 1 | Offline; SHA-256 wrong (file deleted); network or server failure |
| `image.unreadable` | `remix-preview` | 1 | A wallpaper or icon could not be decoded |
| `build.locked` | `remix-model` | 1 | Another build holds this folder (args `pid`) |
| `build.none` | `remix` | 1 | `remix verify` with no build in `out/` |
| `boot.timeout`, `logon.failed` | engine | 1 | The test boot did not reach the desktop; the first-logon setup failed |

Engine codes are the engine planner's to confirm; any code the engine emits that is missing here is shown with the engine's own message (the app's `error.unknown`).

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success. `remix check` and `remix doctor`: ready |
| 1 | The command failed; with `--json`, the last line is an `error` object |
| 2 | The command line was wrong |
| 3 | Not ready: `remix doctor` or `remix check` found a host or folder problem a person must fix (a tool, KVM, disk space). Lets a CI job tell "fix the runner" from "fix the remix" |
| 130 | Cancelled (SIGINT or SIGTERM); with `--json` the last line is `done` with `outcome` `cancelled` |

Exit 3 and 130 are additions to RMX-55's contract, which keeps 0, 1 and 2 unchanged.

## The `--json` output

- **One-shot commands** (everything but `build`, `verify` and `licences fetch`) print zero or more `warning` lines, then exactly one `result` line on success or one `error` line on failure, then exit. Nothing else goes to standard output; people's text goes to standard error.
- **Streaming commands** (`build`, `verify`, `licences fetch`) print event lines and end with exactly one `done`. `--json` on them is the same as `--events`.
- Every line is one compact JSON object with `"v":1` first and `"kind"` second.

The `data` of each `result`:

| Command | `data` |
|---|---|
| `doctor` | `{"ready":true,"build_host":true,"engine":{"found":true,"argv":["python3","-P","-m","remix_engine"],"root":"/…/engine","version":"0.1.0","protocol":1},"tools":[{"id":"python","found":true,"version":"3.14.9","pinned":">=3.12","ok":true,"package":"python3"}],"kvm":{"present":true},"disk":[{"what":"work","path":"/…","mount":"/mnt/games","free_bytes":0,"needed_bytes":19327352832,"ok":true}],"memory":{"total_bytes":0,"cap_bytes":3221225472,"method":"systemd-run"}}` |
| `patterns` | `{"patterns":[{"id":"dark","title":"Dark","summary":"Graphite colours and the dark wallpapers only","needs":[],"available":true,"reason":null}]}` |
| `init` | `{"folder":"/abs/sunset","pattern":"dark","base":{"kind":"remaster","iso_path":"/…/afterglow.iso","iso_sha256":"<hex>"},"schema_sha256":"<hex>"}` |
| `set`, `unset`, `add`, `remove` | `{"journal":"remix set appearance.scheme ember","changes":[{"key":"appearance.scheme","before":"dusk","after":"ember"}],"files":[{"path":"wallpapers/lake.jpg","sha256":"<hex>","size":0}]}` |
| `explain` | the engine's `explain` object without `v` |
| `diff` | `{"recipe":[{"op":"set","key":"appearance.scheme","base":"dusk","remix":"ember"}],"files":{"added":[{"path":"…","size":0}],"changed":[],"removed":[],"base_bytes":0,"remix_bytes":0}}`; `files` is `null` until the kit is in the work folder |
| `lock` | `{"lock":"remix.lock.json","sha256":"<hex>","changed":true}` |
| `journal` | `{"entries":[{"n":1,"argv":["init",".","--pattern","dark","--base-iso","/…"],"line":"remix init . --pattern dark --base-iso /…"}]}` |
| `preview` | `{"out":"/abs/preview","files":[{"kind":"desktop","path":"desktop@1x.png","width":1024,"height":768,"sha256":"<hex>"},{"kind":"wallpaper","name":"Lake","path":"wallpaper-Lake.png"},{"kind":"icon","name":"Notepad","size":32,"path":"icon-Notepad-32.png"}]}` |
| `licences list` | `{"components":[{"id":"reactos","name":"…","licence":"GPL-2.0-or-later","origin":"reactos","source":"…","packaged":false,"shipped_by":"tool"}],"files":[{"dest":"C:\\Sunset\\TOOL.EXE","component":"sunset-tools","licence":"MIT","source_note":"included"}]}` (`files` only with `--files`) |
| `licences warnings` | `{"not_legal_advice":"…","warnings":[{"code":"WARN-UNDECLARED","subject":"files/Sunset/README.TXT","text":"…"}]}` (exit 0 always) |
| `licences sources` | `{"sources":[{"id":"reactos","name":"…","size":0,"url":"…","sha256":"<hex>","state":"missing","included":false}],"total_included_bytes":0,"free_bytes":0}` |
| `licences declare`, `undeclare`, `include`, `exclude` | as `set` |
| `licences check` | `{"package":"/abs/out/licences","failures":[],"warnings":[…]}` (exit 1 when `failures` is not empty) |
| `check` | `{"ready":true,"items":[{"id":"recipe_lock","state":"ready","code":null,"text":"Recipe and lock agree"}],"warnings":[…],"downloads":[{"id":"base","what":"Base disc and kit","url":"…","host":"github.com","size":0}],"estimate":{"build_minutes":3,"boot_minutes":12}}` |

The `done` of `build` and `verify` names `out/receipt.json`:

```json
{
	"v": 1,
	"remix": {"title": "Sunset", "version": "1", "folder": "/abs/sunset"},
	"outcome": "built",
	"started": "2026-12-05T14:00:00Z",
	"finished": "2026-12-05T14:03:31Z",
	"tools": {"remix": "0.1.0", "engine": {"name": "remix-engine", "version": "0.1.0", "protocol": 1}},
	"recipe_sha256": "<hex>",
	"lock_sha256": "<hex>",
	"base": {"kind": "remaster", "iso_sha256": "<hex>", "kit_sha256": "<hex>"},
	"target": "iso",
	"stages": [{"id": "folder", "title": "Check the folder", "seconds": 2.1}],
	"artefacts": [{"artefact": "iso", "path": "sunset.iso", "sha256": "<hex>", "size": 0}],
	"licences": {"failures": [], "warnings": [{"code": "WARN-CONTACT", "subject": "remix.contact"}], "sources_packaged": ["reactos"]},
	"host": {"os": "linux", "arch": "x86_64", "kvm": true}
}
```

## The Quill contract

What Quill (`liminal-hq-labs/quill`, checked out at `~/source/experiments/quill16`) needs to replace its `build-with-rl.sh` with the builder. Quill's tools are bash, Python run with `-I`, Bun and Rust; nothing there links a Rust library, so **the contract is the command line and its JSON, not a crate.** The library crates stay `publish = false`.

- **A remix folder committed in Quill** (say `site/try-reactos/remix/`): `remix.toml`, `remix.lock.json`, `.remix/`, and the small files; Quill's CI copies its own built programs into `files/` and runs `remix lock` before building.
- **Commands Quill's workflow calls:** `remix --json doctor` (exit 3 means the runner lacks a tool or KVM), `remix --json --dir D check`, `remix --dir D build --json` (event lines; the job summary reads the `done` and `out/receipt.json`), `remix --dir D explain --json`, `remix --dir D lock`.
- **Stable outputs:** the exit codes above, the event protocol at `v` 1, the `result` objects above, `out/receipt.json`, `out/SHA256SUMS`, and the artefact kinds. A change to any of them is a decision row and a protocol or schema version bump, never a silent edit.
- **Reproducible:** two builds of the same folder, base and engine give byte-identical artefacts other than `receipt.json` and `build.log` (the "byte-identical twice" gate).
- **A CLI bundle Quill can fetch:** `remix-cli-<version>-x86_64-linux.tar.gz` with the engine inside and a `SHA256SUMS` line (WP-RMX-13); host tools from apt on `ubuntu-24.04`. Published only on the owner's go.
- **Work folder override** (`REMIX_WORK`) and `--offline`, because Quill builds under `/mnt` on its runner.

**What Quill's try-me page needs that no brief here delivers:** the page boots v86 disk parts and a saved state, never an ISO, and QAGRR uses a trimmed base. That needs the `v86` target (WP-RMX-15) and trim on the disc (WP-RMX-14), both engine-heavy and both "later" in `docs/work-packages.md`. The Rust side here is ready for them: `remix.target` passes through to the engine, the `artefact` kinds include `v86-parts` and `disk-image`, and the receipt lists whatever artefacts the engine reports. See OPEN-QUESTIONS.
