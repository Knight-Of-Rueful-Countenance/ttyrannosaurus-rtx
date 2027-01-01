#!/bin/sh
# Builds the Linux image for the web version. Run it on Linux, or in WSL: sh web/linux/build.sh
# Leaves target/web-cache/linux.bin, which web/build.mjs picks up. The first time takes a while.
# With --source it also collects the source code of everything inside, which has to be offered with the image.
set -e
V=2025.02.21
SUM=858c945fd98894e68c0ee92ed70fe3f083eff32776da25c42605394993ac0a07
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
DIR=${TRTX_LINUX_DIR:-$HOME/trtx-linux}
# Buildroot refuses folders with spaces in them, which WSL gets from Windows.
export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
# The kernel tells everybody who built it, and where.
export KBUILD_BUILD_USER=rex KBUILD_BUILD_HOST=cretaceous

mkdir -p "$DIR" && cd "$DIR"
[ -f "buildroot-$V.tar.xz" ] || curl -fLO "https://buildroot.org/downloads/buildroot-$V.tar.xz"
echo "$SUM  buildroot-$V.tar.xz" | sha256sum -c --quiet
[ -d "buildroot-$V" ] || tar xf "buildroot-$V.tar.xz"
# Buildroot insists on these. Where they are missing, Ubuntu's packages can be unpacked here, which needs no password.
export PATH="$PATH:$DIR/tools/usr/bin:$DIR/tools/bin"
for t in unzip cpio; do
	command -v $t > /dev/null || { apt-get download $t && dpkg -x ${t}_*.deb tools; }
done
# A copy, because files on a Windows disk have no permissions to speak of.
rm -rf external && cp -r "$HERE" external && chmod +x external/post-build.sh
mk() { nice make -C "buildroot-$V" O="$DIR/output" BR2_EXTERNAL="$DIR/external" BR2_DL_DIR="$DIR/dl" BR2_JLEVEL="${JOBS:-8}" "$@"; }

mk trtx_defconfig
if [ "$1" = --source ]; then
	mk legal-info
	OUT="$ROOT/target/trtx-web-linux-source.tar"
	mkdir -p "$ROOT/target"
	# The settings mention the folder this was built in, and so whose computer it was.
	grep -rlI --exclude-dir=sources --exclude-dir=host-sources "$DIR" output/legal-info | xargs -r sed -i "s#$DIR#/build#g"
	# The compiler and other tools are left out: they are not in the image, and Buildroot fetches them itself.
	tar cf "$OUT" --owner=0 --group=0 --numeric-owner --exclude=host-sources --transform 's#^output/##' \
		output/legal-info external "buildroot-$V.tar.xz"
	ls -lh "$OUT"
	mkdir -p "$ROOT/target/web-cache"
	(cd output/legal-info/licenses && find . -type f | LC_ALL=C sort | while read -r f; do
		printf '\n---- %s\n\n' "${f#./}"; cat "$f"
	done) > "$ROOT/target/web-cache/linux-licenses.txt"
	exit
fi
# Buildroot does not notice changes in these by itself.
[ ! -d output/target ] || cmp -s external/linux.config output/last.config || mk linux-dirclean
[ ! -d output/target ] || cmp -s external/busybox.config output/last-busybox.config || mk busybox-dirclean
[ ! -d output/target ] || diff -rq external/patches output/last-patches > /dev/null 2>&1 || mk ascii-invaders-dirclean
mk
cp external/linux.config output/last.config
rm -rf output/last-patches && cp -r external/patches output/last-patches
cp external/busybox.config output/last-busybox.config
mkdir -p "$ROOT/target/web-cache"
cp output/images/bzImage "$ROOT/target/web-cache/linux.bin"
# What a new home folder looks like. The page hands it out, because that is quicker than having Linux copy it.
tar -C output/target/root --format=ustar --sort=name --owner=0 --group=0 --numeric-owner --mtime='2024-01-03 18:39Z' -cf "$ROOT/target/web-cache/home.tar" .
ls -l "$ROOT/target/web-cache/linux.bin"
