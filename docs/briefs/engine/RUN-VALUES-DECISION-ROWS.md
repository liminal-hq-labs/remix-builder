# Quill state size: the two `Run` values, decision rows for the lead

Numbered by the lead on integration; the `RMX-?` ids are placeholders.

| Id | Decision | Choice and why |
|---|---|---|
| RMX-? | `quill-tryme` deletes the first user's `kbswitch.exe` and `AfterglowPorchlight` `Run` values at the first logon | They go in `patterns/quill-tryme/reg/quill-state-size-logon.reg` under `[registry] logon_files`, which the engine already deletes in the first user's hive and the installed-disk check already reads there. Measured on a full build with Quill `fa30e237`: state 14,021,334 bytes against 14,191,407 (-0.17 MB), first visit 16,790,335 against 16,960,408; `check-state.sh` three runs, `check-clean.ts` pass, host link 13 of 15 and clipboard 24 of 30 as before. The cold boot's tray has no language indicator, which the target picture shows ("EN"); Porchlight stays a Start menu entry and starts nothing at logon. A second account made later still starts both programs. OWNER DECISION: drop the two values (owner asked for it) \| dropped \| delete the last four lines of `reg/quill-state-size-logon.reg`. |
| RMX-? | The state-size table's `Run` values row is now landed, and `docs/quill.md` counts the first visit as 16.79 MB | The row said "No" because the hive edit was not done at the first logon; `logon_files` does it. The "levers not used" paragraph drops the row and its sum goes from 0.65 to 0.5 MB. Swap: the table in `docs/quill.md`. |
