# `remix.theme`: the file `unattend.inf`'s `CustomDefaultThemeFile` names when the remix sets a wallpaper or a fit. It is the scheme's own
# `.theme` file with the remix's name and its desktop values (the wallpaper, `TileWallpaper`, `WallpaperStyle`) changed, so the visual
# style, colour style and size are the palette's exactly. The same CRLF text the base's `.theme` files use.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
from ..inf import InfFile
from ..notices import ascii_text
from .edits import set_line

NAME = "remix.theme"
WALLPAPER_FOLDER = "%SystemRoot%\\Web\\Wallpaper\\"
# `fit` to (`WallpaperStyle`, `TileWallpaper`), as Windows writes them.
STYLES = {"fill": (10, 0), "fit": (6, 0), "stretch": (2, 0), "centre": (0, 0), "tile": (0, 1)}
DESKTOP = "Control Panel\\Desktop"


def render(scheme_theme: bytes, title: str, wallpaper_file: str | None, fit: str | None) -> bytes:
	"""`remix.theme` from the scheme's `.theme` bytes. `wallpaper_file` is the wallpaper's file name (`Lake.bmp`), `None` to keep the
	scheme's own; `fit` is a key of `STYLES`, `None` to keep the scheme's own."""
	inf = InfFile(scheme_theme)
	while inf.lines and inf.lines[0][0].lstrip().startswith(";"):
		inf.lines.pop(0)  # the scheme's "generated, do not edit" note is not this file's
	inf.lines.insert(0, [f"; The Afterglow palette with the wallpaper settings of {ascii_text(title)}. Made by Remix Builder.", inf.eol])
	set_line(inf, "Theme", "DisplayName", f"DisplayName={ascii_text(title)}", NAME)
	if wallpaper_file is not None:
		set_line(inf, DESKTOP, "Wallpaper", f"Wallpaper={WALLPAPER_FOLDER}{wallpaper_file}", NAME)
	if fit is not None:
		style, tile = STYLES[fit]
		set_line(inf, DESKTOP, "TileWallpaper", f"TileWallpaper={tile}", NAME)
		set_line(inf, DESKTOP, "WallpaperStyle", f"WallpaperStyle={style}", NAME)
	data = inf.to_bytes()
	return data.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n")
