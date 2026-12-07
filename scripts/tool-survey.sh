#!/usr/bin/env bash
# Survey which builds of the engine's external tools run on this host and behave as the engine needs (WP-RMX-R0).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
# Every probe is the engine's own command line, copied from engine/src/remix_engine (isowrite.py, cab.py, isoread.py, probe.py, vm/mtools.py, vm/vm.py,
# image/parts.py) and engine/tests (fakedisc.py, vm_support.py). Nothing here is engine code, and it is CI-only: GitHub's hosted runners.
#
# Usage: bash scripts/tool-survey.sh HOST OUTDIR, or bash scripts/tool-survey.sh build-cdrtools PREFIX to build the cdrtools source.
# Environment: SURVEY_SOURCE (where the tools came from), SURVEY_ONLY (groups: inventory iso cab mtools zstd qemu path),
# SURVEY_CDRTOOLS (a cdrtools mkisofs built from source), SURVEY_PY (the Python for the helper).

# shellcheck disable=SC2015  # `A && B || C` is meant: C describes the failure
set -uo pipefail

HOST="${1:?usage: tool-survey.sh HOST OUTDIR}"
OUT="${2:?usage: tool-survey.sh HOST OUTDIR}"
SOURCE="${SURVEY_SOURCE:-unspecified}"
ONLY=" ${SURVEY_ONLY:-inventory iso cab mtools zstd qemu path} "
EPOCH=1767225600
PUBLISHER="Liminal HQ Labs (unofficial ReactOS remaster)"
# The longest path in the proxy kit's disc-tree.json (117 characters, six folders deep).
LONG="reactos/winsxs/manifests/x86_microsoft.windows.common-controls_6595b64144ccf1df_5.82.2600.2982_none_deadbeef.manifest"
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export TZ=UTC MTOOLS_SKIP_CHECK=1 MSYS2_ARG_CONV_EXCL='*' # no path rewriting between a Git Bash or MSYS2 shell and native programs, as the engine will not have it

if [ "$HOST" = build-cdrtools ]; then # build-cdrtools PREFIX: the same 3.02a09 source on every host, so the ISOs can be compared
	url=https://downloads.sourceforge.net/project/cdrtools/alpha/cdrtools-3.02a09.tar.bz2
	src="$(mktemp -d)"
	mkdir -p "$OUT"
	curl -fsSL --retry 3 -o "$src/cdrtools.tar.bz2" "$url" || exit 1
	{ echo "$url"; if command -v sha256sum >/dev/null; then sha256sum "$src/cdrtools.tar.bz2"; else shasum -a 256 "$src/cdrtools.tar.bz2"; fi; } >"$OUT/source.txt"
	tar -xjf "$src/cdrtools.tar.bz2" -C "$src" && cd "$src/cdrtools-3.02" || exit 1
	extra=()
	export CC="gcc -std=gnu89 -w" CFLAGS="-std=gnu89 -w"
	case "$(uname -s)" in # the rules know "cygwin32_nt", not the versioned uname, and have no x86_64 flavour of it
	CYGWIN* | MSYS* | MINGW*)
		extra=(OSNAME=cygwin32_nt)
		for kind in gcc cc; do cp "RULES/i686-cygwin32_nt-$kind.rul" "RULES/x86_64-cygwin32_nt-$kind.rul"; done
		sed -i 's/-mwin32//' RULES/*cygwin32_nt-gcc.rul ;;
	esac
	make -s CCOM=gcc COPTX="-std=gnu89 -w" INS_BASE="$OUT" DEFINSUSR="$(id -un)" DEFINSGRP="$(id -gn)" "${extra[@]+"${extra[@]}"}" install >"$OUT/build.log" 2>&1
	ls "$OUT"/bin/mkisofs* >/dev/null 2>&1 || { tail -30 "$OUT/build.log" >&2; tail -40 incs/*/config.log >>"$OUT/build.log" 2>&1; exit 1; }
	exit 0
fi

