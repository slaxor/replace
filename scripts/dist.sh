#!/usr/bin/env bash
# shellcheck shell=bash
# Builds a release into dist/, in the ci shell of the flake:
#   - subvert-gui with wimp's release.sh, see packaging/release.env: archives
#     and packages for Linux, an archive and an installer for Windows
#   - subvert as a static binary for Linux, with its man page, and for Windows
#   - SHA256SUMS
# Their version is what `git describe` says, so the checkout needs its
# history.
#
#   dist.sh
set -euo pipefail

readonly linux_targets=(x86_64-unknown-linux-musl aarch64-unknown-linux-musl)
readonly windows_target=x86_64-pc-windows-gnu
readonly package=subvert-cli
readonly out=dist

die() {
  echo "${0##*/}: $*" >&2
  exit 1
}

# v1.2.3 on that tag, v1.2.3-4-gabc1234 four commits later, and only the
# commit if there is no tag yet.
version_from_git() {
  git describe --tags --always --match 'v[0-9]*'
}

version_from_cargo() {
  local id
  id="$(cargo pkgid --package "${package}")"
  echo "v${id##*[@#]}"
}

# subvert --version has to say the same as a tag on this commit.
check_tag() {
  local tag cargo
  cargo="$(version_from_cargo)"
  for tag in $(git tag --points-at HEAD --list 'v[0-9]*'); do
    [[ "${tag}" == "${cargo}" ]] || die "the tag is ${tag}, but Cargo.toml has ${cargo}"
  done
}

binary() {
  echo "target/$1/release/subvert"
}

build() {
  cargo zigbuild --release --locked --target "$1" --package "${package}"
}

man_page() {
  help2man --no-info --name "replace text in files" "$(binary "$(uname -m)-unknown-linux-musl")"
}

# The files of an archive in a directory of its name.
stage() {
  local name="$1"
  shift
  mkdir "${out}/${name}"
  cp "$@" README.md LICENSE "${out}/${name}/"
}

release_linux() {
  local version="$1" target name
  for target in "${linux_targets[@]}"; do
    build "${target}"
  done
  man_page > target/subvert.1
  for target in "${linux_targets[@]}"; do
    name="subvert-${version}-${target}"
    stage "${name}" "$(binary "${target}")" target/subvert.1
    tar czf "${out}/${name}.tar.gz" -C "${out}" "${name}"
    rm -r "${out:?}/${name}"
  done
}

release_windows() {
  local name="subvert-$1-${windows_target}"
  build "${windows_target}"
  stage "${name}" "$(binary "${windows_target}").exe"
  (cd "${out}" && zip -qr "${name}.zip" "${name}")
  rm -r "${out:?}/${name}"
}

main() {
  local version
  version="$(version_from_git)"
  check_tag
  bash "$(just wimp-dir)/scripts/release.sh"
  release_linux "${version}"
  release_windows "${version}"
  rm "${out}/SHA256SUMS"
  (cd "${out}" && sha256sum -- * > SHA256SUMS)
  ls -l "${out}"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi
