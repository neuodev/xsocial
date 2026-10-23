#!/usr/bin/env bash
# Builds the desktop app for Linux (x64) in Docker, from this Mac: an AppImage, which updates
# itself as the other apps do, and a .deb. scripts/release.sh runs it; run it alone to try the
# Linux build:
#
#   ./scripts/linux/build.sh <out-dir> [tauri-config]
#
# It builds the committed HEAD (`git archive`), not the working tree, in a container of the image
# scripts/linux/Dockerfile makes (built once, then reused), and copies the bundles into
# <out-dir>:
#
#   Xsocial_<version>_amd64.AppImage   (and its .sig, with an updater config)
#   Xsocial_<version>_amd64.deb
#
# What it shares with the container, and why:
#
# - the Mac's ~/.cargo/registry, read offline: every crate in Cargo.lock is already there (a
#   crate's source is the same on every platform), so the build needs no crates.io index;
# - two Docker volumes it keeps between builds: the Linux build folder, so the next build
#   compiles only what changed, and pnpm's store;
# - the updater's signing key, from TAURI_SIGNING_PRIVATE_KEY, when set.
#
# The source goes in as a copy, never mounted: installing the packages in the container would
# otherwise replace the Mac's node_modules with Linux ones. On Apple Silicon the container runs
# as x64 under emulation, so a first build takes a while.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"

out="${1:?usage: scripts/linux/build.sh <out-dir> [tauri-config]}"
config="${2:-}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"

image=xsocial-linux
docker info > /dev/null 2>&1 || {
	echo "error: Docker is not running; start Docker Desktop" >&2
	exit 1
}

echo "==> Preparing the Linux build image"
docker build --quiet --platform linux/amd64 --tag "$image" scripts/linux > /dev/null

# On Apple Silicon, Docker runs the x64 container under emulation: Rosetta runs the Rust compiler,
# QEMU crashes it or hangs (Tauri reports the crash as a panic). Docker Desktop uses Rosetta once
# "Use Rosetta for x86_64/amd64 emulation on Apple Silicon" is on, in Settings, General (with "Use
# Virtualization framework"). `rustc -vV` loads LLVM, as every build does; `rustc --version` alone
# survives QEMU.

# rustc_runs: whether `rustc -vV` finishes well in the x64 container within a minute. Detached,
# so a hang is given up on, and its container removed either way.
rustc_runs() {
	local id code
	id=$(docker run --detach --platform linux/amd64 "$image" rustc -vV)
	for _ in $(seq 1 60); do
		if [ "$(docker inspect --format '{{.State.Running}}' "$id")" = "false" ]; then
			code=$(docker inspect --format '{{.State.ExitCode}}' "$id")
			docker rm "$id" > /dev/null
			[ "$code" = "0" ]
			return
		fi
		sleep 1
	done
	docker rm --force "$id" > /dev/null
	return 1
}

rustc_runs || {
	echo "error: the Rust compiler crashes in the x64 container; turn on Rosetta in Docker Desktop" \
		"(Settings, General: Use Virtualization framework, then Use Rosetta for x86_64/amd64" \
		"emulation on Apple Silicon), then try again" >&2
	exit 1
}

# The Tauri config to merge over tauri.conf.json (the updater's, from release.sh), passed in as
# text, since the container sees none of the Mac's files but those mounted.
merged=""
if [ -n "$config" ]; then
	merged="$(cat "$config")"
fi

echo "==> Building Linux (x64)"
git archive --format=tar HEAD | docker run --rm --interactive --platform linux/amd64 \
	--env TAURI_SIGNING_PRIVATE_KEY \
	--env TAURI_SIGNING_PRIVATE_KEY_PASSWORD \
	--env CONFIG="$merged" \
	--env CARGO_NET_OFFLINE=true \
	--env XSOCIAL_NO_API_TOOLS=1 \
	--volume "$HOME/.cargo/registry:/usr/local/cargo/registry" \
	--volume xsocial-linux-target:/work/target \
	--volume xsocial-linux-pnpm:/pnpm-store \
	--volume "$out:/out" \
	"$image" bash -euo pipefail -c '
		tar -x -C /work
		pnpm config set store-dir /pnpm-store
		pnpm install --frozen-lockfile
		args=(--bundles appimage,deb)
		if [ -n "$CONFIG" ]; then
			echo "$CONFIG" > /tmp/config.json
			args+=(--config /tmp/config.json)
		fi
		# Loose: turbo passes every variable through, so cargo inside finds its toolchain
		# (RUSTUP_HOME, CARGO_HOME) and stays offline (CARGO_NET_OFFLINE).
		pnpm exec turbo run bundle --filter=@xsocial/desktop --env-mode=loose -- "${args[@]}"
		bundle=/work/target/release/bundle
		cp "$bundle"/appimage/*.AppImage* "$bundle"/deb/*.deb /out/
	'
ls -l "$out"
