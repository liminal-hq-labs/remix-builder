# Hide icons: decision rows for the lead

Integrated into docs/decisions.md as RMX-198 to RMX-200, in order; the fourth row is folded into RMX-199.

| Id | Decision | Choice and why |
|---|---|---|
| RMX-? | `desktop.hide_icons = true` writes `HideDesktopIcons\NewStartPanel` and `\ClassicStartMenu` per item (five CLSIDs, `REG_DWORD` 1) as well as `Advanced\HideIcons` | The fork's `CDesktopFolderViewCB::ShouldShow` reads those; `HideIcons` and `NoDesktop` hid nothing. Both keys, because the shell setting that picks one is a user choice. Shown by a test boot. Supersedes the WP-RMX-9 row that left `hide_icons` unchanged. |
| RMX-? | `desktop.hide_icons = true` also deletes the four stock links (Afterglow Read Me, Applications Manager, Command Prompt, Install ReactOS) at the first logon | A remix that hides icons wants only its own shortcuts. OWNER DECISION: keep the link removal tied to `hide_icons` or only `remove_links` \| tied \| `delta/plan.py` `_removals`, `STOCK_LINKS`. |
| RMX-? | The first-logon link removal clears All Users, `%USERPROFILE%\Desktop` and the Default User desktop, with `del /f /q` | Setup puts the stock links in the Default User desktop, so the All Users-only removal deleted nothing (exp1). Which one mattered was not read from the disk. |
| RMX-? | Patterns that list `remove_links` need no change for `hide_icons`, but `quill-tryme` does not list Applications Manager | With `hide_icons = true` it is removed anyway. Pattern left alone (another package's). |
