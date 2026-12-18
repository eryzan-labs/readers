#!/usr/bin/env bash
# Build the macOS downloads of a release on a Mac and attach them to the release.
# GitHub's macOS runners are not available to this repository, so the release
# workflow builds Linux and Windows only.
#
#   .github/scripts/release-mac.sh <tag> [--upload]
#
# Without --upload the archives are only built and checked, and their folder is
# printed. With --upload they are attached to the GitHub release, and
# SHA256SUMS.txt is rebuilt from every download on it. Run from the repository
# root, after the release workflow has finished.
set -euo pipefail

tag=${1:?usage: release-mac.sh <tag> [--upload]}
upload=${2:-}
version=${tag#v}
repo=eryzan-labs/readers
root=$(pwd)
scripts="$root/.github/scripts"

[[ "$(uname -s)" == Darwin ]] || { echo "release-mac.sh runs on macOS only" >&2; exit 1; }
[[ -f "$scripts/package.sh" ]] || { echo "run this from the repository root" >&2; exit 1; }

# Same PDFium as the release workflow.
pdfium=$(sed -n 's/^  PDFIUM: *//p' .github/workflows/release.yml)
[[ -n "$pdfium" ]] || { echo "PDFium version not found in release.yml" >&2; exit 1; }

work=$(mktemp -d)
src="$work/src"
out="$work/dist"
cleanup() {
  git -C "$root" worktree remove --force "$src" 2>/dev/null || true
  [[ -n "$upload" ]] && rm -rf "$work"
  return 0
}
trap cleanup EXIT

echo "Building $tag with PDFium $pdfium in $work"
git -C "$root" fetch -q --tags origin
git -C "$root" worktree add -q --detach "$src" "$tag"
mkdir -p "$out"

# Leave no local paths in the programs: Rust records source paths for error
# messages.
export RUSTFLAGS="--remap-path-prefix=$HOME/.cargo=/cargo --remap-path-prefix=$src=/build --remap-path-prefix=$HOME=/home"

for pair in aarch64-apple-darwin:mac-arm64 x86_64-apple-darwin:mac-x64; do
  target=${pair%%:*}
  lib=${pair#*:}
  rustup target add "$target" >/dev/null 2>&1
  (cd "$src" && cargo build --release --locked --target "$target" -p elweb -p eloffice -p elpdf)

  for cmd in elweb eloffice elpdf; do
    if strings -a "$src/target/$target/release/$cmd" | grep -q -e "$HOME" -e "$USER"; then
      echo "$cmd for $target still holds a local path" >&2
      exit 1
    fi
  done

  mkdir -p "$work/pdfium-$lib"
  (cd "$work/pdfium-$lib" &&
    curl -sSfL "https://github.com/bblanchon/pdfium-binaries/releases/download/$pdfium/pdfium-$lib.tgz" | tar -xz)

  archive=$(cd "$src" && "$scripts/package.sh" "$version" "$target" "$work/pdfium-$lib" "$out")
  if [[ "$target" == x86_64-* ]] && ! arch -x86_64 /usr/bin/true 2>/dev/null; then
    echo "Rosetta is not installed, so $target is not run" >&2
  else
    env -u ELPDF_PDFIUM "$scripts/smoke.sh" "$archive"
  fi
done

if [[ "$upload" != --upload ]]; then
  echo "Built and checked; not uploaded. Archives: $out"
  exit 0
fi

gh release upload "$tag" "$out"/readers-*.tar.gz --repo "$repo" --clobber
mkdir "$work/all"
(cd "$work/all" &&
  gh release download "$tag" --repo "$repo" --pattern "readers-*" &&
  shasum -a 256 readers-* > SHA256SUMS.txt &&
  cat SHA256SUMS.txt &&
  gh release upload "$tag" SHA256SUMS.txt --repo "$repo" --clobber)
echo "Uploaded the macOS downloads of $tag."
