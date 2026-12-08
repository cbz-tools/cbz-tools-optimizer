#!/usr/bin/env bash
set -euo pipefail

version="${1:?usage: build_macos_release.sh <version> [output-dir]}"
output_dir="${2:-target/package}"
if [[ ! "$version" =~ ^[A-Za-z0-9._+-]+$ ]]; then
  echo "Invalid package version: $version" >&2
  exit 1
fi

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

if [[ "$(uname -m)" != "arm64" ]]; then
  echo "macOS package must be built on arm64; got $(uname -m)" >&2
  exit 1
fi

# dav1d-sys otherwise prefers a system-installed library when pkg-config finds one.
# Build its pinned dav1d source internally and link it statically instead.
export SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always
export SYSTEM_DEPS_DAV1D_LINK=static
cargo build --release --locked -p cbz-tools-optimizer-cli

binary="$repo_root/target/release/cbz-opt-core"
if [[ ! -x "$binary" ]]; then
  echo "Missing macOS CLI binary: $binary" >&2
  exit 1
fi

stage_root="$(mktemp -d)"
trap 'rm -rf "$stage_root"' EXIT

package_name="cbz-tools-optimizer-${version}-macos-arm64"
stage_dir="$stage_root/$package_name"
mkdir -p \
  "$stage_dir/third_party/dav1d" \
  "$stage_dir/third_party/svt-av1" \
  "$stage_dir/third_party/shiguredo_svt_av1"
cp "$binary" "$stage_dir/cbz-opt"
chmod 755 "$stage_dir/cbz-opt"
cp README.md LICENSE THIRDPARTY_LICENSES.md "$stage_dir/"
cp third_party/dav1d/LICENSE "$stage_dir/third_party/dav1d/"
cp third_party/svt-av1/LICENSE "$stage_dir/third_party/svt-av1/"
cp third_party/shiguredo_svt_av1/LICENSE "$stage_dir/third_party/shiguredo_svt_av1/"

file_output="$(file "$stage_dir/cbz-opt")"
printf '%s\n' "$file_output"
if [[ "$file_output" != *arm64* ]]; then
  echo "Packaged CLI binary is not arm64" >&2
  exit 1
fi

otool_output="$(otool -L "$stage_dir/cbz-opt")"
printf '%s\n' "$otool_output"
if grep -Eiq '/opt/homebrew/|/usr/local/(Cellar|opt)/|libdav1d[^[:space:]]*\.dylib' <<<"$otool_output"; then
  echo "Packaged CLI binary still depends on a Homebrew or dav1d dylib" >&2
  exit 1
fi

mkdir -p "$output_dir"
archive_name="${package_name}.tar.gz"
tar -czf "$output_dir/$archive_name" -C "$stage_root" "$package_name"
(
  cd "$output_dir"
  shasum -a 256 "$archive_name" > "${archive_name}.sha256"
  cat "${archive_name}.sha256"
)
