# Open questions

Contradictions between the docs, the owner's directives of 2026-12-05 and the facts in [FORK-DISC.md](FORK-DISC.md), and the calls that are the owner's. Each has a default the briefs already take, so no package waits. Decision ids are not reserved here; the lead reserves a block (`scripts/next-id.sh RMX COUNT OWNER`) and turns each accepted line into a `docs/decisions.md` row.

## Owner decisions

- OWNER DECISION: which disc is the base until the fork has a release | the local fork disc `afterglow-65534646.iso` (commit `65534646eb6c`, SHA-256 `832958e5…bdde`), copied to `/mnt/games/scratch/remix-builder/base/` | `[base]` in every remix folder and `REMIX_TEST_ISO` in the briefs; a fresh disc of the fork's head (with Porchlight and Afterfetch) is a RosBE build away
- OWNER DECISION: build a fresh disc of the fork's head now, so the kit carries Porchlight and Afterfetch | no: keep the proxy and gate `welcome.tour` on the `porchlight` feature | run the fork's `scripts/ci-build.sh` or take a CI push artefact, then re-run `remix-engine kit`
- OWNER DECISION: the engine's name and command | `remix-engine` (package `remix_engine`, folder `engine/`) | `engine/pyproject.toml` `[project] name` and `[project.scripts]`
- OWNER DECISION: the engine's language | Python, standard library only, Python 3.12 or later, as the directive says | `engine/pyproject.toml` `requires-python`
- OWNER DECISION: the work folder | `$REMIX_WORK`, default `~/.cache/remix-builder`; on this machine `/mnt/games/scratch/remix-builder/work` | `engine/src/remix_engine/work.py`
- OWNER DECISION: how the delta adds files | a second cabinet `remix.cab` with `remix.inf` beside `reactos.cab` (the fork has no `afterglow.cab` to re-cab, so RMX-4's "no third cabinet" is met: it is the second) | WP-RMX-3's `cabinet` stage
- OWNER DECISION: how the delta writes registry values | a hive INF `remixreg.inf` appended to `[HiveInfs.Install]`, applied by text-mode Setup, `HKCU` lines reaching every new user through the Default User hive | WP-RMX-3's `delta/hiveinf.py`; the alternative is a first-logon `reg import`, which reaches only the first user
- OWNER DECISION: how a colour scheme and wallpaper reach the installed system | `[Shell] CustomDefaultThemeFile` names the palette's `.theme`, or a generated `remix.theme` when the wallpaper or fit differs | WP-RMX-3; fallback (if WP-RMX-9 shows the Appearance page does not take a new `.theme`): the palette's own `.theme` plus the wallpaper value in `remixreg.inf`
- OWNER DECISION: the ten palettes | all ten (Dusk, Ember, Aurora, Graphite, Indigo, dark and light), replacing RMX-19's eight | WP-RMX-1's `appearance.scheme` choices
- OWNER DECISION: the live environment | unchanged registry; the theme, wallpapers and desktop links follow the remix; `explain` says which keys do not reach the live disc | WP-RMX-3's `live` stage; a later package could rebuild the live hives with ReactOS's `mkhive`
- OWNER DECISION: the installed boot entry's name | not changeable on the fork base (`ReactOS (Afterglow)` is compiled into Setup); `[boot]` renames the disc's own entries only; `boot.entry_name` is refused | WP-RMX-1's schema; a first-logon edit of `C:\freeldr.ini` is the possible swap
- OWNER DECISION: the first-logon script | only when needed (shortcuts, removed links, files outside the Windows folder), as `REMIX.CMD` from HKLM `RunOnce`; the test install CD always carries one to report its nonce | WP-RMX-3's `delta/firstlogon.py`
- OWNER DECISION: unattended answers on the `v86` image | allowed (`[install]`, automatic logon), because the image is a finished system, not an installer; the published disc still refuses them (RMX-36) | WP-RMX-1's `test_only` rule and WP-RMX-15
- OWNER DECISION: the notices on a remix disc | keep the fork's `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt` and `LICENSES/` as they are and add `REMIX-README.txt` and `REMIX-CHANGES.txt` (the plan's `NOTICE.txt` and `CHANGES.txt` section 7 do not exist on the fork disc) | WP-RMX-4a's renderers
- OWNER DECISION: the remix disc's publisher and preparer | the base's ("Liminal HQ Labs (unofficial ReactOS remaster)") | `isowrite.py`; a remix author's own line is the alternative
- OWNER DECISION: which ISO writer | whichever of `mkisofs` (cdrtools) or `genisoimage` the host has, recorded in the payload; byte identity is promised per host and writer, not across them | `isowrite.py` and `engine.toml` `[tools]`
- OWNER DECISION: `welcome.tour = "menu"` on a base without Porchlight | accepted as a no-op with a warning, so `quill-tryme` builds on the proxy and on a newer disc alike | WP-RMX-1's `needs` rule for keys that only turn a feature off
- OWNER DECISION: where Quill's remix folder lives | in Quill's repository (`site/try-reactos/remix/`), filled by Quill's script; this repository keeps only the `quill-tryme` pattern and the contract | `docs/quill.md` (WP-RMX-19)
- OWNER DECISION: how Quill calls the builder before the Rust build driver exists | `scripts/build-v86.sh`, a thin chain of engine commands; `remix build --target v86` later | WP-RMX-19
- OWNER DECISION: "Sound test" and the Windows 3.x Quill shortcut in the try-me remix | Windows 3.x kept when WineVDM is on the disc and its path is confirmed; "Sound test" dropped | `patterns/quill-tryme.toml`
- OWNER DECISION: the v86 guest's memory | 256 MB as Quill's page sets today; raise to 384 MB only if a full fork install does not reach the desktop at 256 | Quill's `index.html` and `[image] memory_mb`
- OWNER DECISION: trim on the fork disc | still later (WP-RMX-14), though the fork's sibling `reactos.inf` makes it possible without changing `reactos.cab`; the try-me parts will be larger than QAGRR's for now | WP-RMX-14
- OWNER DECISION: engine CI | two jobs (`Engine lint`, `Engine tests`) on `ubuntu-24.04` with apt-installed tools, plus `Engine package` later; no project image | `.github/workflows/ci.yml` (WP-RMX-18, WP-RMX-20)
- OWNER DECISION: how `remix` finds the engine | `$REMIX_ENGINE`, then `remix-engine.pyz` beside the binary, then `../share/remix-builder/`, then `engine/src` in a checkout | WP-RMX-20's lookup, implemented by WP-RMX-5
- OWNER DECISION: the typography table and `welcome.tour` (RMX-45 to RMX-50, RMX-59) | adopted as WP-RMX-1's keys, since the fork is now the base and the hive INF can write them | WP-RMX-1's schema; drop a key by removing its row
- OWNER DECISION: the Rust crates that depended on `rl` | WP-RMX-5 and WP-RMX-7 keep their scope and swap `rl` for `remix-engine`; WP-RMX-6's patterns are re-cut for the fork keys | `docs/work-packages.md`

