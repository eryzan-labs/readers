#!/usr/bin/env bash
# Package the commands built for one target into a release archive.
#
#   package.sh <version> <target> <pdfium-dir> <out-dir>
#
# <pdfium-dir> is an extracted pdfium-binaries archive for the same target.
# The archive holds elweb, eloffice and elpdf, the PDFium library next to them
# (where elpdf looks first) and the licences of both. Prints the archive path.
set -euo pipefail

version=$1
target=$2
pdfium=$3
out=$4

case "$target" in
  *windows*) exe=.exe; lib=bin/pdfium.dll ;;
  *apple*)   exe="";   lib=lib/libpdfium.dylib ;;
  *)         exe="";   lib=lib/libpdfium.so ;;
esac

name="readers-$version-$target"
stage="$out/$name"
rm -rf "$stage"
mkdir -p "$stage/pdfium-licenses"

for cmd in elweb eloffice elpdf; do
  cp "target/$target/release/$cmd$exe" "$stage/"
done
cp "$pdfium/$lib" "$stage/"
cp LICENSE-MIT LICENSE-APACHE "$stage/"
cp "$pdfium/LICENSE" "$stage/pdfium-licenses/pdfium-binaries.txt"
cp "$pdfium"/licenses/* "$stage/pdfium-licenses/"

cat > "$stage/README.txt" <<EOF
Eryzan Labs readers $version ($target)

  elweb     clean main text from web pages
  eloffice  Word, Excel and PowerPoint files
  elpdf     PDF files

Run any of them with --help to see the options, for example:

  elpdf report.pdf > report.md

elpdf uses the PDFium library in this folder; keep the two together.
PDFium is distributed under its own licences, in pdfium-licenses/.

https://github.com/eryzan-labs/readers
EOF

cd "$out"
if [[ "$target" == *windows* ]]; then
  archive="$name.zip"
  rm -f "$archive"
  7z a -tzip -bso0 "$archive" "$name" >&2
else
  archive="$name.tar.gz"
  # Record a neutral owner instead of the account that built the archive, and
  # leave out macOS file metadata.
  if tar --version 2>/dev/null | grep -q GNU; then
    tar --owner=0 --group=0 --numeric-owner -czf "$archive" "$name"
  else
    COPYFILE_DISABLE=1 tar --uid 0 --gid 0 --uname root --gname root \
      --no-xattrs --no-mac-metadata -czf "$archive" "$name"
  fi
fi
rm -rf "$name"
echo "$out/$archive"
