# Progress

A phase log, newest first. Each entry says what is done, what is not verified, the owner decisions waiting, and what is next, so a fresh agent can resume from this file, [work-packages.md](work-packages.md) and [decisions.md](decisions.md).

## 2026-12-10 — `startmenu.remove_links`

### Done

- **A key for the stock Start menu entries (RMX-382, RMX-383).** `[trim]` cannot take "ReactOS Applications Manager" and "Wine Internet Explorer" out of the Start menu (`rapps.exe` and `iexplore.exe` are protected, and a trim that kept them left a dead Gecko browser item). `startmenu.remove_links` lists link names; the first logon deletes each from the Start menu Programs folders and Quick Launch, in the Python and the Rust engine (`remove-menu-link-NN` actions), with schema, parity cases, tests and docs.

### Not verified

- The live environment's Start menu (left as the disc has it).

## 2026-12-09 — `quill-contract/2` and `remix build` on the v86 pattern (WP-RB-1)

### Done

- **`--fork-commit` and `--notices` (RMX-377, RMX-378).** `build-v86.sh` makes the kit with the commit, refuses a kit that records another, and keeps the licence package in `--notices DIR`; `build-with-remix.sh` passes both on and takes the `AGQUILL.SCR` sum from `--ghostwriter-sha256`, Quill's vendored `SHA256SUMS` or `qagrr.toml`. `docs/quill.md` and INTERFACES.md say what changed; `scripts/tests/test_build_v86.py` covers it against a fake engine.
- **`remix build` on `quill-tryme` (RMX-379, RMX-380).** It stopped at "Finish the licence package" with six `LIC-MATCH` errors: the check compared the package with the base disc's notices, and the remix disc also holds each component's licence files (`<id>-<file>`). Then `remix-image` refused its output inside the stage. Both fixed with tests; `remix build` and `remix verify` complete on the alpha 1 disc.

### Not verified

- A hosted runner; Quill's own use of the options (WP-QL-2).

## 2026-12-09 — Small windows and layout (WP-RMX-10 QA batch D)

### Done

- **Every page reflows (RMX-370, RMX-371).** The content column follows the window, with a smallest window of 720 by 520. QA-11, with `ui::room`, `wrap_grid` for cards and two-column pages, stacked tables and label-above-control form rows. `small_windows.rs` draws every screen and tab at 900 by 600 and 720 by 520 and fails if anything reaches past the window or spills its text.
- **Keyboard shortcuts and Commands windows (RMX-372).** QA-16: sized to their lines, capped at 480 px and scrolling above the OK button.
- **QA-15, QA-18, QA-28 (RMX-373).** A page opens at its top, the error mark is `×`, no Check button beside "Checking…".
- **QA-21.** The Add licence buttons are one line and named for their file (Lintel `Button::accessible_name`, UIK-259).
- **QA-23, QA-25, QA-26, QA-27 (RMX-374, RMX-375).** Labels above the Start at logon fields; the folder field's label, placeholder and default; the Dark card's picture shows no icons; an empty remix title is refused. QA-33's Enter in the folder field submits.
- **Lintel.** UIK-259 and UIK-260 (radio options wrap), merged to Lintel's local `main`.
- **Evidence.** `~/Documents/Liminal HQ/Remix builder/WP-RMX-10/qa/fixes-d/` holds before and after frames of every page at 1180 by 760, 900 by 600, the smallest size and 2x, with a README.

### Not verified

- The smallest window size on a real window manager (Xvfb has none, so the 900 by 600 and 720 by 520 runs are headless, where Lintel resizes the window); the GPU renderer; Windows and macOS.
- QA-19's neutral disabled button is Lintel's (UIK-256) and was only looked at in the frames.

### Skipped, and why

