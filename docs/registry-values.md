# Registry values a remix writes

How a remix's recipe keys reach the Windows registry of the system it installs, and the value each key writes: the desktop and mouse switches, typography (RMX-45 to RMX-50) and the Porchlight welcome tour (RMX-59). Each is a key of the engine's schema (`engine/src/remix_engine/schema.py`, WP-RMX-1), and `remix-engine explain` says what it writes in words. `schema.registry_targets()` lists the fixed values below for the kit's `base.json`, and `schema.registry_writes(key, value)` gives the values a resolved key writes. No value is verified on a booted fork disc until WP-RMX-9 does it. The Porchlight key's adoption is still the owner's call (RMX-59).

## How a remix reaches the registry

A remix never edits a hive file. It adds data that the base disc's own machinery applies, and every value it writes is a recipe key, so the lock records it and `remix explain` can say it in words.

- **On the Afterglow fork's disc** (`liminal-hq-labs/afterglow-for-reactos`, a ReactOS source build, the engine's only base): there is no `afterglow.cab` and no `AGSETUP.CMD`. Defaults live in the hive INFs (`hivedef.inf`, `hivesft.inf`) and in INFs such as `porchlight_reg.inf` that the build adds. A remix adds its values in `i386/remixreg.inf`, which `txtsetup.sif` `[HiveInfs.Install]` lists after the disc's own hive INFs, so text-mode Setup applies it at install: `HKLM` lines reach the machine hive and `HKCU` lines reach `.DEFAULT`, which Setup saves as the Default User hive, so every new account starts with them (FORK-DISC.md, "the three hooks a delta can use"). Your own `.reg` files (`[registry] files`, RMX-21) are converted to `AddReg` lines in the same INF. `[[startup]]` writes one `Run` value each.
- **Values Setup writes later.** Setup rewrites some values after it has applied `remixreg.inf`: the `DHCP`, `Dnscache` and `W32Time` services' `Start` and the fonts' registrations under `Windows NT\CurrentVersion\Fonts` come back as the base had them, and so do the `Run` values of the base's own programs. Files under `[registry] logon_files` are converted into the same INF and also done by `REMIX.CMD` at the first logon, one `reg add` or `reg delete` for each write or value deletion (`REG_DWORD` and `REG_SZ` only, and no `%` or double quote in a name or value, which the script cannot carry), so the value is set after Setup's own write. The installed-disk check expects them as it does the INF's. A `HKCU` operation in a logon file reaches the first user's hive (the Administrator's), which is the hive the installed-disk check reads for it (the payload row carries `"at_logon": true`); Setup writes some `HKCU` values into the Default User hive after the INF, so that hive is not checked for them. The recipe for dropping a `Run` value this way is below.
- **On the disc `rl` published** (the old pipeline, `v0.1.0-rc.3`): not a base of this engine (`probe` reports it as `rl-disc` and the engine refuses it with `base.kind`). It runs stock ReactOS 0.4.16 binaries, which read none of the typography or Porchlight values below.

**Dropping a `Run` value of the base's own programs.** A `.reg` file under `files` cannot remove `kbswitch.exe` or `AfterglowPorchlight`, because Setup writes them into the Default User hive after the INF. List this file under `[registry] logon_files` instead:

```reg
Windows Registry Editor Version 5.00

[HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run]
"kbswitch.exe"=-
"AfterglowPorchlight"=-
```

The first-logon script runs `reg delete` in the first user's hive, so the programs are gone from that user and every later logon. They stay in the Default User hive, so a second account made later still starts them.

The typography and Porchlight values exist only in the fork: `AfterglowFontHinting`, the LCD path behind `FontSmoothingType` 2 and Porchlight are its source changes (SHELL-75 to SHELL-122 in the fork's `docs/decisions.md`). So the keys are offered only for the `afterglow-fork` base, and a key whose feature the kit lacks (`typography`, `ui-font`, `porchlight`) is refused with `key.unsupported`.

## Desktop and mouse

Set by `remixreg.inf` for the default user. A key at its default writes nothing.

| Key | Values (default first) | Registry value it writes |
|---|---|---|
| `desktop.hide_icons` | `false`, `true` | One `REG_DWORD` 1 per item under `Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel` and `\ClassicStartMenu`: My Computer `{20D04FE0-3AEA-1069-A2D8-08002B30309D}`, My Documents `{450D8FBA-AD25-11D0-98A8-0800361B1103}`, My Network Places `{208D2C60-3AEA-1069-A2D7-08002B30309D}`, Recycle Bin `{645FF040-5081-101B-9F08-00AA002F954E}` and Internet Explorer `{871C5380-42A0-1069-A2EA-08002B30309D}`, in `HKCU` (the default) or `HKLM` (see `desktop.hide_icons_for`). These are what the fork's `CDesktopFolderViewCB::ShouldShow` reads; both Start menu styles, because the style is a user choice. Nothing is written to `Explorer\Advanced` `HideIcons`: on a shell that honours it (fork #125) it hides the whole icon view, the remix's own shortcuts too. Shortcuts in the Desktop folders are never checked against these values, so they stay. A true value also adds the four stock links to the first logon's removal ([HIDE-ICONS.md](briefs/engine/HIDE-ICONS.md)) |
| `desktop.hide_icons_for` | `current_user` (default), `all_users` | Only with `desktop.hide_icons = true`. `current_user` writes the values above under `HKCU`, which Setup saves into the Default User hive, so the first user and every user created later start with them; `all_users` writes them under `HKLM` instead, one set that covers every user, and a person who turns an icon back on in Display Properties writes `HKCU`, which wins |
| `desktop.icon_size` | 32, any whole number from 16 to 48 | `HKCU\Control Panel\Desktop\WindowMetrics` `Shell Icon Size` (`REG_SZ`) |
| `mouse.linear` | `false`, `true` | `HKCU\Control Panel\Mouse` `MouseSpeed`, `MouseThreshold1` and `MouseThreshold2` (`REG_SZ`), each `"0"` |
| `desktop.remove_links` | a list of link names | no registry value: the first logon deletes the named links from the All Users, the user's and the Default User desktops (setup makes the stock links in the Default User desktop) |
| `startmenu.remove_links` | a list of link names | no registry value: the first logon deletes `NAME.lnk` from the Programs folder of the All Users, the user's and the Default User Start menus (`...\Start Menu\Programs`) and from the user's and the Default User Quick Launch folders (`...\Application Data\Microsoft\Internet Explorer\Quick Launch`), one action `remove-menu-link-NN` each |

The value types of `Shell Icon Size` and the mouse values follow Windows' own (strings); that ReactOS reads them the same way is not verified.

## Typography (RMX-45 to RMX-50)

One table, `[typography]`, whose keys map to the values the fork reads from `HKCU\Control Panel\Desktop`. The values are written for the default user (`HKU\.DEFAULT` and the default user hive), so every new account starts with them, as the fork's `hivedef.inf` does today.

| Key | Values (default first) | Registry value it writes | Fork reference |
|---|---|---|---|
| `typography.ui_face` | `afterglow-ui`, `adwaita-sans` | `afterglow-ui` writes nothing (the fork's default). `adwaita-sans` maps `MS Shell Dlg` and `MS Shell Dlg 2` (`FontSubstitutes`) and the six `WindowMetrics` fonts to Adwaita Sans, and needs the font files on the disc | SHELL-80, SHELL-81; the owner's typography decisions of 2026-12-05 make Adwaita Sans a selectable second face, "later" |
| `typography.smoothing` | `standard`, `cleartype`, `off` | `FontSmoothing` (`REG_SZ`) `"2"`, `"2"`, `"0"`; `FontSmoothingType` (`REG_DWORD`) 1, 2, unchanged | SHELL-53, SHELL-106 |
| `typography.orientation` | `rgb`, `bgr` | `FontSmoothingOrientation` 1, 0. Only matters with `cleartype` | SHELL-105 to SHELL-108 |
| `typography.hinting` | `light`, `full`, `none` | `AfterglowFontHinting` 1, 2, 0. Read at logon | SHELL-75 |
| `typography.stem_darkening` | `true`, `false` | `AfterglowStemDarkening` 1, 0. Read at logon | SHELL-75, SHELL-77 |
| `typography.contrast` | 1400, any whole number from 1000 to 2200 | `FontSmoothingGamma` (`REG_DWORD`). Only light-on-dark LCD text changes | SHELL-108, SHELL-109 |

The six keys write the values below to `HKCU\Control Panel\Desktop`. The ids map as: RMX-45 the table and where it writes, RMX-46 `ui_face`, RMX-47 `smoothing`, RMX-48 `orientation`, RMX-49 `hinting` and `stem_darkening`, RMX-50 `contrast`.

- **No separate gamma key.** The brief listed gamma and contrast as two settings and `FontSmoothingContrast` as a value. The fork has no `FontSmoothingContrast` value: like Windows, it stores the contrast that `SPI_SETFONTSMOOTHINGCONTRAST` sets in the value named `FontSmoothingGamma` (`win32ss/user/ntuser/sysparams.c`, `VAL_FONTSMOOTHINGCONTRAST = L"FontSmoothingGamma"`). So gamma and contrast are one setting and one key, `contrast`. A real display gamma would be new fork work.
- **Defaults write nothing.** A key left at its default adds no value, so a remix that does not touch typography has the fork's bytes exactly.
- **Not verified:** that `adwaita-sans` can be offered at all (the fork ships no Adwaita Sans files yet, and static instances of the variable font are the owner's "later"); that a value set by a first-logon import takes effect for the first user before their next logon (hinting is read at logon); that the default user hive is the right place on the fork's Setup path.

## Porchlight (RMX-59)

The fork's welcome tour, Porchlight (`AGPORCH.EXE`), starts at each user's logon from the default user's `Run` value `AfterglowPorchlight` until they untick "Show this at startup" (fork SHELL-121). The fork's build switch `AFTERGLOW_PORCHLIGHT` chooses `autostart` (the default), `menu` (no `Run` value) or `off` (nothing on the disc) (SHELL-122).

| Key | Values (default first) | What a delta remix writes |
|---|---|---|
| `welcome.tour` | `autostart`, `menu`, `off` | `autostart`: nothing. `menu`: `HKLM\Software\Liminal HQ\Afterglow Porchlight` `Autostart` = 0 (`REG_DWORD`), which the program honours with `/startup` and leaves without a window (SHELL-121). `off`: the same value, plus leaving Porchlight's program, images, Start menu entry and `Run` value off the installed system through the trim's internal `porchlight` group ([trim.md](trim.md), RMX-244) |

- **`AFTERGLOW_PORCHLIGHT` is a CMake switch**, so only a source build can set it. A remix is a delta on a built disc, so it reaches the same outcome through the machine value the fork documents for exactly this purpose ("A remix's unattended answer file that does not want the tour sets that machine value"). The `Run` value stays in the default user's hive and is harmless with `Autostart` 0.
- **`off` uses the trim.** It adds the internal `porchlight` group, so the program is never installed (RMX-244). `menu` and `off` need the kit feature `porchlight`.
- **Not verified:** any of it on a built fork disc; the fork has no release yet.

## Optional components (the add-on switch)

The fork's Setup offers to download Gecko and WineVDM when their installers are missing from the disc. It reads one machine value to skip that quietly (its `addons.c`, SETUP-57 and SETUP-58).

| Written when | Registry value it writes | What the fork does |
|---|---|---|
| the kit has `addons-switch` and the trim leaves an add-on group (`gecko`, `winevdm`) off, on any target | `HKLM\Software\Liminal HQ\Afterglow Setup` `OfferAddons` = 0 (`REG_DWORD`), one `AddReg` line in `remixreg.inf`, `source` `trim.addons` in the payload manifest | with the value a DWORD equal to 0 and the add-on's installer missing, the add-on is skipped with no question, no `rapps.exe` and no error box; with both skipped the "Optional Components" box never appears. Absent, non-zero or not a DWORD is the stock offer; an installer that is present is installed as before; one that is present but fails keeps the offer |

- **Where it is read.** Syssetup's second stage, after text-mode Setup has applied `remixreg.inf` through `txtsetup.sif` `[HiveInfs.Install]`. The fork's own disc does not set it, and the key needs no default.
- **Checked.** The installed-disk check reads it from the installed SOFTWARE hive like any other row of `install.registry`; a missing value, another type or another number is a `registry` difference and fails the run.
- **Verified** under QEMU with KVM on `afterglow-2db526c.iso`, attended and unattended ([trim.md](trim.md), "Verified on a boot").

## What is not proposed here

The other fork defaults a remix might want — the caption height, the pointer sets, the logon saver, the balloon tips — are not mapped yet. Each becomes a key in the same way: the value the fork reads, the default that writes nothing, and the base kinds it applies to.