mkdir -p "$OUT/logs" "$OUT/files"
mixed() { if command -v cygpath >/dev/null 2>&1; then cygpath -m "$1"; else printf '%s' "$1"; fi; }
OUT="$(mixed "$(cd "$OUT" && pwd)")"
: >"$OUT/probes.tsv"

W="$(mixed "$(mktemp -d)")"
HELPER="$(mixed "$REPO/scripts/tool-survey-helper.py")"
FIXTURE="$(mixed "$REPO/engine/tests/fixtures/synthetic-fork")"

PY="${SURVEY_PY:-}"
if [ -z "$PY" ]; then
	for candidate in python3 python py; do
		if command -v "$candidate" >/dev/null 2>&1 && "$candidate" -c 'import socket' >/dev/null 2>&1; then PY="$candidate" && break; fi
	done
fi
if [ -n "$PY" ] && command -v cygpath >/dev/null 2>&1 && [ "${PY#*\\}" != "$PY" ]; then PY="$(cygpath -u "$PY")"; fi
py() { "$PY" "$HELPER" "$@" | tr -d '\r'; }

want() { case "$ONLY" in *" $1 "*) return 0 ;; *) return 1 ;; esac; }
have() { command -v "$1" >/dev/null 2>&1; }
clean() { tr '\t\r\n' '   ' | cut -c1-600; }
rec() { printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$(printf '%s' "$4" | clean)" | tee -a "$OUT/probes.tsv" >&2; }
sha() {
	if have sha256sum; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi
}
# timed SECONDS CMD...: a command with its output where the caller sent it; killed after SECONDS (RC 124)
timed() {
	local seconds="$1" pid watcher
	shift
	"$@" </dev/null &
	pid=$!
	( sleep "$seconds"; kill -9 "$pid" ) >/dev/null 2>&1 &
	watcher=$!
	wait "$pid"
	RC=$?
	kill "$watcher" >/dev/null 2>&1
	[ "$RC" = 137 ] && RC=124
	return 0
}
# run NAME CMD...: output to logs/NAME.out and .err, status in RC
run() {
	local name="$1"
	shift
	timed 120 "$@" >"$OUT/logs/$name.out" 2>"$OUT/logs/$name.err"
}
# sp TOOL PATH: PATH as TOOL wants it. A program built for MSYS or Cygwin wants /c/x or /cygdrive/c/x, a native one wants C:/x.
sp() {
	local exe
	exe="$(command -v "$1")"
	[ -f "$exe.exe" ] && exe="$exe.exe"
	if have cygpath && grep -qaE 'cygwin1\.dll|msys-2\.0\.dll' "$exe" 2>/dev/null; then spell "$2" posix; else printf '%s' "$2"; fi
}
lba() { # ISO FILE: where each file's data starts, from xorriso, or from the helper where there is no xorriso
	if have xorriso; then xorriso -indev "$(sp xorriso "$1")" -find / -type f -exec report_lba 2>/dev/null | grep '^File data' >"$2"; else py lbas "$1" >"$2"; fi
}
in_dir() { # DIR NAME CMD...: run in a folder without a subshell, so RC survives
	local folder="$1"
	shift
	pushd "$folder" >/dev/null || return 1
	run "$@"
	popd >/dev/null || return 1
}
tail_of() { cat "$OUT/logs/$1.err" "$OUT/logs/$1.out" 2>/dev/null | tail -c "${2:-300}"; }
# Path spellings the engine could write on this host: C:/x, /c/x (MSYS2, Git Bash) and /cygdrive/c/x (Cygwin).
spell() {
	local path="$1" style="$2" unix
	if ! have cygpath; then printf '%s' "$path"; return; fi
	unix="$(cygpath -u "$path")"
	case "$style" in
	mixed) printf '%s' "$path" ;;
	posix) printf '%s' "$unix" ;;
	other) case "$unix" in /cygdrive/*) printf '/%s' "${unix#/cygdrive/}" ;; /?/*) printf '/cygdrive%s' "$unix" ;; *) printf '%s' "$unix" ;; esac ;;
	esac
}
STYLES="mixed"
if have cygpath; then STYLES="mixed posix other"; fi

closure() { # EXE: the non-system libraries it loads, as "N bytes"
	local list="$W/closure.txt" queue="$1" next f lib libs
	: >"$list"
	while [ -n "$queue" ]; do
		next=""
		for f in $queue; do
			case "$(uname -s)" in
			Darwin) libs="$(otool -L "$f" 2>/dev/null | awk 'NR>1{print $1}')" ;;
			Linux) libs="$(ldd "$f" 2>/dev/null | awk '{for(i=1;i<=NF;i++) if($i=="=>") print $(i+1)}')" ;;
			*) # Windows: never `ldd`, which starts the program; read the import table and look beside the file
				libs=""
				for lib in $(objdump -p "$f" 2>/dev/null | awk '/DLL Name:/{print $3}'); do
					for dir in "$(dirname "$f")" /usr/bin; do [ -f "$dir/$lib" ] && { libs="$libs $dir/$lib"; break; }; done
				done ;;
			esac
			for lib in $libs; do
				case "$lib" in /System/*|@*|not|\(*|*[Ww]indows/*|*WINDOWS/*) continue ;; /usr/lib/*) [ "$(uname -s)" = Darwin ] && continue ;; esac
				[ -f "$lib" ] || continue
				grep -qxF "$lib" "$list" || { echo "$lib" >>"$list"; next="$next $lib"; }
			done
		done
		queue="$next"
	done
	local total=0 count=0 size
	while IFS= read -r lib; do size="$(wc -c <"$lib")"; total=$((total + size)); count=$((count + 1)); done <"$list"
	echo "$count libraries, $total bytes"
}

provenance() { # EXE: the package that owns it, where the host can say
	local file="$1" owner
	[ -f "$1.exe" ] && file="$1.exe"
	if have pacman && owner="$(pacman -Qo "$file" 2>/dev/null)"; then echo "pacman: ${owner#* is owned by }"
	elif have dpkg && owner="$(dpkg -S "$file" 2>/dev/null)"; then echo "dpkg: ${owner%%:*}"
	elif have cygcheck && owner="$(cygcheck -f "$(cygpath -u "$file")" 2>/dev/null)"; then echo "cygwin: $owner"
	elif have brew && owner="$(readlink -f "$1" 2>/dev/null)" && [ "${owner#*/Cellar/}" != "$owner" ]; then echo "homebrew: ${owner#*/Cellar/}" | cut -d/ -f1-2
	else echo "path: $1"; fi
}

