# Remix Builder for Windows

Not built yet. `installer/` is the Liminal Installer project for a per-user MSI that installs the app (`remix-builder.exe`), the command line (`remix.exe`, added to the path) and the licence texts, with a Start menu shortcut. It is checked, not built:

```sh
cargo build --release -p li-cli   # in ~/source/liminal-hq-labs/liminal-installer
liminst check -C packaging/windows
```

`check` passes with two warnings, one for each payload file that the Windows build has not produced yet (`installer/dist/windows-x86_64/` is filled by it and is not committed). The MSI waits for a Windows build of the app (Lintel's Windows platform package) and for a Windows build engine (WP-RMX-16), so the installed app opens, edits, checks the licence package and previews, with Build disabled and the reason shown (RMX-78). The engine is not in the installer. Nothing here has been built or run on Windows.
