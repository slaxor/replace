test:
    cargo test --workspace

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