version_of() { # the first line, read from a file: a pipe closed early can hang QEMU on Windows
	local flag=--version file="$W/version.txt"
	case "$1" in xorriso | mkisofs | genisoimage | qemu-system-*) flag=-version ;; mformat | mdir) flag=-V ;; esac
	timed 60 "$1" "$flag" >"$file" 2>&1
	head -1 "$file"
}

# Fixture tree: the synthetic fork, with a fixed stand-in for reactos.cab, every time set to the epoch.
TREE="$W/tree"
cp -R "$FIXTURE" "$TREE"
printf 'MSCF stand-in for the cabinet\n' >"$TREE/i386/reactos.cab"
py fixtimes "$TREE" "$EPOCH"

rec host "$HOST" info "source=$SOURCE uname=$(uname -srm) bash=$BASH_VERSION python=${PY:-none} cygpath=$(have cygpath && echo yes || echo no) python-af-unix=$("$PY" -c 'import socket; print(hasattr(socket, "AF_UNIX"))' 2>&1 | tr -d '\r')"

if want inventory; then
	for name in xorriso mkisofs genisoimage gcab cabextract mformat mmd mcopy mdir mtype zstd qemu-system-i386 qemu-img; do
		if ! have "$name"; then rec inventory "$name" missing "not on PATH"; continue; fi
		exe="$(command -v "$name")"
		rec inventory "$name" present "path=$exe version=[$(version_of "$name")] size=$(wc -c <"$exe") sha256=$(sha "$exe") closure=[$(closure "$exe")] from=[$(provenance "$exe")]"
	done