## Contradictions found

- **The plan's delta does not fit the fork disc.** RMX-4, `docs/remix-model.md` "How the delta is applied" and SPEC "The remix model" re-cab `afterglow.cab` and regenerate `AGSETUP.CMD`, `FLA1.INI` and `[AfterglowLive]`; the fork disc has none of them. Resolved by the second cabinet and hive INF above.
- **Eight schemes against ten palettes.** RMX-19 and `docs/recipe-keys.md` list eight (without Indigo); the fork ships ten `.theme` files and its Setup page offers five palettes in two modes.
- **NC wallpapers.** RMX-11, `WARN-NONCOMMERCIAL` and `LIC-CREDIT` assume the stock CC-BY-NC wallpapers sit in `reactos.cab`; the fork builds with `ENABLE_WALLPAPERS` off, so none is on the disc.
- **Boot entry names.** RMX-9 and `boot.entry_name` assume the installed menu comes from a file on the disc (`FLA1.INI`); on the fork, Setup's C code writes it.
- **`artefact.kind`.** `docs/events.md` gives the `artefact` event a `kind` field while every event already has `kind`; INTERFACES.md renames it `kind_of`. The Rust event types (WP-RMX-7) must follow.
- **The first demo names an old-pipeline disc.** `docs/work-packages.md`'s first demo uses `~/.cache/reactos-liminal/dist/afterglow-remaster.iso`, which is an `rl` disc (`i386/afterglow.cab`, SHA-256 `83e3f9b8…`), and the app's status-bar mock shows the same sum.
- **`engine.toml` pins a retired engine.** RMX-53 and the file pin `rl` `v0.1.0-rc.3`.
- **The disc on disk changes under us.** The fork disc of commit `338e40b`, the newest local one, was deleted from `/mnt/games/scratch` while this research ran (other agents clean that folder). The proxy is now a copy in `/mnt/games/scratch/remix-builder/base/`; nothing else under `/mnt/games/scratch` should be relied on.
- **Porchlight is merged but on no disc.** `docs/registry-values.md` says the fork has no release (true) and treats Porchlight as present; it is on the fork's default branch (`assets/afterglow/apps.toml`) but on neither local fork disc.
- **QAGRR relied on a trim and on `rl` settings files.** `docs/recipe-keys.md` "Quill as a recipe" and RMX-24 assume the `v86` target runs `rl install`, `rl image`, `rl parts` and `rl manifest` and that QAGRR extends the compact recipe; with `rl` retired and no trim on the fork, the try-me image is a full install built by `remix-image`.

## Not verified by this research

- That the hive INF's `HKCU` values, the `remix.theme` path, `HideIcons`, `%SystemRoot%` in `RunOnce`, and an absolute `\Quill` directory in `remix.inf` work on the fork's Setup: read from source, not booted (WP-RMX-9 settles each).
- That Setup's second stage installs the AC'97 driver when QEMU presents the card, and that v86's AC'97 then works with it (WP-RMX-15, WP-RMX-19).
- That the fork's full install reaches the desktop in v86 at 256 MB, and how big its parts and state are against QAGRR's (WP-RMX-19).
- That the fork's unattended install leaves automatic logon on (WP-RMX-15).
- That WineVDM installs `otvdmw.exe` at `C:\Program Files\otvdm\` on the fork (WP-RMX-9's frames).
- Any timing or size budget in the briefs: estimates, not measurements.
