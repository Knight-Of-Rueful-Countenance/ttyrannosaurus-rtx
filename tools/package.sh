#!/usr/bin/env bash
# Builds the Linux archive that goes on GitHub Releases and itch.io, then checks it.
#   bash tools/package.sh
# Needs a C compiler, pkg-config, python3 and the ALSA headers (libasound2-dev or alsa-lib-devel).
# The program needs a glibc at least as new as this machine's, so releases are built on an old Ubuntu.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
triple=x86_64-unknown-linux-gnu
build=${CARGO_TARGET_DIR:-$root/target}/dist
mkdir -p "$build"
fail() { echo "$*" >&2; exit 1; }

cargo metadata --format-version 1 --locked --filter-platform $triple > "$build/metadata.json"
version=$(python3 -c 'import json,sys; print(next(p["version"] for p in json.load(open(sys.argv[1]))["packages"] if p["name"]=="ttyrannosaurus-rtx"))' "$build/metadata.json")
if [ "${GITHUB_REF_TYPE:-}" = tag ] && [ "$GITHUB_REF_NAME" != "v$version" ]; then
    fail "tag $GITHUB_REF_NAME does not match version $version in Cargo.toml"
fi

# The remaps keep the builder's home folder out of the program.
RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$root=trtx" \
    cargo build --release --locked --target $triple --target-dir "$build"
exe=$build/$triple/release/trtx
if grep -aqF "$HOME/" "$exe"; then fail 'the program contains your home folder path'; fi

name=ttyrannosaurus-rtx-$version-linux-x64
stage=$build/$name
rm -rf "$stage" "$stage.tar.gz" "$stage-check"
mkdir "$stage" "$stage-check"
install -m 755 "$exe" "$stage/trtx"
install -m 644 LICENSE "$stage/LICENSE.txt"
install -m 644 release/README-linux.txt "$stage/README.txt"

# Licence texts of everything linked in, each distinct text once.
python3 - "$build/metadata.json" "$stage/THIRD-PARTY-LICENSES.txt" <<'PY'
import json, pathlib, re, sys
meta = json.load(open(sys.argv[1]))
ids = {n["id"] for n in meta["resolve"]["nodes"]}
lines = ["Rust standard library (MIT OR Apache-2.0)",
         "DejaVu Sans Mono Bold (Bitstream Vera licence) https://dejavu-fonts.github.io/",
         "Noto Emoji Bold (OFL-1.1) https://github.com/googlefonts/noto-emoji",
         "Comic Neue Bold (OFL-1.1) https://github.com/crozynski/comicneue"]
texts = {}
def add(path, who):
    text = path.read_text("utf-8", "replace").replace("\r\n", "\n").strip()
    texts.setdefault(text, []).append(who)
add(pathlib.Path("assets/fonts/DejaVu-LICENSE.txt"), "DejaVu Sans Mono Bold")
add(pathlib.Path("assets/fonts/NotoEmoji-LICENSE.txt"), "Noto Emoji Bold")
add(pathlib.Path("assets/fonts/ComicNeue-LICENSE.txt"), "Comic Neue Bold")
for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
    if p["id"] not in ids or p["name"] == "ttyrannosaurus-rtx":
        continue
    who = f'{p["name"]} {p["version"]}'
    lines.append(f'{who} ({p["license"]}) {p["repository"] or ""}'.strip())
    for f in sorted(pathlib.Path(p["manifest_path"]).parent.iterdir()):
        if f.is_file() and re.match(r"(LICEN[SC]E|COPYING|NOTICE|UNLICENSE)", f.name, re.I):
            add(f, who)
everything = "\n".join(texts)
for need in ("Apache License", "Permission is hereby granted, free of charge", "SIL OPEN FONT LICENSE", "Bitstream"):
    if need not in everything:
        sys.exit(f"licence text missing: {need}")
rule = "=" * 78
out = ["TTYrannosaurus RTX is built from these projects. Where a project offers a choice of",
       "licences and ships no licence file, it is used under Apache-2.0. All texts follow.", ""] + lines
for text, who in texts.items():
    out += ["", rule, ", ".join(who), rule, text]
pathlib.Path(sys.argv[2]).write_text("\n".join(out) + "\n", "utf-8")
PY

tar -C "$build" --owner=0 --group=0 -czf "$stage.tar.gz" "$name"

# Unpack it and run what is really inside.
tar -C "$stage-check" -xzf "$stage.tar.gz"
diff -r "$stage" "$stage-check/$name"
help=$("$stage-check/$name/trtx" --help)
[[ $help == *'every character is a 3D object'* ]] || fail 'the packed program does not run'

echo "newest glibc symbol needed: $(grep -aoE 'GLIBC_2\.[0-9]+' "$exe" | sort -Vu | tail -1)"
echo "$stage.tar.gz  ($(du -h "$stage.tar.gz" | cut -f1))"
sha256sum "$stage.tar.gz"