fi

writer_kind() { # PATH
	local text
	text="$("$1" -version 2>&1 | head -1)"
	case "$text" in *xorriso*) echo xorriso ;; mkisofs\ 3.*) echo cdrtools ;; *) echo cdrkit ;; esac
}

wcmd() { # KIND PATH OUT SORT LIST: the engine's writer_command (isowrite.py)
	local kind="$1" path="$2" out="$3" sort_file="$4" list="$5"
	WCMD=("$path")
	[ "$kind" = xorriso ] && WCMD+=(-as mkisofs)
	WCMD+=(-quiet -o "$out" -iso-level 4 -publisher "$PUBLISHER" -preparer "$PUBLISHER" -volid Afterglow -volset Afterglow)
	if [ "$kind" = cdrtools ]; then WCMD+=(-eltorito-platform x86 -eltorito-boot loader/isoboot.bin)
	else WCMD+=(-b loader/isoboot.bin -c boot.catalog); fi
	WCMD+=(-no-emul-boot -boot-load-size 4 -hide boot.catalog)
	[ -n "$sort_file" ] && [ "$kind" != xorriso ] && WCMD+=(-sort "$sort_file")
	[ "$kind" = cdrtools ] && WCMD+=(-duplicates-once)
	[ -n "${SYSID:-}" ] && WCMD+=(-sysid "$SYSID")
	WCMD+=(-no-cache-inodes -graft-points -path-list "$list")
}

disc_reads() { # LABEL ISO: the engine's xorriso reads (isoread.py, probe.py), the paths spelled each way
	local label="$1" iso="$2" tree="$W/extract-$1" style
	if have xorriso; then
		for style in $STYLES; do
			run "extract-$label-$style" xorriso -osirrox on -indev "$(spell "$iso" "$style")" -extract / "$(spell "$W/extract-$style-$label" "$style")"
			rec iso-read "$label/$style" "extract rc=$RC" "files=$(find "$W/extract-$style-$label" -type f 2>/dev/null | wc -l | tr -d ' ')$([ "$RC" = 0 ] || tail_of "extract-$label-$style" 200)"
		done
		run "extract-$label" xorriso -osirrox on -indev "$iso" -extract / "$tree"
		[ -d "$tree" ] && (cd "$tree" && find . -type f | LC_ALL=C sort | while read -r f; do echo "$(sha "$f")  $f"; done) >"$OUT/files/tree-$label.sha256"
		run "pvd-$label" xorriso -indev "$iso" -pvd_info -report_el_torito plain -find / -type f
		rec iso-read "$label" "pvd rc=$RC" "volume=$(grep -m1 'Volume Id' "$OUT/logs/pvd-$label.out") boot=$(grep -c -i 'El Torito' "$OUT/logs/pvd-$label.out") $(grep -m1 -i 'boot img' "$OUT/logs/pvd-$label.out")"
	fi
}

