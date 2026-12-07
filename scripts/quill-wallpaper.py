#!/usr/bin/env python3
# Makes Quill's 1024 x 768 try-me wallpaper with an ordered dither instead of Quill's random one, so the guest's copies of it compress.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Usage: quill-wallpaper.py --quill DIR SVG OUT.bmp [--dither ordered|random|none]
#   --quill DIR   a Quill checkout, used read-only: its guest/quillify.py does the drawing, cropping and scaling
#   SVG           the Afterglow dusk-dark-smooth wallpaper's SVG master
#   OUT.bmp       the 24-bit BMP to write
#   --dither      ordered (default): the 8 x 8 Bayer matrix on the 16-bit scaled picture, a repeating pattern
#                 random: what `quillify.py --dither 1` writes (triangular noise of one level)
#                 none: what `quillify.py` writes with no dither (the gradient bands)
#
# The smooth wallpaper bands at 8 bits, so it is dithered. Random noise is nearly incompressible, and the guest holds the picture twice
# (the file's pages and the 32-bit copy the display driver makes): about 1.1 MB of the saved state. The ordered dither is as smooth to
# the eye, and its repeating pattern compresses to a sixth of that. docs/quill.md has the measurement.
import argparse
import importlib.util
import os
import sys
import tempfile

import numpy as np


def load_quillify(quill):
	path = os.path.join(quill, "site", "try-reactos", "guest", "quillify.py")
	if not os.path.isfile(path):
		sys.exit(f"quill-wallpaper: {quill} has no site/try-reactos/guest/quillify.py")
	sys.dont_write_bytecode = True
	spec = importlib.util.spec_from_file_location("quillify", path)
	module = importlib.util.module_from_spec(spec)
	spec.loader.exec_module(module)
	return module, os.path.dirname(path)


def ordered(q, svg, emblem, out):
	"""The composite of quillify.py, scaled to 16 bits a channel, then dithered once with the Bayer matrix and written at 8."""
	with open(svg, encoding="utf-8") as f:
		text = f.read()
	if 'viewBox="0 0 %d %d"' % (q.WIDTH, q.HEIGHT) not in text:
		sys.exit(f"quill-wallpaper: {svg} is not a {q.WIDTH} x {q.HEIGHT} wallpaper")
	sun = q.find_sun(text)
	if sun is None or sun[2] != q.SUN_RADIUS:
		sys.exit(f"quill-wallpaper: the sun is not at {q.SUN} with radius {q.SUN_RADIUS} in {svg}")
	width, height = q.OUT_SIZE
	with tempfile.TemporaryDirectory() as tmp:
		base, over, full, raw = (os.path.join(tmp, name) for name in ("base.png", "over.png", "full.png", "small.rgb"))
		q.run(["rsvg-convert", "-w", str(q.WIDTH), "-h", str(q.HEIGHT), "-o", base, svg])
		q.run(["rsvg-convert", "-w", str(q.WIDTH), "-h", str(q.HEIGHT), "-o", over, emblem])
		q.run(["magick", base, over, "-compose", "over", "-composite", "-alpha", "off", full])
		crop = ["-crop", "%dx%d+%d+0" % (q.CROP_WIDTH, q.HEIGHT, q.CROP_X), "+repage", "-filter", "Lanczos", "-resize", "%dx%d!" % q.OUT_SIZE]
		q.run(["magick", full, *crop, "-alpha", "off", "-depth", "16", "-endian", "LSB", "rgb:" + raw])
		deep = np.fromfile(raw, dtype="<u2").reshape(height, width, 3).astype(np.float64) / 257.0
		threshold = np.tile(q.bayer8(), (height // 8 + 1, width // 8 + 1))[:height, :width, None]
		pixels = np.clip(np.floor(deep + threshold), 0, 255).astype(np.uint8)
		pixels.tofile(raw)
		q.run(["magick", "-size", "%dx%d" % q.OUT_SIZE, "-depth", "8", "rgb:" + raw, "-type", "TrueColor", "BMP3:" + out])


def main(argv):
	parser = argparse.ArgumentParser(description="Quill try-me wallpaper with an ordered dither")
	parser.add_argument("--quill", required=True)
	parser.add_argument("svg")
	parser.add_argument("out")
	parser.add_argument("--dither", choices=("ordered", "random", "none"), default="ordered")
	args = parser.parse_args(argv)
	q, guest = load_quillify(args.quill)
	emblem = os.path.join(guest, "quill-emblem.svg")
	if args.dither == "ordered":
		ordered(q, args.svg, emblem, args.out)
	else:
		q.quillify(args.svg, emblem, args.out, None, 1 if args.dither == "random" else 0)
	print(f"quill-wallpaper: {args.out} ({args.dither})")


if __name__ == "__main__":
	main(sys.argv[1:])
