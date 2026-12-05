# Packaging and hosts

Which hosts build, run and test-boot a remix, and how the app ships. Lintel's actual state is in [lintel.md](lintel.md). Written from the remix builder plan of 2026-12-03 (`PLAN.md` in `~/Documents/Liminal HQ/Remix builder/`, which stays outside the repository); numbers such as 3.3 or §2.1 are the plan's sections, mapped in [README.md](README.md). This copy is the one to change.

| Host | App | Engine (`remix build`) | Test boot |
|---|---|---|---|
| Linux x86_64 | yes: a tarball and an AppImage (RMX-17) | **yes**: Python 3.12, `xorriso`, `gcab 1.6`, `genisoimage 1.1.11`, all apt packages on Ubuntu 24.04 (docs/release.md) | yes with KVM; without KVM the install takes hours (Quill's QAGRR workflow note), so the app offers build without test boot |
| Windows 10 and 11 | after the toolkit's Windows platform package (Lintel WP-UIK-15, its wave 7): MSI, made with Liminal Installer (RMX-17) | later, through WSL 2: the app runs `wsl.exe --exec remix build --events` in a pinned distribution. Not verified | only where WSL 2 exposes KVM (nested virtualisation on Windows 11); not verified |
| macOS | later: the toolkit plan puts macOS out of scope for v0 (Lintel UIK-5), so an unsigned `.app` in a `.dmg` waits for it | later, through a pinned Linux container (RMX-16); a native run with Homebrew tools is untested (`genisoimage` 1.1.11 and `gcab` availability unknown; a different writer gives different bytes, which `rl doctor` reports) | QEMU without KVM: x86 is emulated on Apple silicon and slow; Intel Macs could use HVF; not verified |

What works only on Linux first: everything that builds, and the app itself while the toolkit is Linux-only. Once the app runs on Windows (and later macOS) it opens, edits, checks the licence package and previews there, because those are Rust and need no engine; Build is disabled with the reason until the WSL or container engine package lands. The `remix` CLI's editing, licence and preview commands build for all three today, since they need no toolkit.

## Against the toolkit plan

The sibling plan (`~/Documents/Liminal HQ/Rust UI toolkit/PLAN.md`, read after this plan was drafted) names the toolkit **Lintel** (`~/source/liminal-hq-labs/lintel`, local first), builds it on winit, parley, AccessKit and vello_cpu with softbuffer, falls back to egui and eframe 0.38, and says the remix builder can start against it after its wave 5 (window chrome, form controls, menus) with rough screens until wave 6 (lists, progress and log view, dialogs and file picker). Its spike is WP-UIK-0, about 2 builder-days; the widget set about 25 to 35 more. Consequences here:

- WP-RMX-10 starts after Lintel wave 5, WP-RMX-11 after wave 6 (the log view is WP-UIK-12). The CLI path to the first demo does not wait for either.
- Lintel v0 is Linux (Wayland and X11), Windows in its wave 7, macOS out of scope (its UIK-5), so the app ships on Linux first (section 7).
- Its first widget set covers most of [app-screens.md](app-screens.md)'s list. Gaps to raise with the toolkit lead: a **tree view with sizes** (the "Show changes" file diff), **tables with columns** (its List is virtualised and multi-select, columns not stated), an **image view** with scaling and alt text (thumbnails, preview, screenshots), and **find in the log view** (its plan says "later"; this plan needs it in WP-RMX-11). Until they land, the diff shows as an indented list, tables as lists with fixed columns, and find waits.
- Its harness (`lintel-test`: scripted input, PNG goldens at 1× and 2×, accessibility dump goldens, `LINTEL_UPDATE_GOLDEN=1`) is the one the screenshot gates in section 8 use; its `Proxy<Msg>` is how the app streams `remix build` events to the UI thread.
- If the owner takes the toolkit's egui fallback, the app's screens are re-cut on it; `remix-model`, the CLI, the checker and the preview are unaffected.