if want iso; then
	WRITERS=()
	for name in mkisofs genisoimage; do
		have "$name" && WRITERS+=("$name:$(command -v "$name")")
	done
	have xorriso && WRITERS+=("xorriso-as-mkisofs:$(command -v xorriso)")
	[ -n "${SURVEY_CDRTOOLS:-}" ] && WRITERS+=("cdrtools-built:$SURVEY_CDRTOOLS")
	seen=""
	for entry in "${WRITERS[@]+"${WRITERS[@]}"}"; do
		label="${entry%%:*}"
		path="${entry#*:}"
		kind="$(writer_kind "$path")"
		case "$seen" in *"|$kind:$(sha "$path")|"*) rec iso "$label" skipped "same binary as an earlier writer"; continue ;; esac
		seen="$seen|$kind:$(sha "$path")|"
		rec iso "$label" kind "$kind version=[$(version_of "$path")]"
		fake=("$path")
		[ "$kind" = xorriso ] && fake+=(-as mkisofs)
		fake+=(-quiet -iso-level 4 -publisher "$PUBLISHER" -preparer "$PUBLISHER" -volid Afterglow -volset Afterglow)
		if [ "$kind" = cdrtools ]; then fake+=(-eltorito-platform x86 -eltorito-boot loader/isoboot.bin -eltorito-catalog boot.catalog -duplicates-once)
		else fake+=(-b loader/isoboot.bin -c boot.catalog); fi
		fake+=(-no-emul-boot -boot-load-size 4 -hide boot.catalog -no-cache-inodes -o "$(sp "$path" "$W/fake-$label.iso")" "$(sp "$path" "$TREE")")
		run "fakedisc-$label" "${fake[@]}"
		rec iso-fakedisc "$label" "rc=$RC" "$( [ "$RC" = 0 ] && echo "sha256=$(sha "$W/fake-$label.iso") normalised=$(py normalise "$W/fake-$label.iso" "$W/fake-$label.norm" "$EPOCH")" || tail_of "fakedisc-$label")"
		[ "$RC" = 0 ] && disc_reads "$label" "$W/fake-$label.iso"
		for style in $STYLES; do
			spelled="$(spell "$TREE" "$style")"
			lists="$W/lists-$label-$style"
			mkdir -p "$lists"
			py lists "$TREE" "$spelled" "$lists"
			rcs=(0 0 0)
			for round in 1 2; do
				wcmd "$kind" "$path" "$(sp "$path" "$W/iso-$label-$style-$round.iso")" "$(sp "$path" "$lists/bootfiles.sort")" "$(sp "$path" "$lists/files.list")"
				run "isowrite-$label-$style-$round" "${WCMD[@]}"
				rcs[round]=$RC
			done
			if [ "${rcs[1]}" != 0 ]; then rec iso-sort "$label/$style" "failed rc=${rcs[1]}" "tree spelled $spelled: $(tail_of "isowrite-$label-$style-1")"; continue; fi
			one="$W/iso-$label-$style-1.iso"
			same="no"
			norm="$(py normalise "$one" "$W/n-$label-$style.iso" "$EPOCH")"
			[ "${rcs[2]}" = 0 ] && [ "$norm" = "$(py normalise "$W/iso-$label-$style-2.iso" "$W/n2-$label-$style.iso" "$EPOCH")" ] && same="yes"
			lba "$one" "$OUT/files/lba-$label-$style.txt"
			check="$(py sortcheck "$OUT/files/lba-$label-$style.txt" "$TREE")"
			rec iso-sort "$label/$style" "written" "tree spelled $spelled; two writes identical after the engine's date fix=$same; sha256=$(sha "$one"); normalised=$norm; sort check=$check"
		done
		# the same with the system identifier Linux's writer gives, to see whether it is the only byte that differs by host
		if [ "$kind" != xorriso ]; then
			SYSID=LINUX wcmd "$kind" "$path" "$(sp "$path" "$W/iso-$label-sysid.iso")" "$(sp "$path" "$W/lists-$label-mixed/bootfiles.sort")" "$(sp "$path" "$W/lists-$label-mixed/files.list")"
			run "sysid-$label" "${WCMD[@]}"
			rec iso-sysid "$label" "rc=$RC" "-sysid LINUX normalised=$(py normalise "$W/iso-$label-sysid.iso" "$W/n-$label-sysid.iso" "$EPOCH")"
		fi
		# the same without -sort, to show the sort check can fail
		wcmd "$kind" "$path" "$(sp "$path" "$W/iso-$label-nosort.iso")" "" "$(sp "$path" "$W/lists-$label-mixed/files.list")"
		run "nosort-$label" "${WCMD[@]}"
		if [ "$RC" = 0 ]; then
			lba "$W/iso-$label-nosort.iso" "$OUT/files/lba-$label-nosort.txt"
			rec iso-sort "$label/no-sort-file" "written" "baseline sort check=$(py sortcheck "$OUT/files/lba-$label-nosort.txt" "$TREE")"
		fi
	done
