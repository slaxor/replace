naughty_strings := justfile_directory() / 'target/naughty-strings'

test:
    cargo test --workspace

# Everything that is too slow or too mean for just ci. The naughty strings are updated if there is a network.
torture cases='5000': naughty-strings
    PROPTEST_CASES={{cases}} NAUGHTY_STRINGS='{{naughty_strings}}/blns.txt' cargo test --workspace --release --no-fail-fast -- --ignored

[private]
naughty-strings:
    test -d '{{naughty_strings}}' || git clone --depth 1 https://github.com/slaxor/big-list-of-naughty-strings '{{naughty_strings}}'
    -git -C '{{naughty_strings}}' pull --ff-only

# Measures the speed and compares it with the run before; name picks some, as in: just bench find/regex
bench name='':
    cargo bench -p subvert --bench speed -- '{{name}}'

# Shows where the time goes, as target/criterion/*/*/profile/flamegraph.svg.
profile name='' seconds='5':
    cargo bench -p subvert --bench speed -- --profile-time {{seconds}} '{{name}}'

build:
    cargo build --workspace --release

doc:
    cargo doc --workspace --no-deps --open

fmt:
    cargo fmt --all

lint:
    cargo clippy --workspace --all-targets -- -D warnings

fix:
    cargo clippy --workspace --all-targets --fix --allow-dirty
    cargo fmt --all

run *args:
    cargo run -p subvert-cli -- {{args}}

gui *args:
    cargo run -p subvert-gui -- {{args}}

# What CI checks.
ci:
    cargo fetch --locked
    cargo fmt --all --check
    just lint test
    cargo clippy -p subvert -p subvert-review -p subvert-cli --target x86_64-pc-windows-gnu -- -D warnings

# Builds the release for Linux and Windows into dist/, in the ci shell: nix develop .#ci
dist:
    scripts/dist.sh

# Tags and pushes 1.2.3, or the last tag's next major, minor or patch, and publishes the crates; CI does the rest.
release version='patch': ci && publish
    cargo publish --dry-run --no-verify
    bash "$(just wimp-dir)/scripts/version.sh" release {{version}}

# Sends the crates to crates.io, all but subvert-gui.
publish:
    cargo publish

# Moves wimp, the toolkit and the release scripts, to its newest commit.
wimp:
    cargo update --package wimp
    bash "$(just wimp-dir)/scripts/version.sh" hashes

# wimp's checkout, where the release scripts are.
[private]
wimp-dir:
    @cargo metadata --format-version 1 --locked | jq -r '.packages[] | select(.name == "wimp") | .manifest_path | rtrimstr("/Cargo.toml")'
