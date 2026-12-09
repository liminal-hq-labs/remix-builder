# App glossary

The words the Remix Builder app uses, and the internal words it does not. The app speaks to someone who has never used the tool and does not know how a build works, so a page says what a thing is for in their terms. Where a technical word has to stay, it is explained once and the technical name sits in a details line or a tooltip, never in the heading or the label.

The table is read by `apps/remix-app/tests/plain_words.rs`. A word in backticks in the first column may not appear in the app's text: the message catalogue (`apps/remix-app/messages/en-CA/*.toml`) or the error catalogue (`errors/catalogue.toml`). The third column says where a banned word may still appear, as catalogue ids in backticks (a message key, or `error:` and an error code); a dash means nowhere. Words in the first column without backticks are allowed and listed so they are explained the same way everywhere.

## Writing rules

- Plain Canadian English, sentence case, real em dashes.
- Verbs are the same everywhere: Add, Remove, Choose, Open, Create, Check, Build. A button names what it does; "OK" only closes a window that has nothing to decide.
- A label matches its page title and its menu name. A field's name in an error is the name on the page.
- An error says what happened, why in a few words, and what to do next.
- The command line shares the error catalogue, so its words are plain too; a command name appears only where the command line is the only way to act.

## Banned words

| Term | Say instead | Where it stays |
| --- | --- | --- |
| `kit` | the base disc's details, "Remix Builder has read the base disc" | — |
| `recipe` | the remix, its settings | — |
| `key` | setting (the name on the page) | — |
| `lock` | made ready to build | `error:lock.drift` (the one command-line hint) |
| `cabinet` | the installer files | — |
| `component` | licence details (what you add), software (what is on the disc) | — |
| `package` | licence folder, included sources | — |
| `hive` | — | — |
| `INF` | — | — |
| `sidecar` | — | — |
| `delta` | what changed | — |
| `inventory` | list of software | — |
| `stock` | standard, the disc's own | — |
| `profile` | what to install | — |
| `declare` | add licence details | — |
| `journal` | the commands that repeat your edits | — |
| `schema` | — | — |

## Allowed technical words

| Term | Plain wording | Where it is explained |
| --- | --- | --- |
| ISO | disc image | the chooser's file type, "Disc images (ISO)" |
| licence | licence | everywhere; "Licences and sources" is a page |
| SHA-256 | checksum | explained once in the download and fetch dialogs ("checksum (SHA-256)"), then called a checksum; the disc's checksum on the Result page keeps the name beside it |
| KVM | hardware virtualisation | the check row and the error say what it is for before the name |
| test boot | starting your disc in a virtual computer to see that it works | the Check and build page and the Result page say it once |
| QEMU | the virtual computer | the Result page names it in a details line |
| v86 | a web page that runs the remix | the System trim note and the error name it after saying what it is |
| pattern | a ready-made starting point | the Start page explains it once |
| registry | the system's settings database | the Apps and files warning says what it can change |
| remix.toml | the file that holds a remix's settings | the System trim notes for individual files |