fi

if want cab; then
	CAB="$W/cabsrc"
	mkdir -p "$CAB"; printf 'hello\n' >"$CAB/hello.txt"; printf 'world\n' >"$CAB/world.txt"
	py fixtimes "$CAB" "$EPOCH"
	if have gcab; then
		in_dir "$CAB" gcab-engine gcab -c -z "$(sp gcab "$W/remix.cab")" -- hello.txt world.txt
		rec cab-write gcab "engine form rc=$RC" "$( [ "$RC" = 0 ] && echo "bytes=$(wc -c <"$W/remix.cab") sha256=$(sha "$W/remix.cab")" || tail_of gcab-engine)"
		run gcab-fakedisc gcab -c -z -n "$(sp gcab "$W/fake.cab")" "$(sp gcab "$CAB/hello.txt")" "$(sp gcab "$CAB/world.txt")"
		rec cab-write gcab "fakedisc form rc=$RC" "$( [ "$RC" = 0 ] && echo "bytes=$(wc -c <"$W/fake.cab") sha256=$(sha "$W/fake.cab")" || tail_of gcab-fakedisc)"
		in_dir "$CAB" gcab-nodashes gcab -c -z "$(sp gcab "$W/nodashes.cab")" hello.txt world.txt
		rec cab-write gcab "engine form without -- rc=$RC" "$( [ "$RC" = 0 ] && echo "sha256=$(sha "$W/nodashes.cab")" || tail_of gcab-nodashes)"
		cp "$W/fake.cab" "$OUT/files/remix.cab" 2>/dev/null
	fi
	if have cabextract; then
		cab="$(sp cabextract "$W/fake.cab")"
		run cabextract-l cabextract -l "$cab"
		rec cab-read cabextract "-l rc=$RC" "$(grep -c '|' "$OUT/logs/cabextract-l.out") lines: $(grep -m2 'hello\|world' "$OUT/logs/cabextract-l.out")"
		run cabextract-p cabextract -q -p "$cab"
		rec cab-read cabextract "-q -p rc=$RC" "sha256=$(sha "$OUT/logs/cabextract-p.out") (expected $(printf 'hello\nworld\n' >"$W/exp.txt"; sha "$W/exp.txt"))"
		run cabextract-f cabextract -q -p -F hello.txt "$cab"
		rec cab-read cabextract "-q -p -F rc=$RC" "sha256=$(sha "$OUT/logs/cabextract-f.out") (expected $(printf 'hello\n' >"$W/exp1.txt"; sha "$W/exp1.txt"))"
		mkdir -p "$W/cabout"
		run cabextract-d cabextract -q -d "$(sp cabextract "$W/cabout")" "$cab"
		rec cab-read cabextract "-q -d DIR rc=$RC" "hello.txt sha256=$(sha "$W/cabout/hello.txt" 2>/dev/null) (expected $(sha "$W/exp1.txt"))"
	fi
fi

