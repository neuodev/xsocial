# The Linux build of the desktop app (scripts/linux/build.sh): an x64 Debian with what Tauri needs
# to build and bundle the app (GTK, WebKitGTK, the tray's AppIndicator), the Rust toolchain
# pinned in rust-toolchain.toml, and the Tauri CLI. No Node: the frontend comes in built, from the
# Mac. Only tools: the source comes in at build time, so this image is built once and reused until
# this file or the CLI's version changes.
FROM --platform=linux/amd64 rust:1.99.0-bookworm

# Tauri's Linux prerequisites (tauri.app/start/prerequisites).
RUN apt-get update \
	&& apt-get install -y --no-install-recommends \
		build-essential \
		libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
	&& rm -rf /var/lib/apt/lists/*

# The toolchain's components and the API's target, as rust-toolchain.toml names them: rustup
# installs whatever that file names on first use, which offline (CARGO_NET_OFFLINE) it can't.
RUN rustup component add rustfmt clippy && rustup target add wasm32-unknown-unknown

# The Tauri CLI, as `cargo tauri`, at the version desktop/package.json pins for
# `@tauri-apps/cli` (the same CLI, built from crates.io), which build.sh passes in: 2.12.1. A new
# version builds this layer again, once; compiling it under emulation takes several minutes.
ARG TAURI_CLI
RUN test -n "$TAURI_CLI" && cargo install tauri-cli --version "$TAURI_CLI" --locked

WORKDIR /work
