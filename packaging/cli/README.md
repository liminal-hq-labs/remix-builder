# Remix Builder command line

`remix` is the command line of Remix Builder: make your own remix of Afterglow for ReactOS from the Afterglow Remaster's disc. This bundle holds the program, its engine and what they need to run. It is experimental and unofficial: not made, endorsed or supported by the ReactOS Project.

## What is in the bundle

- `bin/remix` — the command line.
- `share/remix-builder/remix-engine.pyz` and `remix-engine.pyz.sha256` — the engine, one zip archive of Python source that needs only Python 3.12 or later. `remix` finds it beside itself and checks it against the `.sha256` file when you run `remix doctor`.
- `share/remix-builder/engine.toml` — the host tools the engine was tested with.
- `share/remix-builder/errors/catalogue.toml` — the error codes `remix` can print.
- `share/doc/remix-builder/` — this file, `REQUIREMENTS.md`, `QUILL.md`, `NOTICE` and the two licences.

## Use it

Install the programs in [REQUIREMENTS.md](REQUIREMENTS.md), unpack the bundle anywhere and run it in place:

```sh
tar -xzf remix-cli-VERSION-x86_64-linux.tar.gz
cd remix-cli-VERSION-x86_64-linux
bin/remix --version
bin/remix --json doctor
bin/remix init --pattern dark --base-iso AFTERGLOW.iso my-remix
```

Set `REMIX_WORK` to a folder with room (a build needs about 18 GB free); the default is `~/.cache/remix-builder`. Nothing is installed outside the folder you unpacked, and nothing connects to a network unless you ask for a download.

## Source and licence

Apache-2.0 OR MIT. The engine is its own source: unzip `remix-engine.pyz` to read it. The repository is `https://github.com/liminal-hq-labs/remix-builder`; `remix-engine --version` names the commit this bundle was built from.