if want mtools && have mformat; then
	for style in $STYLES; do
		img="$W/disk-$style.img"
		dd if=/dev/null of="$img" bs=1 seek=$((65 * 1048576)) 2>/dev/null
		spec="$(spell "$img" "$style")@@1048576"
		run "mformat-$style" mformat -i "$spec" -F -T 131072 -h 1 -s 1 ::
		rec mtools "mformat/$style" "rc=$RC" "spec=$spec $(tail_of "mformat-$style" 200)"
		[ "$RC" = 0 ] || continue
		py mbr "$img"; okspec="$spec"
		run "mmd-$style" mmd -i "$spec" ::/a
		run "mmd2-$style" mmd -i "$spec" ::/a/b
		run "mcopy-in-$style" mcopy -o -i "$spec" "$(sp mcopy "$CAB/hello.txt")" ::/a/b/hello.txt; rin=$RC
		run "mdir-$style" mdir -i "$spec" -s -b ::/; rdir=$RC
		run "mtype-$style" mtype -i "$spec" ::/a/b/hello.txt; rtype=$RC
		run "mcopy-out-$style" mcopy -n -i "$spec" ::/a/b/hello.txt "$(sp mcopy "$W/out-$style.txt")"; rout=$RC
		mkdir -p "$W/rel-$style"; in_dir "$W/rel-$style" "mcopy-rel-$style" mcopy -n -i "$spec" ::/a/b/hello.txt hello.txt
		rec mtools "mcopy-relative-destination/$style" "rc=$RC" "copied=$([ -f "$W/rel-$style/hello.txt" ] && echo yes || echo no) $([ "$RC" = 0 ] || tail_of "mcopy-rel-$style" 200)"
		rec mtools "ops/$style" "mmd=ok mcopy-in rc=$rin mdir rc=$rdir mtype rc=$rtype mcopy-out(absolute destination) rc=$rout" "mdir=[$(tr -d '\r' <"$OUT/logs/mdir-$style.out" | tr '\n' ' ')] mtype sha256=$(sha "$OUT/logs/mtype-$style.out") copy-out sha256=$(sha "$W/out-$style.txt" 2>/dev/null)"
	done
fi

if want zstd && have zstd; then
	py chunk "$W/chunk.bin" $((8 * 1048576))
	zstd -19 -T1 -q -c <"$W/chunk.bin" >"$W/chunk.zst" 2>"$OUT/logs/zstd.err"
	rc=$?; zstd -d -q -c <"$W/chunk.zst" 2>>"$OUT/logs/zstd.err" | cmp -s - "$W/chunk.bin" && round="round trip ok" || round="round trip FAILED"
	rec zstd zstd "rc=$rc" "input sha256=$(sha "$W/chunk.bin") output bytes=$(wc -c <"$W/chunk.zst") sha256=$(sha "$W/chunk.zst") $round"
fi

if want qemu && have qemu-system-i386; then
	qemu="$(command -v qemu-system-i386)"
	run qemu-version qemu-system-i386 -version
	rec qemu version "rc=$RC" "$(head -1 "$OUT/logs/qemu-version.out")"
	run qemu-accel qemu-system-i386 -accel help
	rec qemu accel-help "rc=$RC" "$(tr '\n' ' ' <"$OUT/logs/qemu-accel.out")"
	if have qemu-system-x86_64; then
		run qemu-accel64 qemu-system-x86_64 -accel help
		rec qemu accel-help-x86_64 "rc=$RC" "$(tr '\n' ' ' <"$OUT/logs/qemu-accel64.out")"
	fi
	run qemu-machine qemu-system-i386 -machine help; run qemu-cpu qemu-system-i386 -cpu help
	rec qemu machine-and-cpu "rc=$RC" "pc: $(grep -m1 '^pc ' "$OUT/logs/qemu-machine.out"); pentium3 lines: $(grep -c pentium3 "$OUT/logs/qemu-cpu.out")"
	case "$(uname -s)" in Darwin) fast=hvf ;; Linux) fast=kvm ;; *) fast=whpx ;; esac
	for variant in unix:tcg tcp:tcg chardev:tcg "unix:$fast" "x86_64:$fast"; do
		kind="${variant%%:*}"
		accel="${variant#*:}"
		folder="$(mixed "$(py tempdir)")"
		winqemu="$(mixed "$qemu")"
		if [ "$kind" = x86_64 ]; then have qemu-system-x86_64 || continue; winqemu="$(mixed "$(command -v qemu-system-x86_64)")"; kind=unix; fi
		[ -f "$winqemu.exe" ] && winqemu="$winqemu.exe"
		if [ "$kind" != tcp ] && ! "$PY" -c 'import socket,sys; sys.exit(0 if hasattr(socket, "AF_UNIX") else 1)' 2>/dev/null && have pwsh; then
			result="$(pwsh -NoProfile -File "$(mixed "$REPO/scripts/tool-survey-monitor.ps1")" "$winqemu" "$folder" "$kind" "$accel" 2>"$OUT/logs/monitor-${variant/:/-}.err" | tr -d '\r')"
		else result="$(py monitor "$winqemu" "$folder" "$kind" "$accel" 2>"$OUT/logs/monitor-${variant/:/-}.err")"; fi
		printf '%s\n' "$result" >"$OUT/files/monitor-${variant/:/-}.json"
		rec qemu-monitor "$variant" "result" "$(printf '%s' "$result" | "$PY" -c 'import json,sys; d=json.load(sys.stdin); d.pop("argv",None); print(d)' 2>&1)"
	done
