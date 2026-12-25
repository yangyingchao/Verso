#!/usr/bin/env bash
# Builds a Verso release in target/package/<version>/: one archive per
# component, latest.json (the manifest), verso-<version>.zip (the first
# install) and verso-<version>.kpkg (the KPM package). Sign it afterwards
# with scripts/sign-release.sh.
#
#   scripts/package.sh                   package the version in Cargo.toml
#   scripts/package.sh --allow-dirty     package uncommitted changes, for testing
#   scripts/package.sh --notes FILE      release notes from FILE instead of
#                                        dist/release-notes/<version>.txt
#   scripts/package.sh --no-build        reuse the Kindle builds already in
#                                        target/ (scripts/test-package.sh)
#   scripts/package.sh --out DIR         write the release to DIR
#
# VERSO_RELEASED=YYYY-MM-DD sets the release date (default: today, UTC), for
# rebuilding an earlier release byte for byte.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
die() {
    echo "package.sh: $*" >&2
    exit 1
}

ALLOW_DIRTY=0
BUILD=1
NOTES=""
OUT=""
while [ $# -gt 0 ]; do
    case "$1" in
    --allow-dirty) ALLOW_DIRTY=1; shift ;;
    --no-build) BUILD=0; shift ;;
    --notes) NOTES="$2"; shift 2 ;;
    --out) OUT="$2"; shift 2 ;;
    *) echo "usage: $0 [--allow-dirty] [--no-build] [--notes FILE] [--out DIR]" >&2; exit 2 ;;
    esac
done

VERSION="$(cargo pkgid -p verso | sed 's/.*[#@]//')"
OUT="${OUT:-target/package/$VERSION}"
# OUT is deleted below: never the checkout, target/, or the staged files.
out_abs="$(realpath -m "$OUT")"
case "$ROOT/target/package/stage/" in
"$out_abs"/*) die "refusing to replace $OUT: it holds the checkout or the staged files" ;;
esac
if [ -z "$NOTES" ]; then
    NOTES="dist/release-notes/$VERSION.txt"
    mkdir -p "${NOTES%/*}"
    python3 - "$VERSION" > "$NOTES" <<'PY'
import os
import re
import sys

version = sys.argv[1]
names = (f"v{version}", version)
link = re.compile(r"^\[[^\]]+\]:")


def is_head(line, name):
    if not line.startswith("## "):
        return False
    rest = line[3:].strip()
    if rest.startswith("["):
        return rest.startswith(f"[{name}]")
    return rest == name or rest.startswith(name + " -")


body = []
if os.path.exists("CHANGELOG.md"):
    with open("CHANGELOG.md", encoding="utf-8") as handle:
        lines = handle.read().splitlines()
    start = None
    for index, line in enumerate(lines):
        if any(is_head(line, name) for name in names):
            start = index + 1
            break
    if start is not None:
        for line in lines[start:]:
            if line.startswith("## ") or link.match(line):
                break
            if line.startswith("### "):
                line = "## " + line[4:]
            body.append(line)
        while body and not body[0].strip():
            body.pop(0)
        while body and not body[-1].strip():
            body.pop()
if body and any(line.startswith("- ") for line in body):
    print("\n".join(body))
PY
    if ! grep -q '^- ' "$NOTES"; then
        echo "whatever" > "$NOTES"
    fi
fi
[ -f "$NOTES" ] || die "write the release notes for $VERSION in $NOTES first"
RELEASED="${VERSO_RELEASED:-$(date -u +%F)}"

if [ "$BUILD" = 1 ]; then
    echo "==> building"
    cargo kindle-build --locked
    scripts/build-ssh.sh
    scripts/build-wordforms.sh
fi
# The packaging tool runs on this computer. Dev profile already compiles its
# compression/hashing deps at -O2 (Cargo.toml) without paying release LTO.
cargo build --locked --quiet -p verso-update --bin verso-release
scripts/stage.sh

echo "==> packaging Verso $VERSION ($RELEASED) in $OUT"
rm -rf "$OUT"
target/debug/verso-release pack --components dist/components.json --stage target/package/stage \
    --out "$OUT" --version "$VERSION" --released "$RELEASED" --notes "$NOTES" --kpm dist/kindle/kpm
ls -l "$OUT"
echo "==> next: scripts/sign-release.sh, then publish"
