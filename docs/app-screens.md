# The app

Remix Builder, the native app on [Lintel](lintel.md): how it behaves, then every screen as a wireframe with every string it needs. The strings below are the plan's first wording; the words the app now shows are in `apps/remix-app/messages/en-CA/` and follow the [glossary](app-glossary.md) (RMX-364). Written from the remix builder plan of 2026-12-03 and its `SCREENS.md` (both in `~/Documents/Liminal HQ/Remix builder/`, which stay outside the repository); numbers such as 3.3 or §4 are the plan's sections, mapped in [README.md](README.md). This copy is the one to change.

Native, on the Liminal HQ Rust UI toolkit, in the Liminal HQ style the toolkit review describes: dark first (Afterglow tokens from `tokens.json`), a 40 px header bar with GNOME-style round buttons on the right, a 220 px sidebar, a 28 px status bar, dialogs as child windows, every string from a message catalogue, sentence case, Canadian English. The screens and their strings follow, under "Screens and strings".

## Screens

1. **Start**: new from a pattern (cards), open a folder, recent remixes, the base disc in use.
2. **Appearance**: colour scheme, visual style on or off, display size, icon size, the desktop preview.
3. **Wallpapers and icons**: Afterglow scenes as a checklist with thumbnails, the user's own wallpapers, the default, the fit; shortcut icons.
4. **Apps and files**: components, files by destination, shortcuts, programs started at logon.
5. **System trim**: the profile (Full or Compact), the groups to leave off on top of it and the groups of the profile to keep, with what the choice is worth on the target (WP-RMX-14).
6. **Boot and branding**: remix title, author, contact, version, volume label, boot entry names, regional formats.
7. **Licences and sources** (the licence manager, 3.5): components, the user's files and their optional declarations, packageable sources with sizes and fetch state, the checks and the warnings, credits and the source statement, and "not legal advice".
8. **Check and build**: the preflight list, the build with stages and a live log, cancel, the test boot.
9. **Result**: the ISO with its sum and size, the licence package, the screenshots of the test boot, open the folder, copy the CLI commands.

## During a 10 to 20 minute build

`remix build --test-boot` on a Linux host with KVM: about 2 to 4 minutes for the disc (extract, cabinet, write, read back; a budget to measure, not a measurement) and about 10 to 15 for the test boot (the install takes three to five minutes with KVM per docs/release.md, then the first logon, its restart and the screenshots). The Build screen shows:

- the stage list (from the `stage` events) with the current one highlighted, its elapsed time and the stage's typical time from the last receipt;
- a determinate bar where a stage reports progress (writing the cabinet, writing the ISO), an indeterminate one where it cannot (Setup inside QEMU), never a fake percentage;
- the live log, virtualised, with a filter (all, warnings, errors) and find; the newest line stays in view unless the user scrolls up;
- the latest QEMU screenshot during the test boot, refreshed when the engine sends an `artefact` event (taken through the QEMU monitor, as `rl` does; nothing captures the host screen);
- "You can keep editing; changes apply to the next build" — the folder is snapshotted at build start (the recipe and lock digests are in the receipt), and the app marks the result stale if the folder changed since.

## Errors in plain language

Every `error` event carries a `code`. The app maps codes to a title, what happened and what to do, with the technical text folded under "Details" and a copy button; unknown codes show the engine's message as is. Examples (all below): not enough disk space, a tool missing or the wrong version, KVM not available, the base disc does not match its sum, a file declared but missing, a licence check failed (with the component named), the test boot did not reach the desktop, the first-logon script reported a failure (with the action).

## It never runs QEMU itself

The app starts `remix --json build [--test-boot]` as a child process in its own process group and reads its event stream; the only other children are `remix --json check`, `lock` (run by the check when the remix needs preparing, RMX-351), `doctor` and `licences fetch --yes` and the desktop's opener (RMX-213). Cancel asks first and sends SIGTERM to that child only, by the PID the app holds; `remix` forwards it to the engine, which stops QEMU (RMX-85). After 30 seconds without `done` the app ends its own child's group and says so (RMX-214). The staged output is left for diagnosis and the previous `out/` is untouched. The app never opens a disk image, never writes `out/`, and never runs the engine or QEMU itself.

## Accessibility and keyboard

