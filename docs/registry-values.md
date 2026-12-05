# Registry values a remix writes

How a remix's recipe keys reach the Windows registry of the system it installs, and the keys proposed for the settings the Afterglow fork reads: typography (RMX-45 to RMX-50) and the Porchlight welcome tour (RMX-59). **Everything under "Typography" and "Porchlight" is a proposal, not a decision**: no key here is in `rl`'s schema, and the owner has not ruled on them.

## How a remix reaches the registry

A remix never edits a hive file. It adds data that the base disc's own machinery applies, and every value it writes is a recipe key, so the lock records it and `remix explain` can say it in words.

- **On `rl`'s published disc** (the plan's base, `v0.1.0-rc.3` today): the first logon's `AGSETUP.CMD` imports the remix's settings files (`.reg`, regenerated in the new `afterglow.cab` by `firstboot.build_agsetup`, PLAN §1.3 step 3), and the live environment gets the same values through the `[AfterglowLive]` section of `syssetup.inf` (step 5). A key that the remix model owns is turned into one generated settings file (for example `remix-typography.reg`), the same way `[[startup]]` becomes `remix-run.reg`. The user's own `.reg` files go through `settings.reg_files` (RMX-21).
- **On the Afterglow fork's disc** (`liminal-hq-labs/afterglow-for-reactos`, a ReactOS source build): there is no `afterglow.cab` and no `AGSETUP.CMD`; defaults live in the hive INFs (`hivedef.inf`, `hivesft.inf`) and in INFs such as `porchlight_reg.inf` that the build adds. How a delta remix adds values to that disc — an extra registry INF that Setup applies, or edits to the INFs on the disc guarded by their published SHA-256 — is not designed yet. It is WP-RMX-18, behind the owner decision RMX-58.

This matters for the proposals below: **the typography and Porchlight values exist only in the fork.** The disc `rl` publishes runs stock ReactOS 0.4.16 binaries with Afterglow's patchers, which read none of them (`AfterglowFontHinting`, the LCD path behind `FontSmoothingType` 2 and Porchlight are the fork's source changes, SHELL-75 to SHELL-122 in the fork's `docs/decisions.md`). A remix of the `rl` disc that wrote them would write values nothing reads. So these keys are only offered when the base is a fork disc, and `rl schema` would refuse them for an `rl` base.

## Typography (proposed, RMX-45 to RMX-50)

One table, `[typography]`, whose keys map to the values the fork reads from `HKCU\Control Panel\Desktop`. The values are written for the default user (`HKU\.DEFAULT` and the default user hive), so every new account starts with them, as the fork's `hivedef.inf` does today.

| Key | Values (default first) | Registry value it writes | Fork reference |
|---|---|---|---|
| `typography.ui_face` | `afterglow-ui`, `adwaita-sans` | `afterglow-ui` writes nothing (the fork's default). `adwaita-sans` maps `MS Shell Dlg` and `MS Shell Dlg 2` (`FontSubstitutes`) and the six `WindowMetrics` fonts to Adwaita Sans, and needs the font files on the disc | SHELL-80, SHELL-81; the owner's typography decisions of 2026-12-05 make Adwaita Sans a selectable second face, "later" |
| `typography.smoothing` | `standard`, `cleartype`, `off` | `FontSmoothing` (`REG_SZ`) `"2"`, `"2"`, `"0"`; `FontSmoothingType` (`REG_DWORD`) 1, 2, unchanged | SHELL-53, SHELL-106 |
| `typography.orientation` | `rgb`, `bgr` | `FontSmoothingOrientation` 1, 0. Only matters with `cleartype` | SHELL-105 to SHELL-108 |
| `typography.hinting` | `light`, `full`, `none` | `AfterglowFontHinting` 1, 2, 0. Read at logon | SHELL-75 |
| `typography.stem_darkening` | `true`, `false` | `AfterglowStemDarkening` 1, 0. Read at logon | SHELL-75, SHELL-77 |
| `typography.contrast` | 1400, any whole number from 1000 to 2200 | `FontSmoothingGamma` (`REG_DWORD`). Only light-on-dark LCD text changes | SHELL-108, SHELL-109 |

The six ids map as: RMX-45 the table and where it writes, RMX-46 `ui_face`, RMX-47 `smoothing`, RMX-48 `orientation`, RMX-49 `hinting` and `stem_darkening`, RMX-50 `contrast`.

- **No separate gamma key.** The brief listed gamma and contrast as two settings and `FontSmoothingContrast` as a value. The fork has no `FontSmoothingContrast` value: like Windows, it stores the contrast that `SPI_SETFONTSMOOTHINGCONTRAST` sets in the value named `FontSmoothingGamma` (`win32ss/user/ntuser/sysparams.c`, `VAL_FONTSMOOTHINGCONTRAST = L"FontSmoothingGamma"`). So gamma and contrast are one setting and one key, `contrast`. A real display gamma would be new fork work.
- **Defaults write nothing.** A key left at its default adds no value, so a remix that does not touch typography has the fork's bytes exactly.
- **Not verified:** that `adwaita-sans` can be offered at all (the fork ships no Adwaita Sans files yet, and static instances of the variable font are the owner's "later"); that a value set by a first-logon import takes effect for the first user before their next logon (hinting is read at logon); that the default user hive is the right place on the fork's Setup path.

## Porchlight (proposed, RMX-59)

The fork's welcome tour, Porchlight (`AGPORCH.EXE`), starts at each user's logon from the default user's `Run` value `AfterglowPorchlight` until they untick "Show this at startup" (fork SHELL-121). The fork's build switch `AFTERGLOW_PORCHLIGHT` chooses `autostart` (the default), `menu` (no `Run` value) or `off` (nothing on the disc) (SHELL-122).

| Key | Values (default first) | What a delta remix writes |
|---|---|---|
| `welcome.tour` | `autostart`, `menu`, `off` | `autostart`: nothing. `menu`: `HKLM\Software\Liminal HQ\Afterglow Porchlight` `Autostart` = 0 (`REG_DWORD`), which the program honours with `/startup` and leaves without a window (SHELL-121). `off`: the same value, plus removing the Start menu entry and the program folder from the disc |

- **`AFTERGLOW_PORCHLIGHT` is a CMake switch**, so only a source build can set it. A remix is a delta on a built disc, so it reaches the same outcome through the machine value the fork documents for exactly this purpose ("A remix's unattended answer file that does not want the tour sets that machine value"). The `Run` value stays in the default user's hive and is harmless with `Autostart` 0.
- **`off` is the weak case.** Removing files from the fork's disc needs the same trim-on-disc work that RL-85.2 holds back for `rl`'s disc, so until WP-RMX-14 and WP-RMX-18 land, `off` is offered disabled with the reason, like System trim, and `menu` is the closest a remix can do.
- **Not verified:** any of it on a built fork disc; the fork has no release yet.

## What is not proposed here

The other fork defaults a remix might want — the caption height, the pointer sets, the logon saver, the balloon tips — are not mapped yet. Each becomes a key in the same way: the value the fork reads, the default that writes nothing, and the base kinds it applies to.
