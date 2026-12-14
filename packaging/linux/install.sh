#!/bin/sh
# Installs RigWerk from this archive under a prefix (default ~/.local), with
# its launcher entry and icon.  --uninstall removes the same files.
#
# Exec= gets the absolute path: ~/.local/bin is not on every desktop's PATH.
set -eu

APP_ID=io.github.sreichholf.RigWerk
here=$(cd "$(dirname "$0")" && pwd)

uninstall=0
if [ "${1:-}" = --uninstall ]; then
  uninstall=1
  shift
fi
prefix=${1:-$HOME/.local}
case $prefix in
  /*) ;;
  *) prefix=$(pwd)/$prefix ;;
esac

files="bin/rigwerk
share/applications/$APP_ID.desktop
share/icons/hicolor/256x256/apps/$APP_ID.png
share/icons/hicolor/scalable/apps/$APP_ID.svg
share/metainfo/$APP_ID.metainfo.xml"

if [ "$uninstall" = 1 ]; then
  for file in $files; do
    rm -f "$prefix/$file"
  done
  echo "RigWerk removed from $prefix"
else
  install -Dm755 "$here/rigwerk" "$prefix/bin/rigwerk"
  for file in $files; do
    case $file in
      bin/*) ;;
      *.desktop)
        mkdir -p "$(dirname "$prefix/$file")"
        sed "s|^Exec=rigwerk$|Exec=$prefix/bin/rigwerk|" "$here/$file" >"$prefix/$file"
        ;;
      *) install -Dm644 "$here/$file" "$prefix/$file" ;;
    esac
  done
  echo "RigWerk installed to $prefix"
fi