- Every control has an accessible name and role in the toolkit's accessibility tree (AccessKit per the toolkit review); the tree is a golden (the li-retro `describe()` idea).
- Keyboard first: every action reachable without a pointer; `F6` and `Shift+F6` cycle the regions: the sidebar and the content (the status bar is a region and a landmark, but holds nothing to focus, so `F6` skips it); a region draws no frame of its own, and the focus ring shows on the focused control only, after a key moved the focus; `Ctrl+1` to `Ctrl+9` go to the screens; `Ctrl+B` checks and builds; `Ctrl+Shift+B` builds and test-boots; `Esc` closes a dialog; `Ctrl+L` goes to the log; `Ctrl+F` opens its filter (Lintel's log view has no find); `F10` or a lone `Alt` opens the menu bar; menus show their shortcuts.
- Focus is a 2 px accent outline and always visible; status is never colour alone (an icon and a word); text scales to 200% without clipping; reduced motion honoured; light and dark themes.
- The build's progress is announced as a polite live region at most every 10 seconds ("Stage 4 of 9, writing the cabinet"), errors assertively once.
- Pseudo-locales `en-XA` (30% longer) and `ar-XB` (right to left) render every screen without clipping, as the toolkit review's i18n check requires.

## Screens and strings

The app's screens as wireframes, with every string they need. Layout follows the Liminal HQ style as the toolkit review records it (`~/Documents/Liminal HQ/Rust UI toolkit/REVIEW.md`): a 40 px header bar with the title centred and GNOME-style round buttons on the right, a 220 px sidebar, content up to 960 px wide, a 28 px status bar, controls 28 px tall, dialogs as child windows of the main window. Dark Afterglow tokens by default. Strings are sentence case, Canadian English, and live in the message catalogue under the keys shown; `{name}` is a substitution.

Wireframes are 100 columns wide; `(•)` is a selected radio, `[x]` a ticked box, `[ Button ]` a button, `[v]` a drop-down, `▸` the current sidebar row, `○ ● ✓ × !` status marks (always beside a word, never colour alone).

### The frame (every screen)

```text
┌──────────────────────────────────────────────────────────────────────────────────────────────────┐
│ ☰                              Sunset — Remix Builder                                ( – )( □ )( ✕ )│  header bar 40 px
├────────────────────┬─────────────────────────────────────────────────────────────────────────────┤
│  Sunset            │                                                                             │
│  ~/Remixes/sunset  │                         (screen content)                                    │
│                    │                                                                             │
│ ▸ 1 Start          │                                                                             │
│   2 Appearance     │                                                                             │
│   3 Wallpapers     │                                                                             │
│     and icons      │                                                                             │
│   4 Apps and files │                                                                             │
│   5 System trim    │                                                                             │
│   6 Boot and       │                                                                             │
│     branding       │                                                                             │
│   7 Licences and   │                                                                             │
│     sources     ⚠2 │                                                                             │
│   8 Check and build│                                                                             │
│   9 Result         │                                                                             │
│                    │                                                                             │
├────────────────────┴─────────────────────────────────────────────────────────────────────────────┤
│ Base: Afterglow for ReactOS v0.2.0 (83e3f9b8…) · Saved · Last build: none                Ctrl+B Build│  status bar 28 px
└──────────────────────────────────────────────────────────────────────────────────────────────────┘
```

| Key | String |
|---|---|
| `app.title` | Remix Builder |
| `app.window_title` | {remix} — Remix Builder |
| `nav.start` | Start |
| `nav.appearance` | Appearance |
| `nav.wallpapers` | Wallpapers and icons |
| `nav.apps` | Apps and files |
| `nav.trim` | System trim |
| `nav.branding` | Boot and branding |
| `nav.licences` | Licences and sources |
| `nav.badge_warnings` | {count} warnings |
| `nav.build` | Check and build |
| `nav.result` | Result |
| `nav.badge_problems` | {count} problems to fix |
| `status.base` | Base: {title} ({sha}) |
| `status.saved` | Saved |
| `status.unsaved` | Changes not saved |
| `status.last_build_none` | Last build: none |
| `status.last_build` | Last build: {when}, {outcome} |
| `status.stale` | The folder changed after the last build |
| `menu.file` | File |
| `menu.new` | New remix… |
| `menu.open` | Open remix folder… |
| `menu.open_recent` | Open recent |
| `menu.reveal` | Show folder in file manager |
| `menu.show_commands` | Show as commands… |
| `menu.preferences` | Preferences… |
| `menu.quit` | Quit |
| `menu.edit` | Edit |
| `menu.undo` | Undo {action} |
| `menu.redo` | Redo {action} |
| `menu.view` | View |
| `menu.menu_bar` | Show menu bar |
| `menu.build` | Build |
| `menu.check` | Check |
| `menu.build_only` | Build |
| `menu.build_and_boot` | Build and test-boot |
| `menu.cancel_build` | Cancel build |
| `menu.help` | Help |
| `menu.shortcuts` | Keyboard shortcuts |
| `menu.about` | About Remix Builder |

### S1 Start

```text
│  Make your own Afterglow for ReactOS                                                        │
│  A remix starts from the published Afterglow disc and changes what you choose.              │
│                                                                                             │
│  Start from a pattern                                                                       │
│  ┌─────────────────┐ ┌─────────────────┐ ┌─────────────────┐ ┌─────────────────┐            │
│  │ [thumbnail]     │ │ [thumbnail]     │ │ [thumbnail]     │ │ [thumbnail]     │            │
│  │ Afterglow       │ │ Dark            │ │ Retro           │ │ Kiosk           │            │
│  │ The published   │ │ Graphite colours│ │ ReactOS's own   │ │ One app, one    │            │
│  │ disc, unchanged │ │ and dark walls  │ │ look, Afterglow │ │ wallpaper, no   │            │
│  │                 │ │                 │ │ wallpapers      │ │ clutter         │            │
│  └─────────────────┘ └─────────────────┘ └─────────────────┘ └─────────────────┘            │
│  ┌─────────────────┐ ┌─────────────────┐                                                    │
│  │ Quill-style     │ │ Minimal         │                                                    │
│  │ An app folder,  │ │ Needs a trimmed │                                                    │
│  │ its shortcuts   │ │ disc — not yet  │                                                    │
│  │ and a wallpaper │ │ available       │                                                    │
│  └─────────────────┘ └─────────────────┘                                                    │
│                                                                                             │
│  Name  [ Sunset                          ]   Folder  [ ~/Remixes/sunset        ] [ Choose… ]│
│                                                                    [ Create remix ]         │
│  ─────────────────────────────────────────────────────────────────────────────────────────  │
│  Or open a remix folder                                [ Open folder… ]                     │
│  Recent:  Sunset  ~/Remixes/sunset  · yesterday                                             │
│           Lab demo  ~/Remixes/lab-demo  · 3 days ago                                        │
│                                                                                             │
│  Base disc  Afterglow for ReactOS v0.2.0 · 83e3f9b8… · not downloaded yet   [ Change… ]     │
```

| Key | String |
|---|---|
| `start.heading` | Make your own Afterglow for ReactOS |
| `start.lede` | A remix starts from the published Afterglow disc and changes what you choose. |
| `start.patterns` | Start from a pattern |
| `pattern.afterglow.title` | Afterglow |
| `pattern.afterglow.summary` | The published disc, unchanged |
| `pattern.dark.title` | Dark |
| `pattern.dark.summary` | Graphite colours and no desktop icons |
| `pattern.retro.title` | Retro |
| `pattern.retro.summary` | ReactOS's own look with the Afterglow wallpapers |
| `pattern.kiosk.title` | Kiosk |
| `pattern.kiosk.summary` | One app, one wallpaper, no clutter |
| `pattern.quill_style.title` | Quill-style |
| `pattern.quill_style.summary` | An app folder, its shortcuts and a wallpaper of its own |
| `pattern.minimal.title` | Minimal |
| `pattern.minimal.summary` | A smaller system with fewer programs |
| `pattern.unavailable` | Needs something this base cannot apply |
| `start.name` | Name |
| `start.folder` | Folder |
| `start.choose` | Choose… |
| `start.create` | Create remix |
| `start.open_heading` | Or open a remix folder |
| `start.open` | Open folder… |
| `start.recent` | Recent |
| `start.recent_item` | {name} · {path} · {when} |
| `start.base` | Base disc |
| `start.base_value` | {title} · {sha} · {state} |
| `start.base_not_downloaded` | not downloaded yet |
| `start.base_ready` | ready |
| `start.base_change` | Change… |
| `start.error_folder_not_empty` | That folder already has files that Remix Builder did not make. Pick an empty folder or a remix folder. |
| `start.error_folder_unsafe` | Remix Builder will not write to {path}: {reason} |

### S2 Appearance

```text
│  Appearance                                                                                 │
│                                                                                             │
│  Colour scheme                                    Preview, not a screenshot                 │
│  (•) Dusk            ( ) Dusk light               ┌───────────────────────────────────────┐ │
│  ( ) Ember           ( ) Ember light              │ [wallpaper, cropped as the guest will]│ │
│  ( ) Aurora          ( ) Aurora light             │   ┌──────────────────────┐            │ │
│  ( ) Graphite        ( ) Graphite light           │   │▓▓ My Computer   ▓▓▓▓▓│ title bar  │ │
│                                                   │   │                      │ in scheme  │ │
│  ⓘ The boot screen, the logon screen and          │   └──────────────────────┘            │ │
│    text-mode Setup stay in Dusk colours.          │ [■ Start]▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒ 12:00│ │
│                                                   └───────────────────────────────────────┘ │
│  Visual style   [x] Use the Afterglow style       [ Open full size ]                        │
│                                                                                             │
│  Display size   [ 1024 × 768        v]                                                      │
│  Desktop icons  [ 32 px             v]   [ ] Hide the stock desktop icons                   │
│  Pointer        [x] Pointer shadow and the Afterglow pointer scheme only                    │
```

| Key | String |
|---|---|
| `appearance.heading` | Appearance |
| `appearance.scheme` | Colour scheme |
| `scheme.dusk` | Dusk |
| `scheme.dusk_light` | Dusk light |
| `scheme.ember` | Ember |
| `scheme.ember_light` | Ember light |
| `scheme.aurora` | Aurora |
| `scheme.aurora_light` | Aurora light |
| `scheme.graphite` | Graphite |
| `scheme.graphite_light` | Graphite light |
| `appearance.dusk_note` | The boot screen, the logon screen and text-mode Setup stay in Dusk colours. |
| `appearance.style` | Visual style |
| `appearance.style_on` | Use the Afterglow style |
| `appearance.style_off_note` | ReactOS's own style, with the Afterglow icons and wallpapers. |
| `appearance.display` | Display size |
| `appearance.display_value` | {width} × {height} |
| `appearance.icons` | Desktop icons |
| `appearance.icons_value` | {size} px |
| `appearance.hide_icons` | Hide the stock desktop icons |
| `appearance.pointer` | Pointer |
| `appearance.pointer_defaults` | Pointer shadow and the Afterglow pointer scheme only |
| `preview.label` | Preview, not a screenshot |
| `preview.open` | Open full size |
| `preview.alt` | A mock desktop in the {scheme} colours with the {wallpaper} wallpaper |

### S3 Wallpapers and icons

```text
│  Wallpapers and icons                                                                       │
│                                                                                             │
│  Afterglow wallpapers on the disc                     [ Select all ] [ Select none ]        │
│  ┌──────┐ [x] Aurora        ┌──────┐ [x] Dusk         ┌──────┐ [ ] Ember                    │
│  │ img  │ [x] Aurora light  │ img  │ [x] Dusk light   │ img  │ [ ] Ember light   …           │
│  └──────┘                   └──────┘                  └──────┘                              │
│  20 chosen of 20 · 46 MB                                                                    │
│                                                                                             │
│  Your wallpapers                                                    [ Add wallpaper… ]      │
│  ┌──────┐ Lake          lake.jpg → Lake.bmp · 2.3 MB · My photos (CC-BY-4.0)   [ Remove ]   │
│  └──────┘                                                                                   │
│                                                                                             │
│  Desktop wallpaper  [ Lake               v]   Fit  [ Fill               v]                  │
│  [x] Remove ReactOS's own wallpapers from the installed list                                │
│  [x] Put the wallpapers in the live environment too                                         │
│                                                                                             │
│  Shortcut icons                                                                             │
│  Notepad        [icon] stock                                        [ Change icon… ]        │
```

| Key | String |
|---|---|
| `wallpapers.heading` | Wallpapers and icons |
| `wallpapers.afterglow` | Afterglow wallpapers on the disc |
| `wallpapers.select_all` | Select all |
| `wallpapers.select_none` | Select none |
| `wallpapers.count` | {chosen} chosen of {total} · {size} |
| `wallpapers.yours` | Your wallpapers |
| `wallpapers.add` | Add wallpaper… |
| `wallpapers.item` | {source} → {target} · {size} · {component} ({licence}) |
| `wallpapers.remove` | Remove |
| `wallpapers.default` | Desktop wallpaper |
| `wallpapers.fit` | Fit |
| `fit.fill` | Fill |
| `fit.fit` | Fit |
| `fit.stretch` | Stretch |
| `fit.centre` | Centre |
| `fit.tile` | Tile |
| `wallpapers.replace_stock` | Remove ReactOS's own wallpapers from the installed list |
| `wallpapers.replace_stock_note` | They stay on the disc inside ReactOS's own cabinet, so the licence package still credits them. |
| `wallpapers.live` | Put the wallpapers in the live environment too |
| `wallpapers.icons` | Shortcut icons |
| `wallpapers.icon_stock` | stock |
| `wallpapers.change_icon` | Change icon… |
| `wallpapers.name_taken` | Another wallpaper is already called {name}. |
| `wallpapers.name_rules` | Up to 31 letters, digits and spaces; this is the name Display Properties lists. |

### S4 Apps and files

```text
│  Apps and files                                                                             │
│  [ Files ] [ Shortcuts ] [ Start at logon ] [ Components ]          tabs                    │
│                                                                                             │
│  Files                                                        [ Add files… ] [ Add folder… ]│
│  On the installed system            From                          Component        Size     │
│  C:\Sunset\TOOL.EXE                 files/Sunset/TOOL.EXE         Sunset tools     212 KB   │
│  C:\Sunset\README.TXT               files/Sunset/README.TXT       Sunset tools       3 KB   │
│  C:\ReactOS\system32\AGQUILL.SCR    built: afterglow-savers       Afterglow savers  ✓ base  │
│                                                                                             │
│  ── Shortcuts tab ──                                                                        │
│  Name                Runs                                   On          [ Add shortcut… ]   │
│  Sound test          C:\ReactOS\system32\mplay32.exe        Desktop     (from the pattern)  │
│  Notepad             C:\ReactOS\notepad.exe                 Desktop                         │
│  Remove stock shortcuts: [x] Applications Manager  [x] Command Prompt  [ ] Read Me          │
│                                                                                             │
│  ── Start at logon tab ──                                                                   │
│  Name           Command                                                [ Add program… ]     │
│  Sunset tool    C:\Sunset\TOOL.EXE /tray                                                    │
│  ! Your own registry files: quill-run.reg (added from the command line). They can change    │
│    anything in the registry; check them before you share the disc.                          │
│                                                                                             │
│  ── Components tab ──                                                                       │
│  Component       Licence            Copyright                  Source          Files        │
│  Sunset tools    MIT                2026 Scott Morris          included        2            │
│  My photos       CC-BY-4.0          2026 Scott Morris          —               1            │
│                                                                    [ Add component… ]       │
```

| Key | String |
|---|---|
| `apps.heading` | Apps and files |
| `apps.tab_files` | Files |
| `apps.tab_shortcuts` | Shortcuts |
| `apps.tab_startup` | Start at logon |
| `apps.tab_components` | Components |
| `apps.add_files` | Add files… |
| `apps.add_folder` | Add folder… |
| `apps.col_destination` | On the installed system |
| `apps.col_from` | From |
| `apps.col_component` | Component |
| `apps.col_size` | Size |
| `apps.from_base` | from the base disc |
| `apps.from_pattern` | from the pattern |
| `apps.built` | built: {name} |
| `apps.add_shortcut` | Add shortcut… |
| `apps.col_name` | Name |
| `apps.col_runs` | Runs |
| `apps.col_on` | On |
| `apps.on_desktop` | Desktop |
| `apps.remove_stock` | Remove stock shortcuts: |
| `apps.add_program` | Add program… |
| `apps.col_command` | Command |
| `apps.own_reg_warning` | Your own registry files: {files}. They can change anything in the registry; check them before you share the disc. |
| `apps.add_component` | Add component… |
| `apps.col_licence` | Licence |
| `apps.col_copyright` | Copyright |
| `apps.col_source` | Source |
| `apps.col_files` | Files |
| `apps.source_included` | included |
| `apps.no_component` | No component — licence not declared (optional) |
| `apps.root_refused` | Files cannot go at the root of drive C:. Put them in a folder. |
| `apps.target_missing` | Nothing on the disc is at {path}. The shortcut would not open anything. |

### S5 System trim

```text
│  System trim                                                                                │
│                                                                                             │
│  Leave programs, games and fonts off the installed system. They are never installed, so     │
│  every output starts clean. The disc keeps its size: the programs stay in its cabinet.      │
│                                                                                             │
│  Profile                                                                                    │
│  ( ) Full — every program, game, screensaver and font                                       │
│  (•) Compact — no games, extra fonts, DirectX helpers, extra wallpapers or unused styles    │
│  Disc: same size · Installed: about 74.6 MB smaller                                         │
│  Staying on this disc: Browser engine (Wine Gecko)                                          │
│                                                                                             │
│  Also remove                              Keep                                              │
│  Groups the profile leaves on, to         Groups the profile leaves off, to keep on the     │
│  leave off as well.                       installed system. A ticked group stays.           │
│  [ ] Accessories                          [x] Browser engine (Wine Gecko)    (off)          │
│      Paint, WordPad… About 3.8 MB             … Stays on this disc: without it, Setup would │
│  [x] Character Map                            ask to download it when someone installs by   │
│      …                                        hand. A remix for the v86 target can leave it │
│  [ ] Windows 3.x support (off)                off.                                          │
│      … Stays on this disc: …              [ ] Droid Sans Fallback font                      │
│                                           [x] Games                                         │
│                                                                                             │
│  Paths set in remix.toml: 2     (shown only when trim.files is not empty)                   │
```

The profiles and groups are the schema's top-level `trim` object (`profiles`, and `groups` with `title`, `summary`, `needs`, `addon`, `installed_bytes`, `parts_bytes`), so a new group appears with no change to the app. A group's title and summary are the engine's words and are shown as they come (English). Every control is one `remix-model` transaction with the command line's argv.

- **Profile.** `trim.profile`: `remix set trim.profile compact`. Going back to Full first unsets `trim.keep` (Full has nothing to keep and the engine refuses a `keep` the profile does not need), so that is two commands, `remix unset trim.keep` then `remix set trim.profile full`, and two steps to undo.
- **Also remove.** The groups the chosen profile does not take off; a tick is `trim.remove`: `remix set trim.remove charmap,net-tools`, and clearing the last tick is `remix unset trim.remove`.
- **Keep.** The groups the profile takes off; a tick is `trim.keep`, the same way. In Full the list says there is nothing to keep.
- **Off with the reason.** A group whose `needs` the kit lacks (only when a kit is cached; without one the screen says they are checked at build), and an `addon` group (Gecko, WineVDM) on the `iso` target while the kit lacks `addons-switch`: the check box is off and the reason is under it. A group already in `trim.remove` can still be cleared. In Keep an add-on that stays on the disc shows ticked and off.
- **`trim.files`** is not edited here: "Paths set in remix.toml: N" when it is not empty.
- **The summary line**, from the groups' sizes: `iso` "Disc: same size · Installed: about {installed} smaller"; `v86` "Image parts: about {parts} smaller"; "Nothing is left off." for none; and "Staying on this disc: …" for add-ons the profile names that the `iso` target keeps. The `porchlight` group (from `welcome.tour = "off"`) is not a user group and is not counted.

| Key | String |
|---|---|
| `trim.heading` | System trim |
| `trim.intro` | Leave programs, games and fonts off the installed system. They are never installed, so every output starts clean. The disc keeps its size: the programs stay in its cabinet. |
| `trim.profile` | Profile |
| `trim.full` | Full — every program, game, screensaver and font |
| `trim.compact` | Compact — no games, extra fonts, DirectX helpers, extra wallpapers or unused styles |
| `trim.also_remove` | Also remove |
| `trim.also_remove_note` | Groups the profile leaves on, to leave off as well. |
| `trim.keep` | Keep |
| `trim.keep_note` | Groups the profile leaves off, to keep on the installed system. A ticked group stays. |
| `trim.keep_none` | Full leaves nothing off, so there is nothing to keep. |
| `trim.group_note` | {summary}. About {size} installed. |
| `trim.checked_at_build` | Some groups need the kit's optional parts. No kit is cached, so they are checked when you build. |
| `trim.kit_lacks` | Not available: the kit lacks {feature}. |
| `trim.kit_skips` | Not left off: the kit lacks {feature}, so the profile skips this group. |
| `trim.addon_stays` | Stays on this disc: without it, Setup would ask to download it when someone installs by hand. A remix for the v86 target can leave it off. |
| `trim.files_set` | Paths set in remix.toml: {count} |
| `trim.files_note` | Expert paths are edited in remix.toml; this screen does not change them. |
| `trim.summary_iso` | Disc: same size · Installed: about {installed} smaller |
| `trim.summary_v86` | Image parts: about {parts} smaller |
| `trim.summary_none` | Nothing is left off. |
| `trim.summary_stays` | Staying on this disc: {groups} |

### S6 Boot and branding

```text
│  Boot and branding                                                                          │
│                                                                                             │
│  Remix title    [ Sunset                                       ]                            │
│  Author         [ Scott Morris                                 ]                            │
│  Contact        [ https://example.org/sunset                   ]  Optional                  │
│  Version        [ 1.0                ]                                                      │
│  Sharing        (•) Just me and people I know   ( ) Public   ( ) Sold                       │
│                                                                                             │
│  Disc label     [ SUNSET                         ]  32 letters, digits, spaces or _         │
│  Boot menu      ReactOS ( [ Sunset                 ] )                                      │
│                 Shown as: "ReactOS (Sunset)" · the stock entry stays as the fallback        │
│                                                                                             │
│  Regional formats   (•) English (Canada), 24-hour time   ( ) Leave as Setup sets them       │
│                                                                                             │
│  Test boot only                                                                             │
│  These answer Setup on the test disc only. The disc you share asks the person installing.  │
│  Computer name  [ SUNSET   ]   Owner  [ Sunset demo     ]   Time zone [ GMT            v]   │
│                                                                                             │
│  Always on the disc (cannot change)                                                         │
│  "This is an unofficial remaster of ReactOS 0.4.16 … not made, endorsed or supported by the │
│   ReactOS Project."                                                                         │
```

| Key | String |
|---|---|
| `branding.heading` | Boot and branding |
| `branding.title` | Remix title |
| `branding.author` | Author |
| `branding.contact` | Contact |
| `branding.contact_hint` | Optional; recommended if you share publicly |
| `branding.version` | Version |
| `branding.sharing` | Sharing |
| `branding.private` | Just me and people I know |
| `branding.public` | Public |
| `branding.commercial` | Sold |
| `branding.label` | Disc label |
| `branding.label_hint` | 32 letters, digits, spaces or _ |
| `branding.boot` | Boot menu |
| `branding.boot_shown` | Shown as: "{entry}" · the stock entry stays as the fallback |
| `branding.boot_rules` | Printable letters only, up to 30 characters inside the brackets. |
| `branding.regional` | Regional formats |
| `branding.regional_canada` | English (Canada), 24-hour time |
| `branding.regional_none` | Leave as Setup sets them |
| `branding.test_only` | Test boot only |
| `branding.test_only_note` | These answer Setup on the test disc only. The disc you share asks the person installing. |
| `branding.computer_name` | Computer name |
| `branding.owner` | Owner |
| `branding.time_zone` | Time zone |
| `branding.fixed` | Always on the disc (cannot change) |
| `branding.unofficial_quote` | "This is an unofficial remaster of ReactOS 0.4.16 … not made, endorsed or supported by the ReactOS Project." |

### S7 Licences and sources (the licence manager)

§3 ([licences.md](licences.md)). One screen, four tabs. Failures here are only ever the tool's own (§3.3); everything about the user's files and sharing is a warning (§3.4) that can be read and ignored.

```text
│  Licences and sources                                    [ Check again ] [ Open package ]   │
│  ⓘ This lists what your remix contains and where its source is. It is not legal advice.     │
│  [ Components ] [ Your files ] [ Sources ] [ Checks and warnings  ⚠ 2 ]        tabs         │
│                                                                                             │
│  ── Components tab ──                                                                       │
│  Component                         Licence                           From        Source     │
│  ReactOS kernel, drivers and …     GPL-2.0-or-later (with exception) ReactOS     822e8647 ✓P│
│  Wine-derived DLLs                 LGPL-2.1-or-later                 Wine        in ReactOS │
│  WineVDM (otvdm)                   GPL-2.0                           WineVDM     bc73d62b   │
│  Wine Gecko                        MPL-2.0 and others                Wine        2.40       │
│  Fonts                             OFL-1.1, GPL with font exception  ReactOS     in ReactOS │
│  Wallpapers shipped with ReactOS   CC-BY-NC-3.0 and others           ReactOS     on disc ⓘ  │
│  Afterglow desktop theme           Apache-2.0 OR MIT                 Afterglow   fd023f4f   │
│  Afterglow screensavers            Apache-2.0 OR MIT                 Savers      commit     │
│  ReactOS Liminal settings          Apache-2.0 OR MIT                 Liminal     v0.2.0  ✓P │
│  My photos                         CC-BY-4.0                         You         —          │
│  Your files (licence not declared) —                                 You         —          │
│  ✓P = source packaged                                                                       │
│                                                                                             │
│  ── Your files tab ──                                                                       │
│  File on the installed system       Component            Licence        Source note         │
│  C:\Sunset\TOOL.EXE                 Sunset tools         MIT            included            │
│  C:\Sunset\README.TXT               —                    not declared   —       [ Declare… ]│
│  C:\ReactOS\Web\Wallpaper\Lake.bmp  My photos            CC-BY-4.0      —                   │
│  Declaring is optional. Undeclared files still go on the disc and are listed as yours.      │
│                                                                                             │
│  ── Sources tab ──                                                                          │
│  Package the source with your remix (optional). Each file is checked against its SHA-256.   │
│  [ ] ReactOS 0.4.16 (commit 822e8647)        {size}   not fetched                           │
│  [ ] Wine Gecko 2.40                         {size}   not fetched                           │
│  [ ] WineVDM (otvdm, commit bc73d62b)        {size}   not fetched                           │
│  [x] ReactOS Liminal v0.2.0                  {size}   fetched ✓                             │
│  [ ] Afterglow (fd023f4f)                    {size}   fetched ✓ (used by the build)         │
│  [ ] Afterglow screensavers                  {size}   fetched ✓ (used by the build)         │
│  [x] This remix folder                       {size}   made at build                         │
│  —   MinGW runtime (from the otvdm installer)          not available to package             │
│  Chosen: 2 · {total} · leaves {free} free           [ Include all ]  [ Fetch chosen… ]      │
│  Packaged sources go in out/licences/source/, beside the disc, not on it.                   │
│                                                                                             │
│  ── Checks and warnings tab ──                                                              │
│  Checks (these stop a build: they mean the tool's own package is incomplete)                │
│  ✓ Passed   Every licence text the tool ships is present and unchanged                      │
│  ✓ Passed   Every file the tool ships belongs to a component                                │
│  ✓ Passed   Every wallpaper the tool ships is credited                                      │
│  ✓ Passed   Every component the tool ships says where its source is                         │
│  ✓ Passed   Packaged sources are present and match their SHA-256                            │
│  ○ Not run  The disc's notices match the package (after a build)                            │
│  Warnings (yours to read; they never stop a build)                                          │
│  ⚠ C:\Sunset\README.TXT has no licence declared.                [ Declare… ] [ Hide ]       │
│  ⚠ Public remix with no contact: the source offer is Labs' as received.  [ Add contact ]     │
│  Credits                    Source statement                                                │
│  [ CREDITS.txt preview ]    [ SOURCE.txt preview ]                                          │
```

| Key | String |
|---|---|
| `licences.heading` | Licences and sources |
| `licences.not_advice` | This lists what your remix contains and where its source is. It is not legal advice. |
| `licences.check_again` | Check again |
| `licences.open_package` | Open package |
| `licences.tab_components` | Components |
| `licences.tab_files` | Your files |
| `licences.tab_sources` | Sources |
| `licences.tab_checks` | Checks and warnings |
| `licences.col_component` | Component |
| `licences.col_licence` | Licence |
| `licences.col_from` | From |
| `licences.col_source` | Source |
| `licences.col_file` | File on the installed system |
| `licences.col_source_note` | Source note |
| `licences.from_you` | You |
| `licences.undeclared_component` | Your files (licence not declared) |
| `licences.not_declared` | not declared |
| `licences.packaged_mark` | ✓P = source packaged |
| `licences.declare` | Declare… |
| `licences.declare_optional` | Declaring is optional. Undeclared files still go on the disc and are listed as yours. |
| `sources.lede` | Package the source with your remix (optional). Each file is checked against its SHA-256. |
| `sources.item` | {name} · {size} · {state} |
| `sources.not_fetched` | not fetched |
| `sources.fetched` | fetched |
| `sources.used_by_build` | used by the build |
| `sources.made_at_build` | made at build |
| `sources.unavailable` | not available to package |
| `sources.total` | Chosen: {count} · {size} · leaves {free} free |
| `sources.include_all` | Include all |
| `sources.fetch` | Fetch chosen… |
| `sources.where` | Packaged sources go in out/licences/source/, beside the disc, not on it. |
| `sources.offline_missing` | {name} is not fetched and downloads are off. Fetch it first, or untick it. |
| `checks.heading` | Checks (these stop a build: they mean the tool's own package is incomplete) |
| `check.passed` | Passed |
| `check.failed` | Failed |
| `check.not_run` | Not run |
| `check.text` | Every licence text the tool ships is present and unchanged |
| `check.unknown` | Every file the tool ships belongs to a component |
| `check.credit` | Every wallpaper the tool ships is credited |
| `check.source` | Every component the tool ships says where its source is |
| `check.packaged` | Packaged sources are present and match their SHA-256 |
| `check.match` | The disc's notices match the package (after a build) |
| `check.unofficial` | The unofficial statement is present and unchanged |
| `warnings.heading` | Warnings (yours to read; they never stop a build) |
| `warn.undeclared` | {file} has no licence declared. |
| `warn.no_source` | {component} is under {licence}, which usually expects its source to be available. You can add a source note. |
| `warn.contact` | Public remix with no contact: the source offer is Labs' as received. |
| `warn.noncommercial` | Marked commercial, but some of ReactOS's own wallpapers on the disc are licensed for non-commercial use only. |
| `warn.licence_unknown` | The tool does not know the licence "{licence}", so it cannot add its text. You can add the text file. |
| `warn.microsoft` | {file} looks like a Microsoft file. |
| `warn.hide` | Hide |
| `warn.add_contact` | Add contact |
| `licences.credits` | Credits |
| `licences.source` | Source statement |
| `licences.nc_note` | ReactOS's own wallpapers stay on the disc inside its cabinet. Some are licensed for non-commercial use only. |

#### D6 Fetch sources

```text
┌─ Fetch sources ────────────────────────────────────────── ( ✕ )┐
│  These will be downloaded and kept for future builds.          │
│                                                                │
│  ReactOS 0.4.16 (commit 822e8647)  {size}  github.com          │
│  ReactOS Liminal v0.2.0            {size}  github.com          │
│  Total {total} · {free} free on /home afterwards               │
│                                                                │
│  Each file is checked against its SHA-256; a file that does    │
│  not match is deleted. Saved in ~/.cache/reactos-liminal/      │
│  sources, so later builds work offline.                        │
│  ▒▒▒▒▒▒▒▒▒░░░░░░░  ReactOS 0.4.16 · {done} of {size}           │
│                                    [ Cancel ]  [ Fetch ]       │
└────────────────────────────────────────────────────────────────┘
```

| Key | String |
|---|---|
| `fetch.title` | Fetch sources |
| `fetch.lede` | These will be downloaded and kept for future builds. |
| `fetch.item` | {name} · {size} · {host} |
| `fetch.total` | Total {total} · {free} free on {mount} afterwards |
| `fetch.checked` | Each file is checked against its SHA-256; a file that does not match is deleted. Saved in {path}, so later builds work offline. |
| `fetch.progress` | {name} · {done} of {size} |
| `fetch.go` | Fetch |
| `fetch.mismatch` | {name} did not match its SHA-256, so it was deleted. Try again later. |
| `fetch.no_space` | Fetching needs {size} and {mount} has {free}. |
| `fetch.resumed` | Resumed {name} at {done}. |

### S8 Check and build

Before a build:

```text
│  Check and build                                                                            │
│                                                                                             │
│  Before building                                                                            │
│  ✓ Ready    Recipe and lock agree                                                           │
│  ✓ Ready    Licence checks pass · 2 warnings (see Licences and sources)                     │
│  ✓ Ready    Tools: Python 3.12, xorriso, gcab 1.6, genisoimage 1.1.11, QEMU with KVM        │
│  ✓ Ready    Free space: 33 GB on /home (18 GB needed)                                       │
│  ! Download Base disc and kit: 470 MB from github.com — asked before downloading            │
│                                                                                             │
│  About 3 minutes to build the disc, then about 12 to test-boot it.                          │
│                                     [ Build ]   [ Build and test-boot ]  (default)          │
```

While building:

```text
│  Building Sunset                                                       Elapsed 06:41        │
│                                                                                             │
│  ✓ 1 Check the folder                     0:02    ┌───────────────────────────────────────┐ │
│  ✓ 2 Check the base disc                  0:41    │ [latest QEMU screenshot, 4:3]         │ │
│  ✓ 3 Extract the disc                     0:38    │                                       │ │
│  ✓ 4 Write the cabinet                    0:29    │                                       │ │
│  ✓ 5 Live environment and notices         0:06    │                                       │ │
│  ✓ 6 Write and read back the disc         0:44    └───────────────────────────────────────┘ │
│  ✓ 7 Licence package                      0:03    Test boot: Setup is copying files         │
│  ● 8 Test boot: install                   3:58 ▒▒▒▒▒▒▒▒░░░░░░ (working, no estimate)        │
│  ○ 9 Test boot: first logon and pictures                                                    │
│                                                                                             │
│  Log  [ All v]  [ Find… ]                                            [ Copy ] [ Open file ] │
│  ┌───────────────────────────────────────────────────────────────────────────────────────┐ │
│  │ 14:02:11 cabinet: 1,204 files, 32.1 MB, gcab 1.6                                      │ │
│  │ 14:02:40 iso: writing with genisoimage 1.1.11, volume SUNSET                          │ │
│  │ 14:03:24 iso: read back, answers stock, 1,302 files                                   │ │
│  │ 14:03:27 licences: 10 components, 7 checks passed                                     │ │
│  │ 14:03:30 vm: private QEMU started (pid 48211), 768 MB, no network                     │ │
│  │ …                                                                                     │ │
│  └───────────────────────────────────────────────────────────────────────────────────────┘ │
│  You can keep editing; changes apply to the next build.                [ Cancel build ]     │
```

| Key | String |
|---|---|
| `build.heading` | Check and build |
| `build.before` | Before building |
| `build.ready` | Ready |
| `build.problem` | Problem |
| `build.download` | Download |
| `build.recipe_lock` | Recipe and lock agree |
| `build.licences_ok` | Licence checks pass |
| `build.licences_warnings` | {count} warnings (see Licences and sources) |
| `build.tools` | Tools: {tools} |
| `build.space` | Free space: {free} on {mount} ({needed} needed) |
| `build.download_item` | {what}: {size} from {host} — asked before downloading |
| `build.estimate` | About {build} minutes to build the disc, then about {boot} to test-boot it. |
| `build.no_kvm` | This computer cannot run the test boot at full speed. You can build the disc and test it elsewhere. |
| `build.build` | Build |
| `build.build_and_boot` | Build and test-boot |
| `build.running` | Building {remix} |
| `build.elapsed` | Elapsed {time} |
| `stage.folder` | Check the folder |
| `stage.base` | Check the base disc |
| `stage.extract` | Extract the disc |
| `stage.cabinet` | Write the cabinet |
| `stage.live` | Live environment and notices |
| `stage.iso` | Write and read back the disc |
| `stage.licences` | Licence package |
| `stage.boot_install` | Test boot: install |
| `stage.boot_logon` | Test boot: first logon and pictures |
| `build.no_estimate` | working, no estimate |
| `build.log` | Log |
| `log.all` | All |
| `log.warnings` | Warnings |
| `log.errors` | Errors |
| `build.find` | Find… |
| `build.copy` | Copy |
| `build.open_log` | Open file |
| `build.keep_editing` | You can keep editing; changes apply to the next build. |
| `build.cancel` | Cancel build |
| `build.live_progress` | Stage {n} of {of}, {stage} |
| `build.shot_caption` | Test boot: {what} |

### S9 Result

```text
│  Sunset is built                                                       ✓ Test boot passed   │
│                                                                                             │
│  ┌───────────────────────────────┐  ┌───────────────────────────────┐                       │
│  │ [installed desktop, 1024×768] │  │ [boot menu]                   │   [ Open pictures ]   │
│  └───────────────────────────────┘  └───────────────────────────────┘                       │
│                                                                                             │
│  Disc         out/sunset.iso · 487 MB · SHA-256 1f0c…9a2e                [ Copy SHA-256 ]   │
│  Licences     out/licences/ · 10 components · checks passed · 2 warnings · 2 sources packaged [ Open ]│
│  Changes      12 files added, 3 changed, 0 removed against the base       [ Show changes ]  │
│  Receipt      out/receipt.json                                                              │
│                                                                                             │
│  [ Open folder ]   [ Show as commands… ]   [ Build again ]                                  │
│                                                                                             │
│  Share it only with the licence package beside it. Test boot ran in QEMU only — not on      │
│  real hardware, VirtualBox or UEFI.                                                         │
```

| Key | String |
|---|---|
| `result.heading` | {remix} is built |
| `result.boot_passed` | Test boot passed |
| `result.boot_failed` | Test boot failed |
| `result.boot_skipped` | Not test-booted |
| `result.open_pictures` | Open pictures |
| `result.disc` | Disc |
| `result.disc_value` | {path} · {size} · SHA-256 {sha} |
| `result.copy_sha` | Copy SHA-256 |
| `result.licences` | Licences |
| `result.licences_value` | {path} · {count} components · checks passed · {warnings} warnings · {sources} sources packaged |
| `result.changes` | Changes |
| `result.changes_value` | {added} files added, {changed} changed, {removed} removed against the base |
| `result.show_changes` | Show changes |
| `result.receipt` | Receipt |
| `result.open_folder` | Open folder |
| `result.show_commands` | Show as commands… |
| `result.build_again` | Build again |
| `result.share_note` | Share it only with the licence package beside it. |
| `result.qemu_only` | Test boot ran in QEMU only — not on real hardware, VirtualBox or UEFI. |
| `result.stale` | The folder changed after this build. Build again to include your changes. |

### Dialogs (child windows)

#### D1 Add files (and component)

```text
┌─ Add files ─────────────────────────────────────────────── ( ✕ )┐
│  Files      README.TXT, TOOL.EXE                    [ Change… ] │
│  Put them in  C:\ [ Sunset                        ]             │
│                                                                 │
│  Who made them, and under what licence? (optional)              │
│  (•) Existing component  [ Sunset tools               v]        │
│  ( ) New component                                              │
│      Name        [                                  ]           │
│      Licence     [ Choose a licence…                v]          │
│      Copyright   [ 2026 …                           ]           │
│      Licence text [ Use the standard text ] [ Add file… ]       │
│      Source      ( ) Included on the disc  ( ) At [ https://… ] │
│                                                                 │
│  You can leave this and declare it later in Licences and sources.│
│                                         [ Cancel ]  [ Add ]     │
└─────────────────────────────────────────────────────────────────┘
```

| Key | String |
|---|---|
| `add_files.title` | Add files |
| `add_files.files` | Files |
| `add_files.change` | Change… |
| `add_files.put_in` | Put them in |
| `add_files.who` | Who made them, and under what licence? (optional) |
| `add_files.skip` | Don't declare now |
| `add_files.existing` | Existing component |
| `add_files.new` | New component |
| `component.name` | Name |
| `component.licence` | Licence |
| `component.choose_licence` | Choose a licence… |
| `component.my_own` | My own work |
| `component.copyright` | Copyright |
| `component.text` | Licence text |
| `component.standard_text` | Use the standard text |
| `component.add_text` | Add file… |
| `component.source` | Source |
| `component.source_included` | Included on the disc |
| `component.source_at` | At |
| `add_files.later` | You can leave this and declare it later in Licences and sources. |
| `add_files.microsoft` | {file} looks like a Microsoft file. It will be added; Licences and sources shows a warning. |
| `common.cancel` | Cancel |
| `common.add` | Add |
| `common.close` | Close |

#### D2 Download consent

```text
┌─ Download before building ─────────────────────────────── ( ✕ )┐
│  This build needs files that are not on this computer yet.     │
│                                                                │
│  Base disc   Afterglow for ReactOS v0.2.0   455 MB             │
│              github.com/liminal-hq-labs/reactos-liminal        │
│  Base kit    remix kit v0.2.0                 4 MB             │
│                                                                │
│  Each file is checked against its SHA-256 before it is used.   │
│  Saved in ~/.cache/reactos-liminal.                            │
│                              [ Cancel ]  [ Download and build ]│
└────────────────────────────────────────────────────────────────┘
```

| Key | String |
|---|---|
| `download.title` | Download before building |
| `download.lede` | This build needs files that are not on this computer yet. |
| `download.item` | {what} · {size} · {host} |
| `download.checked` | Each file is checked against its SHA-256 before it is used. |
| `download.saved_in` | Saved in {path}. |
| `download.go` | Download and build |

#### D3 Add shortcut

```text
┌─ Add shortcut ─────────────────────────────────────────── ( ✕ )┐
│  Name          [ Notepad                          ]            │
│  Program       [ C:\ReactOS\system32\notepad.exe  ]            │
│                Its path once installed, for example …          │
│  Arguments     [                                  ]            │
│  Start in      [ C:\ReactOS                       ]            │
│  Description   [                                  ]            │
│  Icon          [icon] [ Use the program's icon v]  [ Choose… ] │
│  Window        [ Normal                         v]             │
│                                         [ Cancel ]  [ Add ]    │
└────────────────────────────────────────────────────────────────┘
```

| Key | String |
|---|---|
| `shortcut.title` | Add shortcut |
| `shortcut.name` | Name |
| `shortcut.runs` | Program |
| `shortcut.runs_note` | Its path once installed, for example C:\ReactOS\system32\notepad.exe |
| `shortcut.arguments` | Arguments |
| `shortcut.start_in` | Start in |
| `shortcut.description` | Description |
| `shortcut.icon` | Icon |
| `shortcut.icon_program` | Use the program's icon |
| `shortcut.icon_choose` | Choose… |
| `shortcut.window` | Window |
| `window.normal` | Normal |
| `window.minimised` | Minimised |
| `window.maximised` | Maximised |

#### D4 Cancel build

```text
┌─ Cancel the build? ────────────────────────────────────── ( ✕ )┐
│  The test machine will be shut down. Your last finished build  │
│  in out/ is kept; this one's files are kept for checking.      │
│                                   [ Keep building ]  [ Cancel ]│
└────────────────────────────────────────────────────────────────┘
```

| Key | String |
|---|---|
| `cancel.title` | Cancel the build? |
| `cancel.body` | The test machine will be shut down. Your last finished build in out/ is kept; this one's files are kept for checking. |
| `cancel.keep` | Keep building |
| `cancel.confirm` | Cancel |
| `cancel.stopping` | Stopping the build… |
| `cancel.forced` | The build did not stop in 30 seconds, so Remix Builder ended it. |

#### D5 Error

```text
┌─ The build stopped ────────────────────────────────────── ( ✕ )┐
│  ✕ Not enough disk space                                       │
│  The build needs 18 GB free on /home and there are 9 GB.       │
│  Free some space, or choose another work folder in Preferences.│
│  ▸ Details                                       [ Copy ]      │
│                          [ Open Preferences ]  [ Close ]       │
└────────────────────────────────────────────────────────────────┘
```

| Key | String |
|---|---|
| `error.title` | The build stopped |
| `error.details` | Details |
| `error.copy` | Copy |
| `error.unknown` | Something went wrong that Remix Builder does not have words for yet. The details below are from the engine. |

The error catalogue (`errors/catalogue.toml`), one title and one "what to do" per engine code:

| Code | Title | What to do |
|---|---|---|
| `disk.space` | Not enough disk space | The build needs {needed} of free space on {mount}, but only {free} is free. Free some space, or choose another work folder in Preferences. |
| `tool.missing` | A program the build needs is missing | {tool} is not installed. Install it (on Ubuntu: {package}) and check again. |
| `tool.version` | A program is not the version expected | {tool} is version {found}, but the disc was made with {pinned}. The disc will start the same way, but its files may differ slightly. |
| `kvm.absent` | The test boot would be very slow | This computer has no hardware virtualisation (KVM), so installing in the test machine could take hours. Build without the test boot, or test on another computer. |
| `base.mismatch` | The base disc is not the expected one | {file} does not match the expected checksum (SHA-256). Download it again, or choose the right file. |
| `base.missing` | The base disc is not here | Choose your copy of the base disc on Start, or let Remix Builder download it. |
| `file.missing` | A file you added is missing | {path} is part of your remix but is not in the folder any more. Add it again, or remove it from the list. |
| `licence.failed` | The licence files Remix Builder made are incomplete | {check}: {detail}. This is Remix Builder's own part, not your files; please report it. Details are in the build log. |
| `sources.unfetched` | A source you chose is not downloaded | {name} is ticked in Sources but not downloaded, and downloads are off. Download it first, or untick it. |
| `guard.mismatch` | The disc has a file the build does not expect | {file} is not the published one, so the build stopped instead of guessing. Use the published disc. |
| `boot.timeout` | The test machine did not reach the desktop | It stopped at {stage} after {time}. The last picture and the log are in out/test-boot. |
| `logon.failed` | The first start-up setup reported a problem | Step {action} ended with code {code}. See agsetup.log in out/test-boot. |
| `build.locked` | This remix is already building | Another build (process {pid}) is using this folder. Wait for it, or cancel it. |
| `folder.unsafe` | Remix Builder will not write there | Remix Builder will not change files in {path}: {reason}. Choose a folder you made for remixes, or an empty one. |
| `memory.cap` | The build ran out of its memory allowance | The build is limited to {cap}. Close other programs, or raise the limit in Preferences. |

### Preferences (child window)

| Key | String |
|---|---|
| `prefs.title` | Preferences |
| `prefs.work_folder` | Work folder for downloads and scratch |
| `prefs.work_folder_note` | Large files go here, not in your remix folder. |
| `prefs.offline` | Never download; use only files already here |
| `prefs.memory` | Memory limit for a build |
| `prefs.theme` | Theme |
| `prefs.theme_system` | Follow the system |
| `prefs.theme_dark` | Dark |
| `prefs.theme_light` | Light |
| `prefs.theme_system_unknown` | Your desktop does not say whether it is light or dark, so Follow the system uses dark. |
| `prefs.reduced_motion` | Reduce motion |
| `prefs.engine` | Build engine |
| `prefs.engine_linux` | This computer |
| `prefs.engine_unavailable` | Building needs Linux for now. You can edit, preview and check licences here. |

### Keyboard shortcuts

| Keys | Does |
|---|---|
| `Ctrl+1` … `Ctrl+9` | Go to a screen |
| `F6` / `Shift+F6` | Next / previous region: sidebar, then content (the status bar is a landmark with nothing to focus, so it is skipped) |
| `Ctrl+B` | Check and build |
| `Ctrl+Shift+B` | Build and test-boot |
| `Ctrl+.` | Cancel build (asks first) |
| `Ctrl+L` | Go to the log (the build screen) |
| `Ctrl+F` | Open the current list's filter (the log's, on the build screen; the log has no find) |
| `Ctrl+O` | Open a remix folder |
| `Ctrl+N` | New remix |
| `Ctrl+S` | Keep what was typed (File → Save; off when nothing is pending) |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / redo an edit |
| `F10`, lone `Alt` | Menu bar |
| `Esc` | Close a dialog |

### Where the build differs from the wireframes

What `apps/remix-app` draws today, where it is not the wireframe above.

- **The frame.** The sidebar's rows are "1 Start" and so on, with the remix's name and folder above them. Badges (`nav.badge_warnings`) are not drawn yet. The menu bar is off until View, Show menu bar turns it on (`F10` or a lone `Alt` also opens it); the app menu button is always there and shows the app's icon and name ("Remix Builder"; the window title keeps the open folder's name), with "Menu" as its accessible name; it opens the same list, and `F10` or `Alt` work as before. Undo and redo labels name the command (`set appearance.scheme ember`). The status bar's last build is "none" until a receipt exists, then its outcome. The keys live in one table, `apps/remix-app/src/keys.rs`, which the menus, the window's own shortcuts and the Keyboard shortcuts window all read; the Build menu's keys work whether or not the menu bar shows. `Ctrl+L` goes to S8, where the log is, and `Ctrl+F` opens the log's filter there (no other screen has a list with a filter). The sidebar, the content and the status bar are focus regions and landmarks (`Navigation` "Sidebar", `Main` "Content", `ContentInfo` "Status bar") in the accessibility tree; `F6` and `Shift+F6` are the toolkit's and the shortcuts window lists them. `F6` and `Tab` land on the controls of a region: the content's scroll view is a stop only on a screen with nothing to focus, and no frame is drawn around the sidebar or the content (the sidebar rings its highlighted row). `REMIX_FRAME_STATS=1` prints the renderer in use (and why) and then frame timings to standard error once a second; `REMIX_RENDERER=auto|cpu|gpu` picks the renderer (RMX-322). The status bar holds only text, so `F6` goes between the sidebar and the content and a screen reader lists the status bar as a landmark. With text at 200% the sidebar widens (up to 1.8 times) and dialog windows grow with the text (up to double); the content column is at most 960 px wide and follows the window: below that, pattern cards, the Appearance columns and the trim lists wrap, a table that does not fit stacks each row (one block of the first cell, a heading and cell for each other column, then the buttons) and a form row puts its label above its control, so at 200% text the window reflows instead of clipping (RMX-370, RMX-371). The smallest window is 720 by 520.
- **S1.** The cards come from `remix-model`'s patterns, wrap into as many columns as fit (each at least 205 px wide, every card in a row as tall as the tallest, the button at the card's foot, RMX-323), and each is a drawn thumbnail in the pattern's scheme colours, a title, a sentence and a button ("Use Dark", "✓ Dark, selected"); a pattern the base cannot meet is off with the reason. Making a remix needs a base disc file, chosen with Change… and kept in Preferences' settings; hashing it is the only slow part and runs off the UI thread. Downloading a disc is asked for on the build screen. There is no engine probe, so the disc's kind is checked at build.
- **S2.** The schemes are the schema's ten, in two columns (dark, then light). The display size is shown, not edited: the recipe has no key for it. Open full size is not built. Icon size, hide icons and linear mouse appear when the schema has the key (`desktop.*`, RMX-207).
- **S3.** The disc's own wallpapers cannot be listed without a kit, so the screen says so and the default is chosen by name; select all and none, replace stock and the live-environment switch are keys the recipe no longer has. Your wallpapers are listed with a thumbnail. A PNG, JPEG or BMP can be added; the app converts it with `remix-preview` exactly as `remix add wallpaper` does (1024 × 768, placed by `wallpapers.fit` on the scheme's desktop colour), so the folder is the command line's byte for byte. Shortcut icons are listed, not changed: `remix-model` has no edit for an icon.
- **S4.** Files go below the system drive (`Sunset\TOOL.EXE`), as `remix add file` takes them, so D1's "Install in" is the folder after `C:\`; the model stores `C:\Sunset\TOOL.EXE`, which the Files tab and the licence tab show (RMX-367). Add folder… adds every file under a folder, keeping its layout. Programs at logon are two fields and a button on the tab, not a dialog. Add component… is D1 with no files.
- **S5.** Built as the section above describes, from the schema's `trim` object. Two columns, Also remove and Keep, each group with the engine's summary and installed size. The sizes in the summary line are decimal (`74.6 MB`), not the engine's rounded `75 MB`. "Add list…" is gone. The verify report's `trim` object is not shown on S9 (the app reads only the receipt and the payload manifest). A group with a missing kit feature is not drawn in a screenshot yet (no kit in the runs): the logic is in `remix-model`'s tests and the app's edit tests.
- **S6.** The boot menu is one name inside `ReactOS (…)` (`boot.media_title`); regional formats are a note, because the recipe has no key. Time zone is a text field.
- **D1 to D3.** D3 has no Description or Window: the recipe's shortcut has no place for them yet. D2 lists what `remix --json check` says a build would download and starts the build on its yes.
- **S7.** Four tabs, read in-process from the recipe, the kit (`inventory.json`, `sources.json`) and the cache; the kit is found in the work folder (`kits/<disc sha256>.tar`) or named by the folder, and without one the tabs say the base's components and the sources are listed once a build has made it. "Declare…" opens D1 and is journalled as `remix licences declare PATH --component ID` (and `remix add component` for a new one); ticking a source is `remix licences include ID` or `exclude ID`. "Fetch chosen…" opens D6 (each file, its size and host, the total, where they are kept) and, on a yes, runs `remix --json licences fetch --yes ID…`; the progress bar and Cancel fetch show on the Sources tab, not in D6, and the free space after is not shown because the app cannot ask for it (`remix` refuses with `disk.space` first). Credits and source statement previews, "Hide" and "Add contact" on a warning are not built; a warning shows its subject and the checker's sentence.
- **S8.** "Before building" is `remix --json check --test-boot` (each item as a mark and a word); D2 asks before any download it lists; "Build and test-boot" is on when KVM is, else only "Build" is, with the `build.no_kvm` words. A build is `remix --json build [--test-boot]` in its own process group. The stage list is the stages that have arrived (the catalogue's string for an id it knows, else the event's title) with the time each took and last build's typical time, "n more stages to come" for the rest; the bar is determinate only where `progress` arrives; the log is Lintel's `LogView` (200,000 lines, All, Warnings, Errors; no find, Lintel has none); the picture is the newest `artefact` of kind `screenshot`. Cancel asks first (D4), sends SIGTERM to the child's PID, and after `REMIX_APP_CANCEL_GRACE` seconds (30) ends the child's group and says so. A good build moves to S9; a failed one opens D5 (title and what to do from the catalogue, "Details" folded with Copy, "Open Preferences" for `disk.space`, `memory.cap` and `base.missing`).
- **S9.** From `out/receipt.json`, `out/SHA256SUMS`, the payload manifest and the package's `inventory.json`: the pictures (the app-local image view), the disc with Copy SHA-256 (shown shortened), the licences line, the changes counts with "Show changes" as a tree (300 paths a branch), the receipt, Open folder, Show as commands…, Build again. It is marked stale when `remix.toml` or `remix.lock.json` is newer than the receipt or the folder was edited while the build ran.
- **Live regions.** The build's progress is announced politely as "Stage 4 of 9, Write the cabinet", at most every ten seconds; the first error of a run is announced assertively, once, as the catalogue's title and what to do.
- **Edits.** A control change is one `remix-model` transaction. A text field commits on Enter, when it loses the focus (Tab, or a click elsewhere) and when the person leaves the screen or opens a dialog (RMX-352). File → Save (`Ctrl+S`) keeps anything pending and is off when nothing is; closing the window or choosing Quit asks "Save your changes?" (Save, Don't save, Cancel; D7) only when something typed is not yet kept. On Start the base disc sits with the name, folder and Create, above them; a problem with the form is said beside Create and on its field, and the row is brought into view (RMX-353), so one keystroke is not one journal entry. A refusal shows in the notice bar in the error catalogue's words and the draft stays.
- **Widgets.** The image view draws a picture as a Lintel image, smooth (averaged down by Lintel to the size it is drawn at; the pattern cards and the preview show the real desktop mock, and the logo is drawn from vectors with a gradient fill, `art/`; the window's icon is the logo, 128 pixels, and its application id is `hq.liminal.RemixBuilder`); the table is Lintel's rows and columns with a header and the `Table` role.

### What the screens need from the toolkit

Listed so the sibling toolkit plan (Lintel, `~/Documents/Liminal HQ/Rust UI toolkit/PLAN.md`) can check its widget set against it. "Must" blocks a screen; "should" has a workaround. Not in Lintel's first widget set as its plan states it: the tree view with sizes, tables with columns, the image view, and find in the log view (§7a, [packaging.md](packaging.md) and [lintel.md](lintel.md)).

| Widget or service | Need | Used on |
|---|---|---|
| Window with header bar, app menu, optional menu bar from one menu model | must | all |
| Sidebar navigation list with badges | must | all |
| Status bar | must | all |
| Buttons (default, outline, danger), radio groups, check boxes, switches | must | all |
| Single-line text fields with validation messages | must | S1, S6, D1, D3 |
| Drop-downs | must | S2, S3, S6, D1, D3 |
| Tabs | must | S4 |
| Card grid with thumbnails and keyboard selection | must | S1 |
| Tables with sortable columns, selection and keyboard row actions | must | S4, S7 |
| Check list with sizes and per-row state; a progress dialog for downloads | must | S7 Sources, D6 |
| Tree view with sizes (the file diff) | must | S9 "Show changes" |
| Image view: scaled, crisp at 2×, alt text | must | S2, S3, S8, S9 |
| Check list with thumbnails | must | S3 |
| Status rows (mark, word, text, action) | must | S7, S8 |
| Progress: determinate and indeterminate, never fake | must | S8 |
| Log view: virtualised, append-only stream, 200,000 lines, monospace, select and copy, filter, find | must | S8 |
| Child-window dialogs, modal to the parent | must | D1 to D6, Preferences |
| Native file and folder choosers (portal on Linux) | must | S1, S3, S4, D1, D3 |
| Background task to UI channel for a child process's JSON lines | must | S8 |
| Accessibility tree (AccessKit), live regions, focus ring, text scale to 200% | must | all |
| Message catalogue with `{name}` tokens, plurals, `en-XA` and `ar-XB` | must | all |
| Headless rendering to PNG and an accessibility text dump, for goldens | must | CI |
| Info bars and tooltips | should | S2, S5, S7 |
| Drag and drop of files from the desktop | should | S3, S4 |
| Clipboard copy | should | S8, S9, D5 |
| Light and dark themes from `tokens.json`, reduced motion | must | all |
