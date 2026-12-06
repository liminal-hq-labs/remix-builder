# APP-FIX — decision rows to land

Integrated into docs/decisions.md as RMX-203 (RMX-I) and RMX-207 (RMX-J, folded with WP-RMX-10's RMX-D); the wording fix is RMX-229 and the Lintel wish is in docs/lintel.md.

The app-fix change did not touch `docs/decisions.md`. Reserve ids with `scripts/next-id.sh RMX 2 APP-FIX`; they are written as `RMX-I` and `RMX-J` until then.

## Rows for `docs/decisions.md`

| Id | Decision | Chosen | Why and swap |
|---|---|---|---|
| RMX-I | Wallpaper conversion in the app | Adding a wallpaper reads a PNG, JPEG or BMP and converts it with `remix_preview::convert_wallpaper_on` at `MOCK_SIZE`, placed by `wallpapers.fit` on the scheme's desktop colour, as `remix add wallpaper` does (RMX-72); `preview::wallpaper_bmp` in `apps/remix-app/src/preview.rs` | The folder must be the command line's byte for byte (RMX-8). The first build copied a BMP unchanged, which the parity test caught once the command line converted. Swap: `preview::wallpaper_bmp` |
| RMX-J | Schema key names in the screens | Screens use the engine schema's names only (`desktop.*`, `wallpapers.fit`, `boot.media_title`, `install.*`, `mouse.linear`); the old `settings.*` fall-backs are removed; RMX-D's "keys the schema lacks" note is superseded: the embedded schema is `engine/schema/recipe-schema.json` | `Schema::embedded` reads the engine's file now. Swap: `Session::first_key` call sites |

## Wanted from Lintel

- A way to move focus to a named region from a message (a focus request that targets a widget id from `update`), so `F6` and `Shift+F6` can cycle the sidebar, the content and the status bar. Without it the app cannot build region cycling (`docs/app-screens.md`, "Keyboard"); it stays unbuilt.

## Small wording to fix

- `pattern.dark.summary` in `apps/remix-app/messages/en-CA/s1-start.toml` says "Graphite colours and the dark wallpapers only"; the pattern sets the Graphite scheme and hides desktop icons ("Graphite colours and no desktop icons"). Changing it rewrites the Start goldens.