- QA-29 (thumbnails of the disc's wallpapers, the wallpaper row's wording): the disc's wallpapers are in a kit the app does not read until the first build, so there is nothing to draw yet.
- QA-30, QA-31 (menu highlight, arrow keys across a radio grid): Lintel menu and radio-grid work, not layout.
- QA-32 (success notices fading), QA-34, QA-35 (Appearance's read-only facts, a time-zone drop-down), QA-36, QA-38: design and settings changes beyond this batch.

### Owner decisions

- OWNER DECISION: where a new remix goes by default | `Remix Builder/<name>` in the documents folder | `remixes_folder` in `apps/remix-app/src/app.rs`.

## 2026-12-09 — A remix with a file of its own can be locked (RMX-367, RMX-368)

### Done

- **The model stores the engine's form (RMX-367).** `remix add file SRC Sam/readme.txt` used to store `Sam/readme.txt`, which `remix lock` refused ("must be a Windows path under C:\\"). It now stores `C:\Sam\readme.txt` and keeps the file at `files/Sam/readme.txt`; the person types the folder after `C:\`, as the app's "Put them in" says. Bad forms are refused in plain words in the model.
- **Old recipes open (RMX-368).** The next edit rewrites a relative destination; `remove file`, the licence commands and the app read either form.
- **Tests.** `remix-model` (the `destination` module, add, migrate, refusals), `crates/remix-cli/tests/add_file.rs` (`remix add file`, then the Python engine's `explain` and `lock`), the app's Add files dialog and the Files tab, and refusal rows for the relative and UNC forms in `engine/tests/test_recipe.py`, `recipe.rs` and the `r3` cases (both engines).
- **The licence tab's file list** showed `C:\C:\Program Files\Quill\...` for a destination in the stored form; it now reads either form through `destination::relative`, and the licence goldens were regenerated.
- **End to end** on a fresh remix of `afterglow-00e24ee.iso`: a file and two files in a folder added, `remix lock` and `remix check` ready, `remix-iso` wrote the disc and its payload lists first-logon copies to `C:\Sam` and `C:\Sam\Tools`.

### Not verified

- The engines still accept a device name such as `CON.TXT`; only the model refuses it.
- `remix build` through the licence package failed on the proxy base disc's kit (`inventory.json` not readable by `remix-licence`); that is not from this change and was not investigated.

### Owner decisions

- OWNER DECISION: migrate old relative destinations on read or on the next edit | on the next edit | `Tx::migrate_destinations` in `crates/remix-model/src/folder.rs`.

## 2026-12-09 — Plain-language pass (WP-RMX-10 QA batch C)

### Done

- **Every string the app shows was rewritten** (RMX-364): the 15 catalogue files, the error catalogue, the check list's rows, the licence warnings, the Add files dialog and the Keyboard shortcuts window. A glossary ([app-glossary.md](app-glossary.md)) lists the banned words, their plain wording and the allowed technical words; `tests/plain_words.rs` fails when a banned word is in a primary message.
- **Refusals name the field and say what is allowed** (`plain.rs`); the check list and the warnings use the pages' own names (QA-7, QA-14, QA-20, QA-22, QA-24, QA-35, QA-37).
- **Appearance asks whose desktop hides the standard icons** (RMX-365), against the schema of the engine pull request that adds `desktop.hide_icons_for`.
- **Evidence:** screenshots of the nine pages and a before and after table are in `~/Documents/Liminal HQ/Remix builder/WP-RMX-10/qa/fixes-c/`.

### Not verified

- The Appearance choice against the engine's merged schema (the control is tested against the key as the engine pull request defines it); a real build; the wording with Sam or anyone else; right-to-left or other languages beyond the pseudo-locales.
- The time zone drop-down (QA-35) and the thumbnails of the disc's wallpapers (QA-29) are not done: they are features, not wording.

### Owner decisions waiting

- OWNER DECISION: which hive a new remix hides the icons for | `current_user` | the `default` in the schema (RMX-365).
- OWNER DECISION: time zone stays a text box with a hint | a text box | `install.time_zone` on Boot and branding (RMX-366).
- OWNER DECISION: the tab names "Licence details" and "Software" | as given | `apps.tab_components`, `licences.tab_components` (RMX-366).

### Next

- Review the before and after table; merge the engine pull request, then check the Appearance choice in a built remix.

## 2026-12-08 — Hide only the stock desktop icons (RMX-362, RMX-363)

### Done

- **`desktop.hide_icons` no longer writes `HideIcons` (RMX-362).** It writes the five per-item `HideDesktopIcons` values under both Start menu styles, which the fork's namespace filter reads and which leave the remix's own shortcuts alone. Both engines, byte for byte (Python changed minimally: the oracle's `HideIcons` write is gone).
- **`desktop.hide_icons_for` (RMX-363).** `current_user` (default, `HKCU`) or `all_users` (`HKLM`), refused without `desktop.hide_icons = true`. Schema, `explain` wording, lock, parity and refusal cases in both engines.

### Owner decisions

- OWNER DECISION: which hive the hidden-icons values go to | `current_user` (`HKCU`) | `default` of `desktop.hide_icons_for` in `schema.py` and `recipe/schema.rs`.
- OWNER DECISION: a separate key to hide the whole icon view (`HideIcons`) | no | not offered; add a key in both schemas if wanted.
- The app has no control for `desktop.hide_icons_for`; queue one if wanted.

## 2026-12-08 — Quill try-me on the latest fork disc (WP-RMX-14)

### Done

- **The disc.** `afterglow-00e24ee.iso` (fork `afterglow/0.4.16` at `00e24ee39e5628460f1f109fb3f0577bd3a022ab`, CI run 48128017504, 434,110,464 bytes, SHA-256 `4b67a156a8148569c13c5966bb10e89b8acab60f5ce40ca0fc586d18d9ad4feb`), copied out of the expiring artefact to `/mnt/games/scratch/remix-builder/base/`. A remix starts from the latest fork disc (RMX-355, answering RMX-58).
- **A full `v86` image of `quill-tryme` on it**, with a kit made by `remix-engine kit --fork-commit` (so `SOURCE.txt` and `build-manifest.json` name the commit), and the `2db526c` image built the same hour as the control: parts 53,124,505 against 53,181,459, state 13,977,856 against 13,975,651, first visit 16,746,857 against 16,744,652 (28 requests). All within the noise of a rebuild; no size change is claimed (the first visit is a comparison, not a limit).
- **Checks on the new disc:** `remix-verify` verified (25 files, 42 registry values, 33 first-logon actions); Quill's `build-state.sh`, `check-state.sh` (three runs, `failures: []`), `stage-web.py` and `--check`, and `check-clean.ts` pass. On the control: `build-state.sh` and `check-state.sh` three times.
- **Rust against Python:** the kit, `remix.lock.json`, `explain --json`, the remix ISO and the install CD are byte for byte equal; the two `remix-verify` reports are equal but for the screenshots' bytes (RMX-345).
- **What the fork's fixes do for Quill:** on `2db526c` a maximised Quill shows a second, stale set of caption buttons and a restored one is half repainted; on `00e24ee` both are clean (#127, #128). Pictures and a note of what each shows and does not verify are in `~/Documents/Liminal HQ/Remix builder/WP-RMX-14/new-disc/`.
- **The base pin:** `engine/tests/test_inventory_ci_disc.py` (`-m disc`, passes) and the fork components table's note move to the new disc; `docs/briefs/engine/FORK-DISC.md` lists it; `docs/quill.md` has the pin and a "Measured, the latest fork disc" section.

### Finding

- **The desktop shows no icons at all** on `2db526c` and `00e24ee`, Quill's two shortcuts included, because the shell honours `HideIcons = 1` (fork #125) and `desktop.hide_icons` writes it (RMX-356). The migration plan expected the two shortcuts. With `hide_icons = false` they show, with the five stock items. The pattern cannot fix it alone (a `HideIcons` override from `logon_files` fails the installed-disk check); it needs an engine change. **Resolved by RMX-362 and RMX-363:** `desktop.hide_icons` now writes only the per-item values, and Quill's shortcuts show again.

### Not verified

- `check-host-link.ts`, `check-clipboard.ts`, `check-win16.sh`, Firefox, a real network, a browser on the deployed page, mobile; `stage-web.py` and `check-clean.ts` on the control; the Rust `remix-image` on this disc.
- The frame clipped to windows in front (#129), the warning icon's room (#130) and the Porchlight tour pins (#132, #133): nothing in the saved state exercises them. The faster logon saver, savers off by default and Afterfetch are not in the `2db526c` to `00e24ee` range; the two installed disks list the same 1,690 files.
- The measurements are one build of each disc; the state is not reproducible byte for byte. Nothing was pushed to Quill or deployed.

### Owner decisions waiting

- OWNER DECISION: which fork disc a remix starts from | the latest that passed the fork's CI | `[base] iso_sha256`, `engine/tests/test_inventory_ci_disc.py`, `docs/quill.md` "Pin" (RMX-355).
- OWNER DECISION: how `hide_icons` works on a shell that honours `HideIcons` | resolved: the per-item values only (RMX-362) | `schema.py`, `recipe/schema.rs`

### Next

- Repeat the picture on the new engine (done, `WP-RMX-14/hide-stock/`); Quill's pull request that pins the new disc (`[base] iso_sha256`, `base.pin`) and moves its state.

## 2026-12-08 — First-use fixes from QA report 1, batch B (QA-8, QA-9, QA-10, QA-12, QA-13)

### Done

- **The theme applies at once (QA-8, RMX-357).** OK in Preferences changes the open window; Follow the system follows the desktop's light or dark setting (through Lintel's new `Command::SetTheme`, UIK-255) and Preferences says when the desktop reports none. Dark stays dark on a light desktop.
- **Dialog buttons stay in view (QA-9, RMX-358).** Add files, Add shortcut and Preferences scroll their form under the buttons, at 200% text too (Lintel UIK-257).
- **The shortcut form (QA-10, RMX-359).** No Browse button: the programs are on the installed system, so "Runs" became "Program" with an example path, and each empty required field is named in the error colour under it.
- **Light-theme contrast (QA-12, RMX-360).** Unselected sidebar text and disabled buttons fixed in Lintel (UIK-256), with contrast tests over every theme, state and button variant.
- **The preview hides the stock icons (QA-13, RMX-361)** in the app and in `remix preview`.
- Tests: `apps/remix-app/tests/qa_b.rs` (12), a `remix-preview` test, new goldens (`dialogs/add-files-source`, `dialogs/add-shortcut-missing`) and re-recorded light-theme, dialog and menu goldens; a drive script `tests/drive/qa_b.py`. Evidence: `~/Documents/Liminal HQ/Remix builder/WP-RMX-10/qa/fixes-b/`.

### Not verified

- A real desktop's light or dark change: the scheme was injected in tests and through the drive interface. The window's ground colour behind the frame keeps the theme the window opened with (Lintel UIK-255). A build of the disc was not started. Windows and macOS.

### Owner decisions

- OWNER DECISION: should Add shortcut offer a list of the programs the disc installs | default taken: no, the kit holds no list the app can read | swap: a drop-down beside Program in `dialogs/add_shortcut.rs` (RMX-359).

## 2026-12-08 — First-use fixes from QA report 1, batch A (QA-2, QA-5, QA-6, QA-17)

### Done

- **The remix prepares itself (QA-2, RMX-351).** The check runs `remix lock` once when it finds the lock missing or out of date, then looks again; the screen says "Getting your remix ready to build…" and the two lock items are in plain words. A failed `lock` is a notice. Any edit clears the last check.
- **Text is kept (QA-6, RMX-352).** Fields commit on Enter and on losing the focus; File → Save (`Ctrl+S`) is off when nothing is pending; closing or Quit asks "Save your changes?" only when something is unsaved (D7). Needs two Lintel changes, merged to Lintel's local main: `TextField::on_blur` and `App::close_requested` (UIK-253, UIK-254).
- **Start (QA-3 to QA-5, RMX-353).** The base disc, name, folder and Create sit together; a problem is said beside Create and on its field, and the row is focused and scrolled into view. With a remix open the patterns are headed "Start a new remix" and say the open remix is not changed.
- **Build keys (QA-17, RMX-354).** Ctrl+B, Ctrl+Shift+B and the Build menu wait for a passing check as the buttons do and say why; a line beside the disabled buttons says why too.
- Tests: `apps/remix-app/tests/qa_a.rs` (14), new goldens (`start/missing-disc`, `build/before-stale`, `dialogs/save`) and re-recorded Start, Check and build, tab-order and locale goldens; `tests/drive/qa_a.py` drives the real app, `remix` and engine under Xvfb.

### Not verified

- The app is not built in CI: everything above ran locally only. A real compositor's close button (the drive run invokes the in-window Close), Windows, macOS, and a build of the disc (none was started).

## 2026-12-08 — Menu icons

### Done

- **Every menu item has an icon** (RMX-350), in the menu bar and the app menu, from Lintel's new menu icons (UIK-252): nine new glyphs there (Build, Check, Preferences, Keyboard, About, Stop, Play, Recent, Commands) beside the existing Open, Save, Undo, Redo, Quit, Page and Menu bar. The app menu's header is unchanged.
- **Goldens** in `apps/remix-app/tests/golden/menu-icons/` (every bar menu in light, the File menu with its submenu and the app menu in dark, the app menu at 200% text and mirrored); `keyboard/build-menu` re-taken (the panel is 24 px wider for the icon column).

### Evidence

`~/Documents/Liminal HQ/Remix builder/WP-RMX-10/menu-icons/` with a README on what each shows.

### Not verified

A real window and the popup-surface path; Windows and macOS; a screen reader (the names are unchanged, by test). The menus do not follow the 200% text setting yet, in Lintel's menu code (before and after this change).

### Owner decisions

- OWNER DECISION: which glyph stands for each command | default taken: RMX-350's table | swap: the `.icon(…)` calls in `apps/remix-app/src/frame.rs`.

## 2026-12-08 — The Rust `remix-image` (WP-RMX-R7)

### Done

- **`remix-engine remix-image` in Rust** makes the same `v86` output as the Python engine: `parts/` (every part and `manifest.json` with `indent=1`, the key order of INTERFACES.md and no trailing newline), `image.json`, `build-manifest.json` (canonical; `built` the one wall-clock field), the same four stages with their ids, numbers, titles and progress events, the `--extra` rules and the same refusal codes. `image::{partition, fatwalk, hivenormal, normalform, zerofree, parts, coldboot, build}`: the normal form (version 1, the fixed epoch, the FAT dates, the hives' times, free cells and checksum), zeroing free clusters, the sparse copy and the holes in Rust (RMX-339), the cold boot with an injected clock, host and desktop rule (RMX-349), the parts on a scoped pool of `zstd` 1.5.7 processes (RMX-342), and the install forwarded from R6's driver as `image_install` and `image_logon` of four (RMX-348).
- **Parity** (`tests/r7_parity.rs`, `tests/r7-cases/`, RMX-343): 20 cases, each on both engines against the fake QEMU and a prepared FAT disk: four images built (audio, a larger chunk at level 19, the add-ons switch with its `OfferAddons` row on the disk, extra facts), each read by Quill's own reader, and 16 refusals and failures; the exit code, the event lines, the `[code]` of standard error and every output file are equal but for `built` and the timings. One more test runs the zeroing, the normal form and the parts on a 64 MiB disk on both engines and compares the images and every part. Mutating the Rust normal form by one tick fails the suite, so the comparison does bite.
- **Unit tests** (`cargo test -p remix-engine --lib image::`, 32): the ports of `test_image_normal.py`, `test_image_parts.py` and the pipeline's own rules of `test_image_build.py`, with the shared helpers in `remix-engine-testkit::image`.
- **`remix-engine` has no stub left**: `cli.rs`'s and `tests/cli.rs`'s stub tests are gone.

### Evidence

On this machine, with KVM and `quill-tryme` on `afterglow-19688d0.iso` (kit with the fork commit), release build:

- **Two real installs are not the same disk, by either engine.** The Python engine against the Rust one differ in 5,272 sectors, and the Python engine against itself in 5,658: the MBR's disk signature (the first differing sector), the boot sector, `SYSTEM`, `SAM`, `SECURITY`, both `NTUSER.DAT` files and the hives' `.LOG` files, `SysEvent.Evt`, the shortcuts and the free clusters after them. So the brief's check (equal `image.json` hashes from two installs) cannot hold, and the normal form's job is the times, not these (RMX-346). All three runs write 512 parts and 513 files of about 51.46 MB (51,464,848, 51,463,206 and 51,463,978 bytes).
- **The steps after the install are byte for byte the same.** `the_steps_after_a_real_install_equal_the_python_engines` runs the zeroing, the normal form and the parts of both engines on copies of one installed 4 GiB disk (chunk 8 MiB, level 19): the normalised image's SHA-256 is `eff6ab3eb0756e417be1e7bae637cd2f4dca1ca489ab1576d6388a6b7b3a507b` from both, and all 512 parts are equal.
- **Wall time.** A whole build: Python 189 s, Rust 182 s (the install is 72 s of each). The stages after the install: parts 23 and 25 s in Python (two runs), 15 s in Rust; the normal form's copy and zeroing 1 s in Python and 3 s in Rust before the copy skipped holes with `SEEK_DATA` (no reflink, RMX-339).
- Both engines' `image.json`, `parts/manifest.json` and build manifests are in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R7/` (`py/`, `rs/`), with a note on what they do and do not show.

### Not verified

A real build on macOS or Windows (no KVM there; the TCG path is the fake's only); `zstd` older than 1.5.7 (the bytes differ by design); a filesystem without holes (Windows, FAT: the sparse steps give the same bytes and a file that is not smaller); the cancel path (no oracle: the Python engine has none; the unit tests of `coldboot` and the driver cover the pieces); the Quill reader on the real build's output (it runs on the fake's output in the parity cases).

### Owner decisions waiting

- OWNER DECISION: whether the PNG bytes of a screenshot must match the Python engine's | not required (the pictures are evidence, not a contract) | `crates/remix-engine/src/vm/ppm.rs` (RMX-345; found here, owned by R6).

### Next

R8 (`scripts/build-v86.sh` and the engine's switch), R9 (the Python goldens move to Rust).

## 2026-12-08 — Driving the app through Lintel's drive interface (WP-RMX-DRIVE)

### Done

- **A `drive` feature** in `apps/remix-app` (Lintel's drive interface, off in release) and five named actions in `src/drive.rs`: `model.summary`, `build.state`, `screen.go`, `scheme.set` and `folder.open`, each a read through `Session` or one of the app's own messages (RMX-347). The build's lines go into the drive log ring.
- **`.mcp.json`** at the root registers Lintel's `lintel-mcp` (RMX-348); `docs/drive.md` is the agent recipe, and `apps/remix-app/tests/drive/nine_screens.py` runs it.
- **`scripts/check-no-drive.sh`** fails a binary that holds the interface; `packaging/app/build.sh` runs it on the release binary (RMX-349). The release app is 24,094,184 bytes and holds no drive string; the drive build is the control and holds all three.
- **Proof**: the real app driven through `lintel-mcp` on a private Xvfb display: the Start page's seven cards are all 281 px tall, a batch clicked the nine screens with a heading, a named and non-overlapping sidebar and a picture each, and a scheme was set through the model. Pictures and notes in `~/Documents/Liminal HQ/Remix builder/WP-RMX-10/drive/`.
- Tests: `apps/remix-app/tests/drive_actions.rs` (six, with `--features drive`), `scripts/tests/test_check_no_drive.py` (four).

### Not verified

- A window manager's decorations and popups (Xvfb has none); the GPU renderer under a driven run; Windows and macOS; a build, check or fetch under drive (no action starts one).
- The app's full test suite is not green on a clean `main` either: `screens::the_frame_and_start_draw_with_no_remix_open` and `locales::every_screen_and_dialog_draws_in_the_pseudo_locales_and_at_large_text_without_clipping` (accessibility goldens that predate Lintel's card groups, UIK-248) and `edits::a_scripted_session_replays_with_the_command_line_into_the_same_folder` (needs a built `remix`). Not touched here.
- A debug build made without `--features drive` ignores `LINTEL_DRIVE`; `lintel-mcp` now says so when an app never listens.

### Owner decisions waiting

- OWNER DECISION: check in `.mcp.json` | yes, as asked | delete `.mcp.json` (RMX-348).
- OWNER DECISION: which actions the app registers | `model.summary`, `build.state`, `screen.go`, `scheme.set` (an edit through the model, undoable) and `folder.open` (under `REMIX_WORK`, `REMIX_TEST_TMP` or the temporary folder); nothing starts a build | `apps/remix-app/src/drive.rs` (RMX-347).
- OWNER DECISION: where `lintel-mcp` lives | Lintel, generic, as the plan said, with the path in `.mcp.json` overridable by `LINTEL_MCP_BIN` | `.mcp.json`.

### Next

- Recorded drive scripts for start → appearance → apps → build with the fake `remix` (`tests/fake-remix.py`), once Lintel has `run_script`; refresh the three stale goldens.

## 2026-12-07 — The Rust `remix-iso` (WP-RMX-R5)

### Done

- **`remix-engine remix-iso` in Rust** writes the same stage folder as the Python engine, byte for byte, the ISOs included: the seven stages with the same ids, numbers, titles, progress and artefact events and the same refusal codes. `disc::isowrite` (writer detection, the command line per writer, the sort file and path list, `fix_times`, the descriptor and record dates, the hybrid boot record, FreeLoader's name check, the read-back and the `.part` file), `disc::cab_write` (`gcab -c -z`, `check_members`, `remix.inf`), `delta::{plan,build,edits,firstlogon,hiveinf,regtoinf,lnk,payload,theme}`, `recipe::{trim_resolve,trim_apply,trim_filter,lnk_read}`. The stage is the cached extraction made again with hard links (RMX-331); no `unsafe`; no `cp`.
- **The add-on switch** (`ADDONS-SWITCH-FOR-R5.md`): `OfferAddons` = 0 in `remixreg.inf` for the disc and the install CD, the payload row, and the words in `explain` and `REMIX-CHANGES.txt` (RMX-333).
- **`-sysid LINUX`** on every write, so a macOS or Windows host writes the Linux bytes (RMX-330).
- **`remix-verify`** builds a missing or stale install CD with this assembler (closes R6-7, RMX-334).
- **Parity cases** (`tests/r5_parity.rs`, `tests/r5-cases/`): 50 cases, 71 runs (a case that can build runs without and with `--install-cd`), the exit code, the event lines, standard error and the whole stage folder compared against the Python engine: `minimal`, both fixtures (`minimal`, `sunset`), a remix with every kind of key, a trim (`compact`, every group, `trim.files`), the add-on switch on `iso` and `v86`, with and without the kit feature, `TZ=Asia/Tokyo`, and 22 refusals with their codes.

### Evidence

On this machine, cdrtools `mkisofs` 3.02a09: `quill-tryme` on `afterglow-19688d0.iso` gives the ISO SHA-256 `c8595651bfd435672227c0529bb0e8e838c4cb96290e2ccf0445693d8b35e9b7` from both engines, and a `compact` trim with WineVDM left off on `afterglow-2db526c.iso` (kit with `addons-switch`) gives `e52f323187acfd968e79e6795819f58fde220e21803fd4bc1af08617746b9e61` from both; the whole stage folders are equal, the install CDs included. Warm runs of the `compact` remix with the install CD, release build: Python 8.7 to 8.9 s, Rust 7.3 s (three runs each); `quill-tryme`: 6.1 s and 6.1 s in a build with optimization level 2. The stage uses hard links, so it costs no second copy of the 434 MB disc. Kept where the run was made (`/mnt/games/scratch/remix-builder/r5-proxy`, not in the repository); the hashes above are the record.

### Not verified

macOS and Windows (no run there; the writer's path spelling is `PathFlavour`, RMX-337, and the Windows answer is R10 and R11's); `genisoimage` as the writer (the parity runs used cdrtools, the writer the goldens use); the `RLIMIT_AS` parts of `test_delta_build.py` (the Rust engine reads no whole disc into memory, but no test caps it here); `zstd` and QEMU are not involved in this package. The Python `disc` tests that boot a disc (`test_delta_disc.py`, `test_trim_disc.py`) are not ported: the proxy-disc test above stands in for the build half, and the boot half is `remix-verify`'s.

### Owner decisions waiting

- OWNER DECISION: which path spelling the Windows ISO writer gets | `Native` until R10 and R11 say which build of `mkisofs` ships | `PathFlavour::default()` in `crates/remix-engine/src/delta/build.rs` (RMX-337).

### Next

WP-RMX-R7 (`remix-image`) can read the stage folder and the payload manifest this writes; R9 moves the Python goldens to Rust.

## 2026-12-07 — Quill's own wallpaper

### Done

- **`quill-tryme` uses Quill's own wallpaper** (owner decision, RMX-290): `scripts/build-with-remix.sh` calls Quill's `quillify.py --dither 1`, as Quill's `prepare-afterglow.sh` does. `scripts/quill-wallpaper.py` and the `--wallpaper-dither` flag are removed, a breaking change to that script's command line. Quill reverted its own copy of the ordered dither (#289).
- **Re-measured** on a clone of Quill at `fa30e237`: state 14,191,407 bytes, first visit **16,960,408 bytes** (three runs, identical), parts 53,172,960 bytes. With the ordered dither they were 13,167,461 and 15,936,462, so the dither was worth 1.02 MB. The old `rl` path's first visit was about 14 to 16 MB, used here as a comparison, not a limit; the remix's is now 16.96 MB (RMX-291, RMX-292). `check-state.sh` (three runs), `check-clean.ts` and `stage-web.py --check` pass; `check-host-link.ts` 13 of 15 and `check-clipboard.ts` 24 of 30, the same as before.
- **The desktop** still matches the target picture: Quill's two icons, Quill on `DEMO.QLD`, no quick launch bar, no Porchlight window.
- The ordered-dither rows in [quill.md](quill.md) stay as history, "measured, not adopted: owner decision"; the two state-size briefs are marked superseded where they said the dither landed.

### Evidence

`~/Documents/Liminal HQ/Remix builder/Quill state size/full-quality/`: `NOTES.md` says what each capture shows and does not verify.

### Not verified

A real network or a host that compresses the emulator's files; the numbers are one build, and a state differs by about 0.02 MB between builds.

### Owner decisions waiting

- No limit is set on the first visit and nothing is asked: the old `rl` path's about 14 to 16 MB was an observation, kept as a comparison (RMX-292, RMX-317). The unused levers in [quill.md](quill.md), "State size" (about 0.5 MB together), and a host that compresses the emulator's files stay available.

Closed: the look of Quill's wallpaper gradient (RMX-250, superseded by RMX-290: Quill's own).

### Next

Nothing is waiting on the first-visit size; Quill's ordered-dither change is already reverted there.

## 2026-12-06 — Public, CI green, trim on the disc, Quill's first visit measured

### Done

- **The repository is public** with secret scanning and push protection on, after a pre-flight that found no secrets or large files (RMX-286). `main` is pushed and equals `origin/main`.
- **CI runs on GitHub and is green.** The first run failed three jobs (a test helper's cdrtools-only `mkisofs` flags under genisoimage, no `python3` in the shared image, a test restoring an unlimited address-space limit); all three are fixed (RMX-258 to RMX-260). The jobs now run in the repository's own image, `ghcr.io/liminal-hq-labs/remix-builder-ci`, built on the pinned `ci-rust` with the disc tools, QEMU and the pinned Python tools, published by `ci-image.yml` and pinned by digest; the move went through a pull request whose 14 checks passed (RMX-261 to RMX-266, RMX-287, [ci-image.md](ci-image.md)).
- **WP-RMX-14a and WP-RMX-14b, trim on the disc.** `[trim]` leaves named groups off the installed system at the disc stage, with nothing dangling (an audit refuses the build otherwise); the disc keeps its bytes in `reactos.cab`; on the `iso` target Gecko and WineVDM stay so an attended Setup never asks to download them. `minimal` is made by `init`, and S5 System trim is built. Boots of `minimal`, every group and `quill-tryme` pass. `quill-tryme`'s parts went from 109.5 MB to 53.1 MB (RMX-236 to RMX-249, RMX-279 to RMX-285, [trim.md](trim.md)).
- **Quill's first visit was 15.94 MB with the ordered dither (not adopted since: 16.96 MB with Quill's own wallpaper, see above)**, against about 14 to 16 MB for the old `rl` path, a comparison and not a limit: 17.68 MB after the trim, 16.31 MB with the ordered-dither wallpaper, nine services and the quick launch bar off, then 15.94 MB with the new `[registry] logon_files` key for the values Setup rewrites after the hive INF. State 13.17 MB, parts 52.65 MB, three runs identical; Quill's `check-state.sh`, `check-clean.ts` and `stage-web.py --check` pass (RMX-250 to RMX-257, RMX-288, [quill.md](quill.md), "State size").
- **The AppImage** is built with Docker in Liminal HQ's pinned Arch container with `quick-sharun` (13.4 MB; the engine's host tools are not bundled), and `appimage.yml` makes it on dispatch from an app tarball, since CI cannot build the app (RMX-267 to RMX-270).
- **App artwork.** The pattern cards show the real desktop mock, the logo is drawn from vectors in the sidebar, on Start and in a new About window, and every picture goes through `draw_picture`, the one swap point for Lintel's `PaintCx::image`. The request for Lintel is written (RMX-271 to RMX-278, [lintel.md](lintel.md)).
- **Decisions.** Every rows file in `docs/briefs/` is numbered: RMX-236 to RMX-289, with the orchestrator's calls (RMX-286 to RMX-289) and amendments to RMX-14, RMX-56, RMX-59, RMX-75, RMX-93, RMX-136, RMX-176, RMX-234 and RMX-1.1. `SPEC.md`, `README.md`, `AGENTS.md`, `CLAUDE.md`, the work packages and the topic pages describe what exists. `desktop.hide_icons` was already recorded (RMX-198 to RMX-201).

### Evidence

Under `~/Documents/Liminal HQ/Remix builder/`; each folder's `NOTES.md` says what each capture shows and does not verify.

- `WP-RMX-14a/`: `step-zero/` (the untrimmed first visit), `iso-minimal/` and `iso-all-groups/` (boots, `check_trim` reports, Start menu pictures), `v86-quill/` (the trimmed image and Quill's harness), `sizes.md` and `sizes.json`.
- `WP-RMX-14b/`: S5 in Full and Compact, dark and light, on `v86`, in `en-XA`, `ar-XB` and at 200 per cent.
- `Quill state size/`: the lever measurements (`logs/`, `manifests/`), `shots/` (the dither crops, measured and not adopted, the restored desktop before and after, the print dialog with the spooler off) and `final/` (the landed image with `logon_files`).
- `WP-RMX-13/appimage/`: the AppImage's SHA-256 and its Start screen on a private display.
- `WP-RMX-10/artwork/`: Start, Appearance, the app menu and About, dark and light.
- `Lintel request - draw pictures.md`: the request for Lintel's lead.

### Not verified

- **The AppImage on GitHub:** `appimage.yml` has never run. The AppImage ran only on a private Xvfb display with the CPU renderer, not on another distribution; it is not byte-reproducible (RMX-270) and reports the crate's version, `0.0.0`.
- **No MSI or macOS package**; the MSI is a descriptor only.
- **The app** was never run on Wayland, a GNOME or KDE session, a GPU, Windows, or with a screen reader; not at a real 2x scale. S5's "the kit lacks" reason was never drawn against a real kit, and the verify report's `trim` object is not shown (RMX-285).
- **No real hardware**, and no VirtualBox: every boot was QEMU with KVM.
- **The published disc** was never installed by hand (where the add-on question would appear) nor its live environment booted; boots used the test install CD. The trim audit does not read the driver INFs inside `reactos.cab`.
- **Host link and clipboard:** 8 of 45 checks fail on every image (`check-host-link.ts` 13 of 15, `check-clipboard.ts` 24 of 30), on assumptions of Quill's own test disk (`HLCLIP.EXE`, 1 MiB transfers, the copy button, a `blob:` request); not shown to be faults of the image, nor shown not to be (RMX-188, RMX-289).
- **The "CI result must pass" ruleset** is not created (RMX-287), so a red `main` is not blocked.
- **The first visit** was measured on a local, unthrottled server, not Quill's deployed page.

### Owner decisions waiting

Each has a default taken and a one-place swap. Closed since the last entry: the `v86` parts over 80 MB (RMX-176, by the trim, RMX-288), the AppImage download (RMX-234, by the Docker route, RMX-267), making the repository public (RMX-286), and accepting `logon_files` (RMX-253, landed as RMX-255).

- OWNER DECISION: the "Default branch: CI result must pass" ruleset | not created; direct pushes to `main` stay | repository rules (RMX-287)
- OWNER DECISION: where the CI image lives | this repository | move `docker/ci` and `ci-image.yml` to `liminal-hq/.github` (RMX-261)
- OWNER DECISION: trim by `reactos.inf` lines only, or also rebuild `reactos.cab` | lines only; the disc keeps 434.1 MB | a later package (RMX-236)
- OWNER DECISION: trim the live environment too | no | a `trim.live` key (RMX-237)
- OWNER DECISION: the fork's `OfferAddons` switch so the `iso` target can drop Gecko and WineVDM | not made | `trim/resolve.py` `addons_allowed` (RMX-238)
- OWNER DECISION: where trim data lives | engine data | `trim/data.py` `load` (RMX-240)
- OWNER DECISION: Droid Sans Fallback in `compact`; the browser entry points without Gecko | removed; kept | the `compact` row, a `browser-entries` group (RMX-241)
- OWNER DECISION: what the patterns trim | `quill-tryme` and `minimal` `compact`, `kiosk` a comment | each pattern's `[trim]` (RMX-242)
- OWNER DECISION: raw path removals (`trim.files`) | allowed, with a warning | `schema.py` (RMX-243)
- OWNER DECISION: the licence package of a trimmed remix | every component kept, "On the disc, not installed by this remix." | `notices.py` (RMX-245)
- OWNER DECISION: `trim-on-disc` a kit feature or an engine capability | capability | `UNSUPPORTED_NEEDS` (RMX-248, RMX-279)
- OWNER DECISION: the `[image] chunk` comparison | not run; the 20 MB first-visit figure was a planning default, not a limit | `briefs/engine/WP-RMX-14.md` (RMX-249)
- OWNER DECISION: the look of Quill's wallpaper gradient | superseded: Quill's own wallpaper (RMX-290) | none kept
- OWNER DECISION: the print spooler off in `quill-tryme` | off | `reg/quill-state-size.reg` (RMX-251)
- OWNER DECISION: the quick launch bar in `quill-tryme` | off | the same file (RMX-252)
- OWNER DECISION: the services and fonts set again at the first logon | off and unregistered | `reg/quill-state-size-logon.reg` (RMX-257)
- OWNER DECISION: the state's floor | the measured-but-not-landed rows left out; the first visit stays near 16 MB | the table in `docs/quill.md` (RMX-254)
- OWNER DECISION: Afterglow wallpapers on the pattern cards | no, the kit has no pixels | `art::previews::spec_for` (RMX-273)
- OWNER DECISION: the window's application id | `remix-builder` | `NAME` in `main.rs`, `packaging/app/` (RMX-277)
- OWNER DECISION: the help text of `image.memory_mb` ("installs with") | the cold boot uses it; reword | `schema.py` (RMX-175)
- OWNER DECISION: a public `v86` remix with the test-only install answers | `public` kept, no `[install]` in `quill-tryme` | `patterns/quill-tryme.toml`, or RMX-97 (RMX-180)
- OWNER DECISION: tie the stock link removal to `hide_icons` | tied | `delta/plan.py` `_removals` (RMX-199)
- OWNER DECISION: add `files.missing`, `files.different` and `registry.different` | `logon.failed` kept | `commands/remix_verify.py`, `errors.py` (RMX-164)
- OWNER DECISION: the app looks for `remix` beside its own executable | no, the launcher sets `REMIX_BIN` | `child::remix_bin` (RMX-233)
- OWNER DECISION: must 200 per cent text fit the default 1180 px window | no, goldens at 1920 px | `tests/locales.rs` (RMX-226)
- OWNER DECISION: wait for Lintel for `F6` region cycling | yes | `keys::table` (RMX-224)
- OWNER DECISION: the pattern card's button label; the menu bar hidden; S3's stock-wallpaper and live-environment switches | "Use {name}"; hidden; left out | `s1-start.toml`, `app.rs`, `screens/wallpapers.rs` (RMX-212)
- OWNER DECISION: the desktop's opener; "Build and test-boot" as the default; a good build moves to S9 | `xdg-open`; yes with KVM; yes on S8 | `child::opener`, `screens/build.rs`, `flow.rs` (RMX-221)
- OWNER DECISION: the limits for `image.*` and `install.*` | the engine's ranges | `schema.py` (RMX-97)
- OWNER DECISION: split `afterglow-fork`'s two licences | one component | `data/fork-components.toml` (RMX-108)
- OWNER DECISION: `kit --measure-sources` as the engine's one network path | kept, opt-in | `commands/kit.py` (RMX-121)
- OWNER DECISION: Microsoft files among the user's | warn | `remix-licence` (RMX-123)
- OWNER DECISION: the preview's font | Afterglow UI | `mock.rs` (RMX-131)
- OWNER DECISION: what `retro` and `kiosk` set | as written | `patterns/retro.toml`, `patterns/kiosk.toml` (RMX-134, RMX-135)
- OWNER DECISION: may a script's `--json` imply download consent | no | `cmd/licences/fetch.rs` (RMX-138)
- OWNER DECISION: shortcuts in the mock under `hide_icons`; a wallpaper converted with the folder's fit | yes; yes | `mock.rs`, `cmd/add/wallpaper.rs` (RMX-144, RMX-145)
- OWNER DECISION: `identity` in the engine's schema | the Rust fallback | `KeySpec::identity_field` (RMX-149)
- OWNER DECISION: the second cabinet and hive INF; the typography and `welcome.tour` keys; events on standard output; embedding the schema; converting wallpapers in Rust; the app's extra children; the notices on a remix disc | as built | RMX-64, RMX-66, RMX-69, RMX-71, RMX-72, RMX-73, RMX-74
- OWNER DECISION: `[install]` answers on a private `v86` image | allowed | the `test_only` rule (RMX-76)
- OWNER DECISION: the Windows MSI | a descriptor only | `packaging/windows/installer/` (RMX-78)
- OWNER DECISION: attach a kit to a fork release | yes, on the owner's go | [release-kit.md](release-kit.md) (RMX-6, RMX-63)
- OWNER DECISION: the repository's name and the app's binary name | `remix-builder`, `remix-builder` | `gh repo rename`, `[[bin]] name` (RMX-1.1, RMX-54)

### Next

- **Follow-ups found while building** (each for its owner, none blocking Quill):
  - `remix init` replaces the pattern's `remix.title` with the folder's name; Quill passes `--title` meanwhile (`crates/remix-cli/src/cmd/init.rs`).
  - The first-logon stage of the Quill image takes 393 s against about 85 s with placeholders; the host link and `REMIX.CMD`'s nonce share COM1 then (RMX-289). A kept disk (`--keep-image`) and its `remix.log` are the way in.
  - `WARN-LIVE: the live desktop has no link called Applications Manager` on every `hide_icons` build; the text could say "nothing to remove" (`delta/plan.py`).
  - `image.memory_mb`'s help text (RMX-175, `schema.py`).
  - `SOURCE.txt` names packaged sources by the URL's last part, `remix-sources` writes `<id>-<sha8>.<ext>` (RMX-111).
  - No pattern key hides the quick launch bar; `quill-tryme` does it with a `.reg` file (RMX-252).
  - `quill-tryme`'s `remove_links` lacks "Applications Manager" (removed anyway by `hide_icons`).
  - The `HKCU` `Run` values `kbswitch.exe` and `AfterglowPorchlight` (0.15 MB of state) need a `reg load` of the Default User hive at the first logon, not tried ([STATE-SIZE-PATCHES.md](briefs/engine/STATE-SIZE-PATCHES.md)).
  - For the engine: a `reason` field on a schema `trim` group the `iso` target keeps, and an element check for `trim.files` in `remix set` (`remix-model` does not apply a list key's `pattern` or `max` to its elements).
  - S9 does not show the verify report's `trim` object (RMX-285); S7 lacks the free space after a fetch, the credits and source statement previews, and Hide or Add contact on a warning (RMX-217).
  - The AppImage reports `remix-builder 0.0.0`, the crate's version, not the packaged one.
  - `ci.yml`'s container jobs can drop `credentials:` and `packages: read` now that the image is public (RMX-266).
  - The Lintel fixes in [lintel.md](lintel.md), "Fixes wanted from Lintel"; the picture request at `~/Documents/Liminal HQ/Remix builder/Lintel request - draw pictures.md` is to be handed to Lintel's lead.
- **Owner's go needed:** the `CI result` ruleset; a first dispatch of `appimage.yml` (it needs a released or uploaded app tarball); a fork release with a kit; publishing a CLI bundle for Quill to pin.
- **Optional:** a kit from a newer CI disc of the fork, whose shell honours `HideIcons` and `NoDesktop` (RMX-201); a cabinet rebuild for a smaller trimmed disc (RMX-236).
- **Later:** WP-RMX-16 (WSL 2 and container engines) for Build on Windows and macOS.

## 2026-12-06 — The whole build: a remix disc, its test boot, the Quill image, the app and the packages

### Done

- **Every planned package but two is merged:** WP-RMX-0 to WP-RMX-13, WP-RMX-15 and WP-RMX-17 to WP-RMX-20 ([work-packages.md](work-packages.md)). WP-RMX-14 (trim on the disc) and WP-RMX-16 (WSL 2 and container engines) are later.
- **Engine.** `remix-iso` writes the remix disc (a second cabinet, a hive INF, two `txtsetup.sif` lines; two runs byte-identical; about 4 s), `remix-verify` test-boots it in three QEMU runs, `remix-image` makes the `v86` parts, and `--memory-max` works, so `remix` drives the real engine end to end. The engine ships as a reproducible `remix-engine.pyz` (about 165 KB). 514 engine tests pass.
- **First real boots.** The control, the identity remix, a full remix (Ember, a wallpaper, a shortcut) and a "kitchen" remix (typography, a `.reg`, files outside `C:\ReactOS`, a startup entry) each installed and verified with their nonce. Confirmed: the second cabinet, the hive INF, `remix.theme` and the `REG_EXPAND_SZ` `RunOnce` (RMX-154 to RMX-157).
- **Hidden icons.** `desktop.hide_icons` writes the per-item `HideDesktopIcons` values and the first logon removes the stock links from all three desktops; a boot shows only the remix's own shortcuts (RMX-198 to RMX-200). The fork's shell needed no change.
- **The Quill image.** `quill-tryme` builds on the `19688d0` disc in about 11 minutes; Quill's own `build-state.sh`, `check-state.sh` and `stage-web.py` pass on it; the saved state is 16.1 MB; the served page restores it with the demo letter and "PC connected"; the cold-boot frame matches the owner's QAGRR target (the dusk wallpaper with the Quill emblem, two shortcuts, Quill on `DEMO.QLD`, no Porchlight). The guest stays at 256 MB (RMX-175).
- **The app.** All nine screens, D1 to D6, Preferences, one keyboard table, live regions, 200 per cent text and the `en-XA` and `ar-XB` goldens; the folder it writes equals the CLI's journal replay byte for byte; 37 MB resident, a 16.6 MB binary, first frame under 100 ms.
- **Packages.** The CLI bundle (3.6 MB, two builds with one SHA-256; on its own, with no checkout on any path, it ran `init`, `lock` and `build` and wrote an ISO), the Linux app tarball (12 MB) and AppDir, and the Windows installer descriptor (`liminst check`: 0 errors, 2 warnings).
- **Decisions.** Every rows file in `docs/briefs/` is numbered: RMX-153 to RMX-235, with the orchestrator's own calls (the newer base disc, the fork's `HideIcons` fix on later discs, the build-folder rules). `SPEC.md` and the topic pages describe what exists.

### Evidence

Under `~/Documents/Liminal HQ/Remix builder/`; each folder's `NOTES.md` says what each capture shows and does not verify.

- `WP-RMX-3/`: the identity and `sunset` builds, the disc diffs against the base, the install CD's `freeldr.ini` and `unattend.inf`, the reproducibility check and timings.
- `WP-RMX-9/`: `control/`, `identity/`, `full/`, `dark/`, `kitchen/` and `abs/` boots, each with its report, serial log and desktop frames.
- `hide-icons/`: `exp1/` to `exp3/`, the registry experiments; `exp3/` is the frame with only the remix's shortcuts.
- `post-boot/`: the Start screen with seven patterns, in `en-CA` and the right-to-left pseudo-locale.
- `WP-RMX-10/`, `WP-RMX-11/`, `WP-RMX-12/`: Xvfb frames of the app, the dialogs, the goldens, the parity test's output, the keyboard walk, the accessibility text and the locale frames.
- `WP-RMX-15/`: `quill-tryme/`, `identity/` and `identity-proxy-disc/` images, their cold-boot frames and manifests.
- `WP-RMX-19/`: the part A folder, `explain` and `lock` against the kit; `partB/` the Quill run, its harness output and frames. `reference/quill-qagrr-target.png` is the target look.
- `WP-RMX-20/`: the zipapp checks and a real `remix build` through the `.pyz` with the same ISO hash as through `engine/src`.
- `WP-RMX-13/`: bundle and app listings, both `SHA256SUMS`, the bundle's own `doctor` and build log, the app tarball's and AppDir's S1 frames, `liminst check`, sizes.

### Not verified

- **Nothing has run on GitHub CI.** Every check ran on this machine only; the CI jobs for the zipapp and the CLI bundle have never run.
- **No AppImage, MSI or macOS package.** `appimagetool` is not installed and downloading it is the owner's call (RMX-234); the MSI is a descriptor only; nothing exists for macOS.
- **The app** was run on Xvfb with the CPU renderer only: not on Wayland, a GNOME or KDE session, a GPU, Windows, or with a screen reader (Orca, Narrator). The accessibility tree is checked as text, not as speech.
- **No real hardware.** Every boot was QEMU with KVM, on one machine definition at 1024 × 768; not VirtualBox, UEFI or a second user.
- **`v86` only through Quill's harness**, in headless Chromium on this machine; not in a browser a person drove, and not on Quill's deployed page.
- **Host link and clipboard:** Quill's `check-host-link.ts` passed 13 of 15 and `check-clipboard.ts` 24 of 30. The eight failures need Quill's test-only `HLCLIP.EXE`, 1 MiB transfers, the copy button and a `blob:` request, assumptions of Quill's own test disk; they are not shown to be faults of the image, nor shown not to be (RMX-188).
- **The published disc vs the test install CD.** Boots used the test install CD, which differs from the published disc only in its answers and the first-logon test marker; the published disc itself was never booted, nor its live environment. The WP-RMX-9 boots used the older `6553464` disc; the `v86` image used `19688d0`.
- **Python 3.12 itself:** this machine has 3.14.
- **Licences:** real upstream URLs and HTTPS for `licences fetch`; `SOURCE.txt` and `source/` still name packaged files differently (RMX-111).

### Owner decisions waiting

Each has a default taken and a one-place swap. Closed since the last entries: the base disc and a fresh fork disc (RMX-63, by RMX-181), the `rl` pin (RMX-53, retired by RMX-61), the `v86` guest's memory (RMX-75, by RMX-175), how Quill builds before WP-RMX-7 (moot), `welcome.tour` on the old disc, and a fork patch to the shell for hidden icons (not needed, RMX-198).

- OWNER DECISION: the parts of the `v86` image are 109.8 MB against the 80 MB planning default (taken from QAGRR's size) | accepted, reported | WP-RMX-14 (trim on the disc) and the recipe's `components` (RMX-176, RMX-75)
- OWNER DECISION: the help text of `image.memory_mb` ("installs with") | the cold boot uses it, the install is 768 MB; reword | `schema.py` `image.memory_mb` (RMX-175)
- OWNER DECISION: a public `v86` remix with the test-only install answers | `public` kept, no `[install]` in `quill-tryme` | `patterns/quill-tryme.toml`, or the `v86` exemption in RMX-97 (RMX-180)
- OWNER DECISION: tie the stock link removal to `hide_icons` | tied | `delta/plan.py` `_removals` (RMX-199)
- OWNER DECISION: add `files.missing`, `files.different` and `registry.different` | `logon.failed` kept | `commands/remix_verify.py`, `errors.py` (RMX-164)
- OWNER DECISION: the app looks for `remix` beside its own executable | no, the package's launcher sets `REMIX_BIN` | `child::remix_bin` (RMX-233)
- OWNER DECISION: may the AppImage step download a pinned `appimagetool` | no | `packaging/app/build.sh` (RMX-234)
- OWNER DECISION: must 200 per cent text fit the default 1180 px window | no, goldens at 1920 px | `tests/locales.rs`, then the table layouts (RMX-226)
- OWNER DECISION: wait for Lintel for `F6` region cycling | yes, left out | `keys::table` (RMX-224)
- OWNER DECISION: a pattern card's button label | "Use {name}" | `messages/en-CA/s1-start.toml` (RMX-212)
- OWNER DECISION: hide the menu bar until asked for | hidden | `RemixBuilder::new` in `app.rs` (RMX-212)
- OWNER DECISION: S3's stock-wallpaper and live-environment switches | left out | `screens/wallpapers.rs` (RMX-212)
- OWNER DECISION: open files and folders with the desktop's opener | `xdg-open`, `$REMIX_OPEN` overrides | `child::opener` (RMX-221)
- OWNER DECISION: "Build and test-boot" as the default button | yes when KVM is there | `screens/build.rs` (RMX-221)
- OWNER DECISION: a good build moves to S9 by itself | yes, when on S8 | `flow.rs` (RMX-221)
- OWNER DECISION: the limits for `image.*` and `install.*` | the engine's own ranges | `schema.py` (RMX-97)
- OWNER DECISION: split `afterglow-fork`'s two licences | one component | `data/fork-components.toml` (RMX-108)
- OWNER DECISION: keep `kit --measure-sources` as the engine's one network path | keep it, opt-in | `commands/kit.py` (RMX-121)
- OWNER DECISION: Microsoft files among the user's only warn | warn | `remix-licence` (RMX-123)
- OWNER DECISION: the preview's font | Afterglow UI | `crates/remix-preview/src/mock.rs` (RMX-131)
- OWNER DECISION: what the `retro` pattern sets | `dusk-light`, tiled, 16 px icons, linear mouse | `patterns/retro.toml` (RMX-134)
- OWNER DECISION: what the `kiosk` pattern drops and shows | the stock links, `Graphite`, a placeholder startup program | `patterns/kiosk.toml` (RMX-135)
- OWNER DECISION: may a script's `--json` imply download consent | no | `cmd/licences/fetch.rs` (RMX-138)
- OWNER DECISION: draw shortcuts in the mock when `hide_icons` is set | yes | `mock.rs` (RMX-144)
- OWNER DECISION: convert a wallpaper with the folder's fit | yes | `cmd/add/wallpaper.rs` (RMX-145)
- OWNER DECISION: add `identity` to the engine's schema | keep the Rust fallback | `KeySpec::identity_field` (RMX-149)
- OWNER DECISION: a second cabinet and a hive INF | yes, proven on boots | `delta/` (RMX-64)
- OWNER DECISION: the typography and `welcome.tour` keys | adopted, behind kit features | `schema.py` (RMX-66)
- OWNER DECISION: events on standard output | `--events -` | the spawn in `remix-cli` (RMX-69)
- OWNER DECISION: embed the schema | yes | `remix_model::schema` (RMX-71)
- OWNER DECISION: convert wallpapers at `remix add` in Rust | yes | `cmd/add/wallpaper.rs` (RMX-72)
- OWNER DECISION: the app's extra children | `check`, `doctor`, `licences fetch` | `child.rs` (RMX-73, RMX-213)
- OWNER DECISION: the notices on a remix disc | the fork's plus `REMIX-README.txt` and `REMIX-CHANGES.txt` | the renderers in `notices.py` (RMX-74)
- OWNER DECISION: `[install]` answers on the `v86` image | allowed on a private remix | the `test_only` rule (RMX-76)
- OWNER DECISION: the Windows MSI | a Liminal Installer descriptor only | `packaging/windows/installer/` (RMX-78)
- OWNER DECISION: attach a kit to a fork release | yes, on the owner's go | [release-kit.md](release-kit.md) (RMX-6, RMX-63)
- OWNER DECISION: the repository's name, the app's binary name, and making the repository public | `remix-builder`, `remix-builder`, private | `gh repo rename`, `[[bin]] name`, repository settings (RMX-1.1, RMX-54)

### Next

- **Follow-ups found while building** (each for its owner, none blocking Quill):
  - `remix init` replaces the pattern's `remix.title` with the folder's name; Quill passes `--title` meanwhile (`crates/remix-cli/src/cmd/init.rs`).
  - The first-logon stage took 393 s with Quill's real programs, against about 85 s with placeholders; not diagnosed (the Run-key programs start during that logon and `HOSTLINK.EXE` takes COM1 while `REMIX.CMD` echoes its nonce there). A kept disk (`--keep-image`) and its `remix.log` are the way in.
  - `WARN-LIVE: the live desktop has no link called Applications Manager` on every `hide_icons` build; harmless, the text could say "nothing to remove" (`delta/plan.py`).
  - `image.memory_mb`'s help text (RMX-175).
  - `SOURCE.txt` names packaged sources by the URL's last part, `remix-sources` writes `<id>-<sha8>.<ext>` (RMX-111).
  - The quick-launch area shows four stock icons after Start; no pattern key removes them.
  - `quill-tryme`'s `remove_links` lacks "Applications Manager" (removed anyway by `hide_icons`).
  - S7 lacks the free space after a fetch, the credits and source statement previews, and Hide or Add contact on a warning; sidebar badges are not drawn (RMX-217).
  - The Lintel fixes in [lintel.md](lintel.md), "Fixes wanted from Lintel"; `F6` and log find follow them.
- **Owner's go needed:** push and run CI; trim (WP-RMX-14) to bring the parts under 80 MB; the AppImage download; a fork release with a kit; publishing a CLI bundle for Quill to pin.
- **Optional:** a kit from a newer CI disc of the fork, whose shell honours `HideIcons` and `NoDesktop` (RMX-201).
- **Later:** WP-RMX-16 (WSL 2 and container engines) for Build on Windows.

## 2026-12-06 — Waves 1 to 4 merged: the folder, the engine's recipe and kit, licences, the build driver

### Done

- **Engine.** WP-RMX-18 (package and fork probe), WP-RMX-1 (recipe keys, `schema`, `explain`, `lock`), WP-RMX-4a (licence inventory for the fork disc) and WP-RMX-2 (base kit): `remix-engine` now has `probe`, `doctor`, `schema`, `explain`, `lock`, `inventory` and `kit`, tested on a synthetic disc in CI and on the proxy disc locally (a kit of 620 KiB in 1.6 s; coverage clean on 1,320 disc and 1,108 cabinet files).
- **Rust.** WP-RMX-5 (the workspace, `remix-model`, `remix-events`, the folder commands), WP-RMX-4b (the licence checker), WP-RMX-8 (the preview crate, then `remix preview` and the conversion in `add wallpaper`), WP-RMX-6 (six patterns), WP-RMX-17 (`remix licences` and `remix-sources`) and WP-RMX-7 (`check`, `build`, `verify`). Every `remix` command works and none answers "not built yet". `remix-model` embeds the engine's committed schema, with a drift test on both sides.
- **Decisions.** Every row the packages left in `docs/briefs/*/…-DECISION-ROWS.md` is numbered in [decisions.md](decisions.md): RMX-79 to RMX-90 (WP-RMX-5 and 7, in their own blocks) and RMX-91 to RMX-152 (WP-RMX-18, 1, 4a, 2, 4b, 8, 6, 17, the preview wiring, the schema swap, and two of the orchestrator's calls). `SPEC.md`, `docs/engine.md`, `docs/cli.md`, `docs/README.md`, `README.md` and `AGENTS.md` describe what exists.

### Evidence

Each folder under `~/Documents/Liminal HQ/Remix builder/` has a `NOTES.md` saying what each capture shows and does not verify.

- `WP-RMX-18/`: `probe` on the proxy, the synthetic disc, an old `rl` disc and a text file; `doctor`; the proxy's size budget.
- `WP-RMX-1/`: `explain` of a remix and of one with refused keys, `lock` and `lock --check` with drift, the schema, the pytest run.
- `WP-RMX-4a/`: the inventory on the proxy (from the table and from a fork checkout), coverage, the rendered notices.
- `WP-RMX-2/`: `kit.json`, `base.json`, `sources.json` and the kit tar's listing from the proxy.
- `WP-RMX-4b/`: checker reports for a good package, three failures and the Microsoft warning.
- `WP-RMX-5/`: a transcript of the folder commands against the fake engine, the test patterns and a stand-in disc.
- `WP-RMX-6/`: `remix patterns` and the `remix.toml` that `init` makes from each of the five patterns that resolve (`minimal` waits for trim).
- `WP-RMX-8/`: the mock in all ten schemes, the wallpaper fits; `phase2/` the CLI's `remix preview` output and a converted JPEG.
- `WP-RMX-17/`: a `remix licences` transcript and a 1 GB fetch held in 5.7 MB of memory.
- `WP-RMX-7/`: a `--json` build transcript, the `out/` listing, a receipt, cancel honoured and cancel after the grace.

### Not verified

- **No remix disc exists.** `remix-iso`, `remix-verify` and `remix-image` are stubs; `check`, `build` and `verify` ran only against the fake engine, so no real build, test boot or `v86` image, and the 50 MB resident budget of a build, are measured.
- **`remix` against the real engine fails**: `remix` passes `--memory-max` before the engine command, and the engine does not accept it yet, so `explain`, `lock`, `check` and `build` end with `engine.failed` outside the tests (the fake engine takes the flag). `init` does not hit it.
- **`SOURCE.txt` and `source/` disagree** on packaged file names (RMX-111, RMX-143): `notices.py` names the URL's last part, `remix-sources` writes `<id>-<sha8>.<ext>`.
- **Guesses about the guest**: the registry value types for the desktop and mouse keys (RMX-103), the boot-name rule against FreeLoader (RMX-98), ReactOS's drawing of the converted BMP and the icons; real upstream URLs and HTTPS for `licences fetch`.
- **The app** beyond its window skeleton (WP-RMX-10 is running).

### Owner decisions waiting

New since the last entry; each has a default taken and a one-place swap. The earlier ones below still wait.

- OWNER DECISION: the limits for `image.*` and `install.*` | the engine's own ranges | `engine/src/remix_engine/schema.py` (RMX-97)
- OWNER DECISION: split `afterglow-fork`'s two licences into two components | one component | `engine/src/remix_engine/data/fork-components.toml` (RMX-108)
- OWNER DECISION: keep `kit --measure-sources` as the engine's one network path | keep it, opt-in | `commands/kit.py` and `kit.measure_sources` (RMX-121)
- OWNER DECISION: Microsoft files among the user's only warn | warn | `remix-licence` `warnings` to `checks` (RMX-123)
- OWNER DECISION: the preview's font | Afterglow UI | `FONT_BYTES` in `crates/remix-preview/src/mock.rs` (RMX-131)
- OWNER DECISION: what the `retro` pattern sets | `dusk-light`, tiled, 16 px icons, linear mouse | `patterns/retro.toml` (RMX-134)
- OWNER DECISION: what the `kiosk` pattern drops and shows | the three stock links, `Graphite`, a placeholder startup program | `patterns/kiosk.toml` (RMX-135)
- OWNER DECISION: may a script's `--json` imply download consent | no | `crates/remix-cli/src/cmd/licences/fetch.rs` (RMX-138)
- OWNER DECISION: show shortcuts in the mock when `desktop.hide_icons` is set | yes | `crates/remix-preview/src/mock.rs` (RMX-144)
- OWNER DECISION: convert a wallpaper with the folder's fit | yes | `crates/remix-cli/src/cmd/add/wallpaper.rs` (RMX-145)
- OWNER DECISION: add `identity` to the engine's schema or keep the Rust fallback | keep the fallback | `KeySpec::identity_field` (RMX-149)

### Next

- **The engine's `--memory-max`** as a small branch right after WP-RMX-3 merges (both touch `cli.py`), then a real `remix explain` and `lock` on the proxy.
- **`SOURCE.txt` names** read from `source/manifest.json` (RMX-111), in the same small engine branch or WP-RMX-3.
- **Wave 5:** WP-RMX-3 (Delta assembler `remix-iso`) and WP-RMX-10 (App shell and editing screens) are running; WP-RMX-19 part A (the `quill-tryme` pattern and `docs/quill.md`) can start beside them.
- **Wave 6:** WP-RMX-9 (Test boot `remix-verify`) after WP-RMX-3, with WP-RMX-7's real-engine evidence (an identity build on the proxy disc); WP-RMX-11 after WP-RMX-10.

## 2026-12-05 — Engine in this repository, the fork base and the Quill finish line (planning)

### Done

- **The owner's directives of 2026-12-05 are canonical.** `rl` is retired; the engine is `remix-engine`, standard-library Python in `engine/`, beside the Rust crates (RMX-61, RMX-62). The base is the Afterglow Remaster's disc, with the local proxy `afterglow-65534646.iso` until a fork release (RMX-63, resolving RMX-58). The finish line is packaging, ready for Quill's Try ReactOS page (RMX-75).
- **Two sets of briefs.** [briefs/engine/](briefs/engine/README.md) (WP-RMX-18, 1, 4a, 2, 3, 9, 15, 19, 20, with the fork-disc facts, the contract `INTERFACES.md`, the doc errata and open questions) and [briefs/rust/](briefs/rust/README.md) (WP-RMX-5, 8, 4b, 17, 7, 6, 10, 11, 12, 13). WP-RMX-18 has since merged.
- **Reconciled.** The Rust briefs now copy `INTERFACES.md` exactly; `INTERFACES.md` gained only real gaps (the `-P` invocation, `--events -`, exit 130, `--memory-max`, no network, the kit cache path, `identity` and `pattern`, `remix`'s own protocol additions, who writes the licence package). Every difference is listed in [briefs/RECONCILIATION.md](briefs/RECONCILIATION.md).
- **Decisions.** RMX-61 to RMX-78 reserved and written: the engine, Python here, the fork base, the second-cabinet and hive-INF delta, ten palettes, the typography and Porchlight keys behind kit features, scratch and per-builder target folders, the invocation and lookup, events on standard output, the event and exit contract, the embedded schema, wallpapers converted at `remix add`, the app's extra children, the licence-package split, Quill and the scope of WP-RMX-14, 15, 19 and 20, `[install]` on the `v86` image, the memory cap's method, and the packages now.
- **Plan.** [work-packages.md](work-packages.md) lists all packages with briefs, estimates and dependencies, and nine waves of at most three builders with no shared files. WP-RMX-15, 19 and 20 are in the plan; WP-RMX-14 (trim) is not needed for Quill and stays later.
- **Docs.** `SPEC.md`, `docs/cli.md`, `docs/events.md`, `AGENTS.md`, `CLAUDE.md`, `README.md`, `docs/README.md` and `engine.toml` describe `remix-engine` and the fork base.

### Not verified

- **Everything in the briefs about the fork's Setup:** that `remix.cab`, the hive INF's `HKCU` values, `remix.theme` and `RunOnce` work on a real install (WP-RMX-9 boots them); that the full install reaches the desktop in `v86` at 256 MB and how large its parts are (WP-RMX-19).
- **Every estimate and budget** in the briefs: planners' figures, not measurements.
- **The contract in use.** No Rust code calls the engine yet; `INTERFACES.md` is checked by reading, not by a test.
- **Older topic pages** still describe the `rl` disc in places: `docs/remix-model.md`, `recipe-keys.md`, `registry-values.md` and `licences.md` are rewritten by WP-RMX-1, 2, 3 and 4a; `docs/testing.md`, `packaging.md` and `app-screens.md` keep the corrections listed in [briefs/engine/DOC-ERRATA.md](briefs/engine/DOC-ERRATA.md) until their packages (WP-RMX-20, 13, 10) touch them. `SPEC.md` and `INTERFACES.md` win meanwhile.

### Owner decisions waiting

Each has a default taken and a one-place swap; the full list is in the rows named.

- OWNER DECISION: which disc is the base until a fork release | the proxy `afterglow-65534646.iso` | `[base]` in each folder (RMX-63)
- OWNER DECISION: build a fresh disc of the fork's head now (Porchlight, Afterfetch) | no; `welcome.tour` waits on the `porchlight` feature | the fork's `scripts/ci-build.sh`, then `remix-engine kit` (RMX-63)
- OWNER DECISION: a second cabinet and a hive INF rather than RMX-4's re-cab | yes | WP-RMX-3's `cabinet` stage (RMX-64)
- OWNER DECISION: adopt the typography and `welcome.tour` keys | adopted, behind kit features | WP-RMX-1's schema (RMX-66)
- OWNER DECISION: events on standard output | `--events -` | WP-RMX-7's spawn (RMX-69)
- OWNER DECISION: embed the schema | yes | `remix_model::schema` (RMX-71)
- OWNER DECISION: convert wallpapers at `remix add` in Rust | yes, 1024 × 768 fill | `src/cmd/add/wallpaper.rs` (RMX-72)
- OWNER DECISION: the app spawns `check`, `doctor` and `licences fetch` | yes | `apps/remix-app/src/child.rs` (RMX-73)
- OWNER DECISION: the notices on a remix disc | keep the fork's and add `REMIX-README.txt` and `REMIX-CHANGES.txt` | WP-RMX-4a's renderers (RMX-74)
- OWNER DECISION: trim before Quill | no, later | WP-RMX-14 (RMX-75)
- OWNER DECISION: the `v86` guest's memory | 256 MB | `[image] memory_mb` (RMX-75)
- OWNER DECISION: `[install]` answers on the `v86` image | allowed | WP-RMX-1's `test_only` rule (RMX-76)
- OWNER DECISION: the Windows MSI | a Liminal Installer descriptor only | `packaging/windows/installer/` (RMX-78)
- The open calls in [briefs/engine/OPEN-QUESTIONS.md](briefs/engine/OPEN-QUESTIONS.md) and [briefs/rust/OPEN-QUESTIONS.md](briefs/rust/OPEN-QUESTIONS.md) not named here keep their defaults; WP-RMX-18's requested rows (`briefs/engine/WP-RMX-18-DECISION-ROWS.md`) still need ids.

### Next

- **Wave 2, running:** WP-RMX-1 (Recipe keys, schema, explain and lock) and WP-RMX-8 (Preview and wallpaper conversion); add WP-RMX-5 (Rust workspace and the remix folder) as the third builder.
- **Then** waves 3 to 9 of [work-packages.md](work-packages.md): the licence inventory and checker with the build driver, the kit with the licence manager and patterns, the delta with the app shell and the Quill pattern, the test boot with the build screens, the `v86` image with the accessibility pass, the engine zipapp with the Quill end-to-end run, and packaging.
- **Lead setup:** the Lintel symlink for app worktrees (`briefs/rust/OPEN-QUESTIONS.md`), and ids for WP-RMX-18's rows.

## 2026-12-05 — Scaffold and specification (WP-RMX-0)

### Done

- **The repository.** `liminal-hq-labs/remix-builder`, private, made from `labs-template` and initialized with its script; merge commits only, squash and rebase merging off, branches deleted on merge, auto-merge allowed, issues and projects on, wiki and discussions off, read-only workflow token, topics, and Porchlight's labels plus `cli`, `app`, `licences` and `engine` (the retro-edition labels removed). The hero's flask is Afterglow rose and violet.
- **Three stacked pull requests:** [#1](https://github.com/liminal-hq-labs/remix-builder/pull/1) (template init, id registry, CI), [#2](https://github.com/liminal-hq-labs/remix-builder/pull/2) (Cargo workspace, CLI scaffold, app window) and [#3](https://github.com/liminal-hq-labs/remix-builder/pull/3) (specification and docs). Nothing is merged; the orchestrator merges.
- **Workspace.** `remix-model`, `remix-cli` (binary `remix`), `remix-licence`, `remix-preview` on Rust 1.98.0, holding only types and codes. Every command the plan names answers "not built yet" with its work package; `--json` gives an event-protocol error; tests run the binary.
- **App.** `apps/remix-app`, its own workspace on Lintel by local path, opens a window with Lintel's title bar, a heading, a lede and a status bar (RMX-1.2).
- **Docs.** `SPEC.md`, and the plan split into topic pages with a section map in [README.md](README.md): the model, recipe keys, registry values (with the typography and Porchlight proposals), the CLI, the event protocol, licences, the app's screens and strings, Lintel, packaging, testing and work packages. `docs/decisions.md` holds RMX-1 to RMX-44 from the plan's owner decisions with their defaults, RMX-1.1 and RMX-1.2 (own repository, the app's own workspace), RMX-5.1, RMX-45 to RMX-50 (typography, proposed) and RMX-51 to RMX-60.
- **CI.** Markdown, headers, banner, shell scripts, workflows, decision ids, format, clippy and tests, each its own job, gated by `CI result`. Pull requests are checked whatever their base, so stacked ones are too.

### Evidence

- `~/Documents/Liminal HQ/Remix builder/Scaffold/01-remix-app-window-xvfb.png`: the app's window on a private Xvfb display with the CPU renderer — Lintel's title bar with "Remix Builder" and three window buttons, the heading and lede, and the status bar's unofficial line. It does not show Wayland, a real desktop, the GPU backend, scaling or a screen reader.

### Not verified

- **Nothing works yet.** No command has behaviour; no remix, kit or disc was made. The plan's budgets (2 to 4 minutes a disc, 5 GB scratch, binary sizes) are its estimates.
- **The app** beyond one Xvfb frame: not on Wayland, a real GNOME or KDE session, Windows, the GPU backend or with a screen reader; not in CI (Lintel has no remote).
- **The typography and Porchlight proposals** against a built fork disc: the fork has no release, and how a delta adds registry values to the fork's disc is not designed (RMX-58).
- **Branch protection.** The ruleset that requires `CI result` (the siblings' "Default branch: CI result must pass") could not be created: the organisation's free plan has no rulesets for private repositories (HTTP 403). It is one `gh api -X POST repos/liminal-hq-labs/remix-builder/rulesets` call when the repository is public. Secret scanning is likewise a public-repository feature on this plan.
- **What the plan itself did not verify** still stands (its §12): re-cabbing `afterglow.cab` in a real Setup, `gcab -x` byte-exactness, a non-Dusk scheme applied at the first logon, renamed boot entries in FreeLoader, the WSL 2 and macOS engine paths, the packaged-source sizes, anything legal.

### Conflicts found between the plan, the brief and reality

- **Lintel is not stubs.** The brief and Lintel's own README say "mostly stubs"; its code and progress log show waves 1 to 7 and later packages built (chrome, form controls, menus with popups, lists, tree, progress, log view, dialogs, file picker, ribbon, About, a headless harness). The plan's gates for the app (after Lintel's waves 5 and 6) are met as far as the waves go ([lintel.md](lintel.md)).
- **Lintel has three gaps the plan did not list** (RMX-60): no way for an app to add its own message catalogue, no exported text adapter, and a winit patch every app must repeat. The tree view the plan listed as missing exists.
- **"Non-default workspace member" cannot work** with a path dependency CI does not have: Cargo loads every member's manifest. The app is its own workspace instead (RMX-1.2).
- **Which disc is the base** (RMX-58). The plan's delta is designed for the disc `rl` publishes. Since 2026-12-04 Afterglow's development is the source fork, whose disc has no `afterglow.cab`, `AGSETUP.CMD` or `rl` payload manifest, and the settings this brief asks remixes to write (typography, Porchlight) exist only in the fork.
- **Gamma and contrast are one value** (RMX-50). The brief lists `FontSmoothingGamma` and `FontSmoothingContrast`; the fork, like Windows, stores the contrast in `FontSmoothingGamma` and has no `FontSmoothingContrast`.
- **`AFTERGLOW_PORCHLIGHT` is a build switch**, which a delta cannot set; a remix uses the machine value `Autostart` = 0 the fork documents instead, and `off` waits for trim on the disc (RMX-59).
- **An ISO is released now.** `reactos-liminal` `v0.1.0-rc.3` (pre-release) carries the Afterglow ISO, which the plan assumed did not exist yet; no release carries a remix kit (RMX-5.1).
- **No `remix kit`.** The brief's list of subcommands included `kit`; the plan has `rl kit` in the engine and no `remix kit`, so the CLI has none (RMX-55).

### Owner decisions waiting

Each has a default taken; the owner can swap any of them in one place.

- OWNER DECISION: which Afterglow disc a remix starts from | `rl`'s published disc now; a fork base later as WP-RMX-18 | `[base]` gains a `kind`, and WP-RMX-18 moves ahead of WP-RMX-3 (RMX-58)
- OWNER DECISION: adopt the `[typography]` table | proposed as in [registry-values.md](registry-values.md), fork base only | that page and WP-RMX-1's schema (RMX-45 to RMX-50)
- OWNER DECISION: adopt the `welcome.tour` key | proposed, `menu` through `Autostart` = 0, `off` disabled until trim on the disc | [registry-values.md](registry-values.md) (RMX-59)
- OWNER DECISION: the repository's name | `remix-builder` | `gh repo rename` (RMX-1.1)
- OWNER DECISION: the app's binary name | `remix-builder` | `[[bin]] name` in `apps/remix-app/Cargo.toml` (RMX-54)
- OWNER DECISION: attach the remix kit to the next release once `rl kit` exists | yes | `reactos-liminal` `release.yml`, only on the owner's go (RMX-5.1, RMX-6)
- OWNER DECISION: the `rl` pin | `v0.1.0-rc.3` (`8cf8f62b`) | `engine.toml` (RMX-53)
- OWNER DECISION: making the repository public | private until the owner flips it; then add the ruleset and secret scanning | repository settings (RMX-1.1)
- RMX-2 to RMX-44 keep the defaults the plan's planner took on 2026-12-03 ([decisions.md](decisions.md)).

### Next

- **WP-RMX-5 (Rust workspace and the remix folder)** is the first real package: `remix-model`'s folder layout, ownership marker, safe paths (ported from `rl`'s `safepaths`), staged promotion and journal, `toml_edit` editing against a fixture schema, and the commands `init`, `patterns`, `set`, `unset`, `add`, `remove`, `explain`, `diff` (recipe part), `journal`, `lock` and `doctor`. Estimate: about 3 builder-days for one Sonnet builder, plus half a day of lead review; it does not wait for the engine, because it uses a fixture schema until `rl schema` exists.
- **Beside it:** WP-RMX-1 (Recipe keys for remixes) in `reactos-liminal`, so `rl schema --json` replaces the fixture; and either WP-RMX-8 (Preview and wallpaper conversion) or WP-RMX-4b (Licence package checker), which own separate crates.
- **Before WP-RMX-10 (App shell and editing screens):** raise RMX-60's two gaps with Lintel's lead (an app catalogue hook and an exported text adapter), and get the owner's answer on RMX-58, because a fork base changes what the Appearance and Boot screens offer.
- **When the repository goes public:** create the `CI result` ruleset and turn on secret scanning.
