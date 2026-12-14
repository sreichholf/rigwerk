#!/usr/bin/env bash
# Packages a release binary as the Linux archive and an AppImage in
# <out-dir>: rigwerk-<version>-linux-x86_64.tar.gz and
# rigwerk-<version>-linux-x86_64.AppImage.
#
# The AppImage bundles no libraries.  PipeWire, ALSA and GL load their own
# modules from the system, so it needs what the archive needs.  It is the
# pinned static type-2 runtime with a zstd squashfs appended, which is what
# appimagetool writes, without its download of a runtime it does not pin.
# The runtime mounts through the host's fusermount3; without FUSE,
# APPIMAGE_EXTRACT_AND_RUN=1 runs it from a temporary copy.
#
# Needs mksquashfs (squashfs-tools) and curl.
set -euo pipefail

RUNTIME_TAG=20251108
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/$RUNTIME_TAG/runtime-x86_64
APP_ID=io.github.sreichholf.RigWerk

if [[ $# -ne 3 ]]; then
  echo "usage: $0 <rigwerk-binary> <version> <out-dir>" >&2
  exit 2
fi
binary=$1
version=$2
out=$3
root=$(cd "$(dirname "$0")/.." && pwd)
linux=$root/packaging/linux

for tool in mksquashfs curl; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "error: $tool is required" >&2
    exit 1
  fi
done

mkdir -p "$out"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# share/ as installed under a prefix, for the archive and the AppImage.
# AppStream wants the release in the metainfo; the version lives in
# Cargo.toml, so it is added here.
share() {
  local dest=$1
  install -Dm644 "$linux/$APP_ID.desktop" "$dest/applications/$APP_ID.desktop"
  install -Dm644 "$linux/$APP_ID.png" "$dest/icons/hicolor/256x256/apps/$APP_ID.png"
  install -Dm644 "$root/assets/rigwerk-pedal.svg" \
    "$dest/icons/hicolor/scalable/apps/$APP_ID.svg"
  mkdir -p "$dest/metainfo"
  sed "s|</component>|  <releases>\n    <release version=\"$version\" date=\"$(date -u +%F)\"/>\n  </releases>\n</component>|" \
    "$linux/$APP_ID.metainfo.xml" >"$dest/metainfo/$APP_ID.metainfo.xml"
}

name=rigwerk-$version-linux-x86_64
dir=$work/$name
install -Dm755 "$binary" "$dir/rigwerk"
install -m755 "$linux/install.sh" "$dir/install.sh"
cp "$root/LICENSE" "$root/README.md" "$dir/"
share "$dir/share"
tar -C "$work" -czf "$out/$name.tar.gz" "$name"

appdir=$work/AppDir
install -Dm755 "$binary" "$appdir/usr/bin/rigwerk"
share "$appdir/usr/share"
cp "$appdir/usr/share/applications/$APP_ID.desktop" "$appdir/"
echo "X-AppImage-Version=$version" >>"$appdir/$APP_ID.desktop"
cp "$linux/$APP_ID.png" "$appdir/"
ln -s "$APP_ID.png" "$appdir/.DirIcon"
ln -s usr/bin/rigwerk "$appdir/AppRun"

curl -fsSL -o "$work/runtime" "$RUNTIME_URL"
echo "$RUNTIME_SHA256  $work/runtime" | sha256sum -c --quiet -
mksquashfs "$appdir" "$work/rigwerk.squashfs" -root-owned -noappend -comp zstd -no-progress
appimage=$out/$name.AppImage
cat "$work/runtime" "$work/rigwerk.squashfs" >"$appimage"
chmod 755 "$appimage"
