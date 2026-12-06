# Requirements

What a computer needs to build a remix with this bundle. `bin/remix --json doctor` checks all of it and says what is missing.

- **x86_64 Linux.** The bundle is built and tested on Ubuntu 24.04.
- **Python 3.12 or later**, with nothing else from pip. Ubuntu 24.04's `python3` is 3.12.
- **The disc tools**, all packages on Ubuntu 24.04:

  ```sh
  sudo apt-get install python3 xorriso genisoimage gcab cabextract mtools qemu-system-x86 qemu-utils zstd
  ```

  The versions the engine was tested with are in `share/remix-builder/engine.toml` (`xorriso` 1.5.8, `mkisofs` 3.02a09 or `genisoimage` 1.1.11, `gcab` 1.6, `cabextract` 1.11, `mtools` 4, `qemu-system-i386` 11, `zstd` 1.5). A different version works and `remix doctor` warns that the bytes may differ.
- **KVM** (`/dev/kvm` you can open) for the test boot. Without it a test boot takes hours; a build without the test boot does not need it.
- **Room.** About 18 GB free in the work folder (`REMIX_WORK`) and in the remix folder.
- **The Afterglow Remaster disc** the remix is made from. It is not part of this bundle.
- Optional: a running `systemd --user` manager, which `remix` uses to cap a build's memory.
