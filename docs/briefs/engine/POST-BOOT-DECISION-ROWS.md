# Post-boot fixes — decision rows for the lead

Integrated into docs/decisions.md as RMX-202 (the goldens) and RMX-198 (the key stays ungated; the shell fix proved unnecessary).

Rows to append to `docs/decisions.md` once ids are reserved.

| Id | Decision | Choice and why |
|---|---|---|
| RMX-? | The app goldens now include the seventh pattern, "Quill try-me" | The Start screen, the tab order and the pseudo-locale frames were stale after the pattern was added; frames were viewed, not only diffed. |
| RMX-? | Docs state what the WP-RMX-9 boot observed: `desktop.hide_icons` does not hide icons on the fork's shell (a follow-up is investigating), and Setup creates an absolute directory empty | The key stays ungated and in its patterns by the owner's call that the shell is to be fixed. OWNER DECISION: gate the key if the shell fix is dropped \| not gated \| `schema.py` `desktop.hide_icons`. |
