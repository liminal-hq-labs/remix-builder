# Releasing the kit

How a fork release would carry the base kit, so a remix can be made from the published disc without the maker building anything. Nothing here changes a workflow: it waits for the owner's go.

## What a release would hold

For each published fork disc, three assets that belong together:

- `afterglow-X.Y.Z.iso`, the disc.
- `afterglow-remix-kit-X.Y.Z.tar`, the kit `remix-engine kit` writes from that disc.
- `SHA256SUMS`, which names both, so the kit's `iso.sha256` can be checked against the disc before anything is built.

The kit is about 0.6 MB, so it adds nothing noticeable to a release. It is made once, after the disc is final, from the disc and the checkout at the commit the disc was built from:

```sh
remix-engine kit --iso afterglow-X.Y.Z.iso --fork /path/to/afterglow-for-reactos --fork-commit COMMIT --out afterglow-remix-kit-X.Y.Z.tar
```

With the commit given, the kit records it, checks the disc's `README-AFTERGLOW.txt` against the fork's copy, and takes the licence pins from the checkout rather than the engine's table. A kit made without a commit works for private remixes only.

## Rules for the release

- The kit is made from the exact bytes of the disc that is published, never from a rebuild. The fork's disc is not byte-reproducible (its creation time is the build's wall clock), so a kit made from a rebuilt disc names a different SHA-256 and refuses the published one.
- The kit's name carries the disc's version. A new disc is a new kit; a remix names its disc by SHA-256 and never moves to another.
- Two runs of `remix-engine kit` on one disc give the same bytes, so the kit can be remade and compared at any time.
- `remix` keeps a kit it fetched as `kits/<iso sha256>.tar` in the work folder and checks its `SHA256SUMS` on every open.

## What would change in the fork

When the owner agrees, the fork's release workflow gains one step after the disc is built: run `remix-engine kit` on the disc and the checked-out commit, and upload the tar and the updated `SHA256SUMS` with the disc. Until then the kit is made by hand, as above, and kept beside the disc it describes.
