# The Linux build of the desktop app (scripts/linux/build.sh): an x64 Debian with what Tauri needs
# to build and bundle the app (GTK, WebKitGTK, the tray's AppIndicator), the Rust toolchain
# pinned in rust-toolchain.toml, and Node with pnpm, as package.json pins them. Only tools: the
# source comes in at build time, so this image is built once and reused until this file changes.
FROM --platform=linux/amd64 rust:1.99.0-bookworm

# Tauri's Linux prerequisites (tauri.app/start/prerequisites), `file` and `patchelf` for the
# AppImage bundler, and xz to unpack Node.
RUN apt-get update \
	&& apt-get install -y --no-install-recommends \
		build-essential curl wget file xz-utils patchelf \
		libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
	&& rm -rf /var/lib/apt/lists/*

# Node 24 (package.json's `engines`), and pnpm at the version package.json's `packageManager`
# names, through corepack.
ARG NODE=24.14.0
RUN curl -fsSL "https://nodejs.org/dist/v${NODE}/node-v${NODE}-linux-x64.tar.xz" \
		| tar -xJ -C /usr/local --strip-components=1 \
	&& corepack enable

# The toolchain's components and the API's target, as rust-toolchain.toml names them, so the
# first build does not stop to install them.
RUN rustup component add rustfmt clippy && rustup target add wasm32-unknown-unknown

# linuxdeploy, which bundles the AppImage, is itself an AppImage, which needs FUSE to run; a
# container has none, so it unpacks itself and runs from there instead.
ENV APPIMAGE_EXTRACT_AND_RUN=1

WORKDIR /work
