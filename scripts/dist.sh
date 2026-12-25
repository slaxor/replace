#!/usr/bin/env bash
# shellcheck shell=bash
# Builds a release into dist/: a static sv for each Linux target, packed
# with its man page, and SHA256SUMS. Their version is what `git describe`
# says, so the checkout needs its history.
#
#   dist.sh
set -euo pipefail

readonly targets=(x86_64-unknown-linux-musl aarch64-unknown-linux-musl)
readonly package=replace-cli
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

# sv --version has to say the same as a tag on this commit.
check_tag() {
  local tag cargo
  cargo="$(version_from_cargo)"
  for tag in $(git tag --points-at HEAD --list 'v[0-9]*'); do
    [[ "${tag}" == "${cargo}" ]] || die "the tag is ${tag}, but Cargo.toml has ${cargo}"
  done
}

binary() {
  echo "target/$1/release/sv"
}

build() {
  cargo zigbuild --release --locked --target "$1" --package "${package}"
}

man_page() {
  help2man --no-info --name "replace text in files" "$(binary "$(uname -m)-unknown-linux-musl")"
}

archive() {
  local name="$1" target="$2"
  mkdir "${out}/${name}"
  cp "$(binary "${target}")" target/sv.1 README.md LICENSE "${out}/${name}/"
  tar czf "${out}/${name}.tar.gz" -C "${out}" "${name}"
  rm -r "${out:?}/${name}"
}

main() {
  local version target
  version="$(version_from_git)"
  check_tag
  rm -rf "${out}"
  mkdir "${out}"
  for target in "${targets[@]}"; do
    build "${target}"
  done
  man_page > target/sv.1
  for target in "${targets[@]}"; do
    archive "sv-${version}-${target}" "${target}"
  done
  (cd "${out}" && sha256sum -- * > SHA256SUMS)
  ls -l "${out}"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi
