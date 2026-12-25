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

# What CI checks.
ci:
    cargo fetch --locked
    cargo fmt --all --check
    just lint test

# Builds the release archives into dist/, in the ci shell: nix develop .#ci
dist:
    scripts/dist.sh

# Tags and pushes 1.2.3, or the last tag's next major, minor or patch; CI does the rest.
release version='patch': ci
    bash "${WIMP}/scripts/version.sh" release {{version}}
