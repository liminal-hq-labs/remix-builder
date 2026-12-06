# WP-RMX-6 — wanted decision rows

Integrated into docs/decisions.md as RMX-133 to RMX-137.

For the lead to reserve ids for and append to `docs/decisions.md` (WP-RMX-6 may not edit it).

- **Identity pattern.** The `afterglow` pattern sets nothing beyond `[recipe]` and `[base]`; the CI byte-identity gate builds from it.
- **`retro` contents (OWNER DECISION).** What a "stock-looking" desktop is | `dusk-light` scheme, `wallpapers.fit = "tile"`, `desktop.icon_size = 16`, `mouse.linear = true` | `patterns/retro.toml`. A planner's guess (RMX-24): the fork has no key for the stock style or the screen size.
- **`kiosk` contents (OWNER DECISION).** Which stock links a kiosk drops, and which wallpaper | all three of the kit's desktop links (`Afterglow Read Me`, `Command Prompt`, `Install ReactOS`) and the `Graphite` wallpaper, plus a `[[startup]]` entry for `C:\Program Files\Kiosk\KIOSK.EXE` (a path for the maker to replace) | `patterns/kiosk.toml`.
- **`minimal` contents.** `Dusk` wallpaper and the three stock links removed, `needs = ["trim-on-disc"]` and no `trim.*` key until WP-RMX-14.
- **`quill-style` contents.** Needs `themes-10` (its wallpaper sets `wallpapers.default`); installs under `C:\Program Files\Quill\`; placeholders are text stand-ins plus a generated 32 px icon and a 64 x 48 24-bit BMP; licence declared as `Apache-2.0 OR MIT` with placeholder licence files for the maker to replace.
