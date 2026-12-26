test:
    cargo test --workspace

# Also runs the slow tests, and tries many more random texts and trees.
torture cases='5000':
    PROPTEST_CASES={{cases}} cargo test --workspace --release -- --include-ignored

# Measures the speed and compares it with the run before; name picks some, as in: just bench find/regex
bench name='':
    cargo bench -p replace --bench speed -- '{{name}}'

# Shows where the time goes, as target/criterion/*/*/profile/flamegraph.svg.
profile name='' seconds='5':
    cargo bench -p replace --bench speed -- --profile-time {{seconds}} '{{name}}'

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
    cargo run -p replace-cli -- {{args}}

gui *args:
    cargo run -p replace-gui -- {{args}}

# What CI checks.
ci:
    cargo fetch --locked
    cargo fmt --all --check
    just lint test
    cargo clippy -p replace -p replace-review -p replace-cli --target x86_64-pc-windows-gnu -- -D warnings

# Builds the release for Linux and Windows into dist/, in the ci shell: nix develop .#ci
dist:
    scripts/dist.sh

# Tags and pushes 1.2.3, or the last tag's next major, minor or patch; CI does the rest.
release version='patch': ci
    bash "$(just wimp-dir)/scripts/version.sh" release {{version}}

# Moves wimp, the toolkit and the release scripts, to its newest commit.
wimp:
    cargo update --package wimp
    bash "$(just wimp-dir)/scripts/version.sh" hashes

# wimp's checkout, where the release scripts are.
[private]
wimp-dir:
    @cargo metadata --format-version 1 --locked | jq -r '.packages[] | select(.name == "wimp") | .manifest_path | rtrimstr("/Cargo.toml")'
