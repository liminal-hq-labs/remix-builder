# WP-RMX-8 decision rows

Integrated into docs/decisions.md as RMX-131 to RMX-132; the third row (bars in the desktop colour) is part of RMX-145.

Rows for the lead to append to `docs/decisions.md` once ids are reserved (`scripts/next-id.sh RMX 3 WP-RMX-8`). The ids are left as `RMX-?`.

| Id | Decision | Default taken | Why |
|---|---|---|---|
| RMX-? | The preview's font | Afterglow UI (`crates/remix-preview/assets/AfterglowUI-Regular.ttf`, 36 KB, SIL OFL 1.1), the Remaster's own UI face, a renamed and scaled Selawik 1.01 from the fork's `media/fonts/aglui.ttf`; the licence file sits beside it | Selawik's own files are not in the fork, and the derived face is what the guest draws. OWNER DECISION: which face the mock uses \| Afterglow UI \| swap the file and `FONT_BYTES` in `src/mock.rs` |
| RMX-? | The ten schemes' colours | Read from the fork's `afterglow.msstyles` at commit `19688d0fe7062195968d5ed026d0e7c0b9457259` (`[SysMetrics]` of each `<SCHEME>_NORMAL_INI`); the taskbar and the Start button are sampled from the scheme's own `SHELL_TASKBAR_BMP` and `SHELL_START_BMP`, because the style draws them from bitmaps. `SchemeColours` gains a `start` field. Regenerate with `crates/remix-preview/scripts/gen_schemes.py` | The style's text was readable, so the palette file was not needed; `afterglow-themes/scripts/palette.mjs` has no table for the five Remaster schemes, so it could not serve as the cross-check |
| RMX-? | Wallpaper bars take the desktop colour | `convert_wallpaper_on(image, size, fit, background)` takes the scheme's desktop colour for `Fit`, a small `Centre` and transparency; `convert_wallpaper` (the README signature) uses black. The CLI should call the `_on` form | The README signature has no scheme, but RMX-34 puts the bars in the scheme's desktop colour |