fi

if want path; then
	deep="$W"
	for part in work-folder-aaaaaaaaaaaaaaaaaaaa work-folder-bbbbbbbbbbbbbbbbbbbb work-folder-cccccccccccccccccccc work-folder-dddddddddddddddddddd; do deep="$deep/$part"; done
	mkdir -p "$deep/tree/$(dirname "$LONG")" "$deep/tree/loader"
	cp "$TREE/loader/isoboot.bin" "$deep/tree/loader/"
	printf 'long\n' >"$deep/tree/$LONG"
	rec path-length deep "prefix=$((${#deep} + 1)) characters" "stage path of the longest file: $((${#deep} + 6 + ${#LONG})) characters (Windows MAX_PATH is 260)"
	for entry in "${WRITERS[@]+"${WRITERS[@]}"}"; do
		label="${entry%%:*}"
		path="${entry#*:}"
		kind="$(writer_kind "$path")"
		[ "$kind" = xorriso ] && continue
		printf 'loader/isoboot.bin=%s\n%s=%s\n' "$deep/tree/loader/isoboot.bin" "$LONG" "$deep/tree/$LONG" >"$W/deep-$label.list"
		wcmd "$kind" "$path" "$(sp "$path" "$W/deep-$label.iso")" "" "$(sp "$path" "$W/deep-$label.list")"
		run "deep-write-$label" "${WCMD[@]}"
		rec path-iso "$label" "write rc=$RC" "$(tail_of "deep-write-$label" 250)"
		if [ "$RC" = 0 ] && have xorriso; then
			run "deep-extract-$label" xorriso -osirrox on -indev "$(sp xorriso "$W/deep-$label.iso")" -extract / "$(sp xorriso "$deep/out-$label")"
			rec path-iso "$label" "xorriso extract rc=$RC" "long file present=$([ -f "$deep/out-$label/$LONG" ] && echo yes || echo no) $(tail_of "deep-extract-$label" 200)"
		fi
	done
	if have gcab && have cabextract; then
		in_dir "$deep/tree/$(dirname "$LONG")" deep-gcab gcab -c -z "$(sp gcab "$deep/deep.cab")" -- "$(basename "$LONG")"
		rec path-cab gcab "rc=$RC" "$(tail_of deep-gcab 200)"
		run deep-cabextract cabextract -q -p "$(sp cabextract "$deep/deep.cab")"
		rec path-cab cabextract "rc=$RC" "$(head -c 20 "$OUT/logs/deep-cabextract.out")"
	fi
	if have mcopy && [ -n "${okspec:-}" ]; then
		mkdir -p "$deep/mcopy"
		in_dir "$deep/mcopy" deep-mcopy mcopy -n -i "$okspec" ::/a/b/hello.txt hello.txt
		rec path-mtools mcopy "rc=$RC" "copied=$([ -f "$deep/mcopy/hello.txt" ] && echo yes || echo no) $(tail_of deep-mcopy 200)"
	fi
fi

cp "$W"/n-*.iso "$OUT/files/" 2>/dev/null
echo "survey written to $OUT/probes.tsv" >&2
