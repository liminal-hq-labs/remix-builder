# Hiding the desktop's icons on the fork

Fork commit `19688d0` (read-only at `/mnt/games/afterglow-for-reactos`).

## What the fork's desktop consults

- **Namespace icons.** `dll/win32/shell32/folders/CDesktopFolder.cpp` `CDesktopFolderViewCB::ShouldShow` (line 1073) runs for each regitem when the view is the Progman-hosted desktop. It picks `HideDesktopIcons\NewStartPanel` when the `fStartPanelOn` shell setting is on and `HideDesktopIcons\ClassicStartMenu` otherwise (`dialogs/general.cpp` line 48 sets it off), and hides the item when `SHELL32_IsShellFolderNamespaceItemHidden` (`folders/CDrivesFolder.cpp` line 193) finds a non-zero value named by the item's braced CLSID in `HKCU` or `HKLM` under `Software\Microsoft\Windows\CurrentVersion\Explorer`. `CDefView.cpp` line 687 calls the filter. The Display Properties page (`dll/cpl/desk/desktop.c`) writes the same keys, for My Documents, My Network Places, My Computer and Internet Explorer.
- **`HideIcons`.** `shelldesktop/CDesktopBrowser.cpp` line 246 turns it into `FWF_NOICONS`, but `CDefView.cpp` line 100 (`VALIDFWF`) never honours that flag. This is why `HideIcons` and `Policies\Explorer\NoDesktop` (only a `REST_NODESKTOP` policy table entry, `wine/PolicyData.h` line 23, which the desktop view does not read) hid nothing in WP-RMX-9.
- **Stock links.** Not registry items. `dll/win32/syssetup/install.c` line 119 onwards creates them from `media/inf/shortcuts.inf` `[DesktopShortcuts]` (Afterglow Read Me, Command Prompt, Applications Manager), whose folder id is 0 (`CSIDL_DESKTOP`) with the default-user token, so they land in the Default User desktop, are copied to the user's profile at the first logon, and are not in `All Users\Desktop`. Install ReactOS is on the install CD only.

## What was tried (QEMU, KVM, screenshots in `~/Documents/Liminal HQ/Remix builder/hide-icons/`)

1. The old pipeline's `hide-desktop-icons.reg` (both keys, five CLSIDs) with the old removal (All Users only): the five icons were gone; the three stock links stayed (`exp1/`).
2. The removal widened to All Users, `%USERPROFILE%\Desktop` and `%ALLUSERSPROFILE%\..\Default User\Desktop`, with `del /f /q`: only the remix's own shortcuts remained (`exp2/`).
3. The shipped feature, `desktop.hide_icons = true` and two own shortcuts, nothing else: the same (`exp3/`).

Own shortcuts (copied to All Users\Desktop at the first logon) stay visible: the removal names only the stock links.

## Not settled

- Which of the three desktops held the links was not read from the disk; All Users alone was proven not to be enough.
- The fork does not need a change. If the owner wants `HideIcons` itself to work, `CDefView` would have to honour `FWF_NOICONS` for the desktop (hide the list view's items); it was not applied.

## Later fork discs (RMX-362, RMX-363)

Since fork #125 the shell honours `HideIcons = 1` and hides the whole icon view, the remix's own shortcuts included, so `desktop.hide_icons` writes only the per-item `HideDesktopIcons` values, which the namespace filter reads and which never touch shortcuts in the Desktop folders. `desktop.hide_icons_for` chooses `HKCU` (default) or `HKLM` for them.
