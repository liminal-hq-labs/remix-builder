# Remix Builder

<p align="center"><img src="assets/hero.svg" alt="Remix Builder — Make your own remix of Afterglow for ReactOS" width="100%"></p>

<p align="center">
  <a href="https://github.com/liminal-hq-labs/remix-builder/actions/workflows/ci.yml"><img src="https://github.com/liminal-hq-labs/remix-builder/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
  <img src="https://img.shields.io/badge/status-experimental-a3e635" alt="Status: experimental">
  <img src="https://img.shields.io/badge/licence-Apache--2.0%20OR%20MIT-3fb950" alt="Licence: Apache-2.0 OR MIT">
</p>

Make your own remix of Afterglow for ReactOS.

Pick a pattern, change the colours, wallpapers, shortcuts and programs, and get your own installable disc with a licence package beside it. A remix is a small folder — a recipe, a lock and your files — that the `remix` command line and the Remix Builder app both write, so anything made in the app can be rebuilt byte for byte from the command line later. The heavy lifting is done by `rl`, the [reactos-liminal](https://github.com/liminal-hq-labs/reactos-liminal) engine; this repository is the front end around it.

Remix Builder is unofficial: it is not made, endorsed or supported by the ReactOS Project, and the licence package it writes is not legal advice.

> **Status:** experimental, and nothing works yet. The repository holds the specification, the decisions and a Rust workspace whose commands all answer "not built yet" with the work package that builds them. There are no releases.

## What it's for

- Making a disc for a class, a kiosk or a demo that starts with your wallpaper, your shortcuts and your program at logon.
- Trying a colour scheme or a darker look across the whole desktop without building ReactOS.
- Shipping a remix to other people with every licence text, credit and source pointer it needs, checked by the tool.
- Recreating someone's remix from its folder, or from the commands that made it.

## Install and run

Nothing to install yet. From source, with the pinned Rust toolchain:

```sh
cargo run -p remix-cli -- --help
```

## Documentation

- [SPEC.md](SPEC.md) — behaviour and interfaces
- [docs/](docs/README.md) — the remix model, recipe keys, the command line, the event protocol, licences, the app's screens, Lintel, packaging
- [docs/work-packages.md](docs/work-packages.md) — what gets built, in what order
- [docs/decisions.md](docs/decisions.md) — decisions and why, and the owner's open calls
- [docs/progress.md](docs/progress.md) — phase log
- [AGENTS.md](AGENTS.md) — contributor and agent rules

## Contributing

Issues and pull requests are welcome. The house rules are in [AGENTS.md](AGENTS.md); run the checks it lists before opening a pull request.

## Part of Liminal HQ Labs

Remix Builder is a [Liminal HQ Labs](https://github.com/liminal-hq-labs) experiment. Experiments from Liminal HQ — early, rough and open. If it proves itself, it [graduates](https://github.com/liminal-hq-labs/.github/blob/main/docs/labs-charter.md#graduation) to [Liminal HQ](https://github.com/liminal-hq).

## Licence

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT licence](LICENSE-MIT), at your option.
