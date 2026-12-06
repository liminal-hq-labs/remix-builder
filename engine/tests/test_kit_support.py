# Helpers for the kit tests: build the synthetic disc's kit once, change a kit's files, and make a fork checkout that holds a README.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import os
import subprocess
from pathlib import Path

import fakedisc
from remix_engine import kit

GIT_ENVIRONMENT = {
	"GIT_AUTHOR_NAME": "t",
	"GIT_AUTHOR_EMAIL": "t@example.invalid",
	"GIT_COMMITTER_NAME": "t",
	"GIT_COMMITTER_EMAIL": "t@example.invalid",
}


def build(iso: Path, out: Path, work: Path, **options) -> Path:
	return kit.build(iso, out, work, **options)


def tar_files(path: Path) -> dict[str, bytes]:
	"""Every file of a kit tar, without checking it."""
	return kit._read_members(path)


def rewrite(source: Path, target: Path, change: dict[str, bytes | None]) -> Path:
	"""A copy of a kit tar with some files replaced (or removed, for `None`) and fresh sums."""
	files = {name: data for name, data in tar_files(source).items() if name != "SHA256SUMS"}
	for name, data in change.items():
		if data is None:
			del files[name]
		else:
			files[name] = data
	kit.write_tar(target, files)
	return target


def fork_checkout(folder: Path, readme: bytes) -> tuple[Path, str]:
	"""A git repository with the fork's files the kit reads, `docs/disc/README-AFTERGLOW.txt` among them, and its commit."""
	repository = folder / "fork"
	assets = repository / "assets" / "afterglow"
	assets.mkdir(parents=True)
	(repository / "docs" / "disc").mkdir(parents=True)
	(repository / "docs" / "disc" / "README-AFTERGLOW.txt").write_bytes(readme)
	(assets / "art-provenance.json").write_text(
		'{"source": {"repo": "liminal-hq/afterglow-themes", "commit": "' + "e" * 40 + '"}, "files": []}'
	)
	(assets / "savers.toml").write_text('[source]\nrepo = "liminal-hq-labs/afterglow-savers"\ncommit = "' + "5" * 40 + '"\n')
	(assets / "fonts.toml").write_text('[source]\nurl = "https://example.invalid/Selawik.zip"\nversion = "9.9"\n')
	(assets / "optional.toml").write_text("")
	environment = {**GIT_ENVIRONMENT, "PATH": os.environ["PATH"]}
	subprocess.run(["git", "init", "-q", str(repository)], check=True)
	subprocess.run(["git", "-C", str(repository), "add", "."], check=True)
	subprocess.run(["git", "-C", str(repository), "commit", "-q", "-m", "fork"], check=True, env=environment)
	done = subprocess.run(["git", "-C", str(repository), "rev-parse", "HEAD"], check=True, capture_output=True, text=True)
	return repository, done.stdout.strip()


def disc_with(tmp_path: Path, edits: dict[str, bytes | None], name: str = "edited.iso") -> Path:
	"""A synthetic fork disc whose tree has some files replaced (or removed, for `None`)."""
	tree = fakedisc.build_tree(tmp_path / f"tree-{name}", tmp_path)
	for path, data in edits.items():
		if data is None:
			(tree / path).unlink()
		else:
			(tree / path).write_bytes(data)
	return fakedisc.write_iso(tree, tmp_path / name)
