# Quill state size: changes the lead or the engine's owner still has to make

Integrated: the `logon_files` change is applied (RMX-255 to RMX-257) and the rows are in docs/decisions.md; the two `HKCU` `Run` values and the ordered dither for Quill's `quillify.py` are follow-ups in docs/progress.md.

The state work ([docs/quill.md](../../quill.md), "State size") shrank the first visit from 17.68 MB to 16.31 MB with files in the pattern and a script. The last 0.35 MB needs one engine change, written and tested here but not applied: `engine/src` was not touched.

## The engine change: `[registry] logon_files`

Setup writes some values after the hive INF (`remixreg.inf`) has been applied, so a `.reg` file under `[registry] files` does not stick for them. Measured on a real build, the first-logon check then fails with "11 registry value(s) differ": `DHCP`, `Dnscache` and `W32Time` come back with `Start` 2, the four Source Sans Pro font values are still registered, and `kbswitch.exe` and `AfterglowPorchlight` are still in the `Run` key. A new key, `registry.logon_files`, takes `.reg` files whose writes and value deletions are also done by `REMIX.CMD` at the first logon with `reg add` and `reg delete`, after which the installed-disk check passes.

[STATE-SIZE-LOGON-REGISTRY.patch](STATE-SIZE-LOGON-REGISTRY.patch) is the whole change (`git apply` takes it from the repository root): `schema.py` (the key), `lockfile.py` (the files are hashed with `reg_files`), `delta/hiveinf.py` (`logon_ops`, which also lands in `remixreg.inf` and the payload's `install.registry`, so `remix verify` and the image check expect them) and `delta/plan.py` (`_logon_registry`, one `registry-NN` action each). It writes only DWORD and string values and deletions (anything else is `key.unsupported`) and refuses a name with `%` or a double quote, as the first-logon script can carry neither. Existing remixes keep their lock, nonce and payload: an empty list adds nothing.

Tested: a real `quill-tryme` build with the patched engine (install, first logon, cold boot, normal form) passes its own check; the engine's tests pass except the ones that count the schema's keys. What to update with it:

- `engine/schema/recipe-schema.json`, regenerated (`test_the_committed_schema_equals_the_command_output`), and `engine/tests/test_recipe.py` `test_the_schema_has_every_key_of_the_brief`;
- `crates/remix-cli/tests/golden/init.json` `schema_sha256` (WP-RMX-14b's files, so not done here) and any golden that lists the keys;
- `docs/recipe-keys.md` and `docs/briefs/engine/INTERFACES.md` ("The first-logon script": the `registry-NN` actions);
- the pattern: `logon_files = ["reg/quill-state-size-logon.reg"]` under `[registry]` in `patterns/quill-tryme.toml`, and the file below as `patterns/quill-tryme/reg/quill-state-size-logon.reg`.

```text
Windows Registry Editor Version 5.00

; Less in the saved machine state: values Setup writes after the install, so they are set again at the first logon.
;
; (c) Copyright 2026 Liminal HQ, Scott Morris
; SPDX-License-Identifier: Apache-2.0 OR MIT

[HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Services\DHCP]
"Start"=dword:00000004

[HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Services\Dnscache]
"Start"=dword:00000004

[HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Services\W32Time]
"Start"=dword:00000004

[HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts]
"Source Sans Pro (TrueType)"=-
"Source Sans Pro Bold (TrueType)"=-
"Source Sans Pro Bold Italic (TrueType)"=-
"Source Sans Pro Italic (TrueType)"=-
```

Measured with it: state 13,185,436 bytes (13,536,533 without), first visit 15,954,495 bytes (16,305,592), `check-state.sh` pass.

Not in the patch, and why: deleting the two `HKCU` `Run` values (`kbswitch.exe`, `AfterglowPorchlight`, 0.15 MB, within noise of the other rows) fails the image check, because the check reads `HKCU` writes from the Default User hive and the first logon changes the Administrator's. Doing it would take `reg load` of the template hive, which was not tried.

## For Quill

- `site/try-reactos/guest/quillify.py` could take `--dither ordered` (the 8 x 8 Bayer matrix on the 16-bit scaled picture, `scripts/quill-wallpaper.py` here is the working code), and `qagrr/build-with-rl.sh` could use it: the random dither of one level is 1.0 MB of every first visit, twice over in the guest's memory, and the ordered one looks the same on screen.
- Nothing else: `build-state.sh` already uses `zstd -22 --ultra`, and the memory-fill step and `ram=` gave nothing on this image.

## For the lead

- `docs/decisions.md`: append the rows of [STATE-SIZE-DECISION-ROWS.md](STATE-SIZE-DECISION-ROWS.md) and flip `docs/ids/RMX-250-254-state-size.toml` to "in use".
- `SPEC.md`, `docs/progress.md` and `docs/work-packages.md` are untouched; the behaviour is in `docs/quill.md`.
