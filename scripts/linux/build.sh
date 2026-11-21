#!/usr/bin/env bash
# Builds the desktop app for Linux (x64) in Docker, from this Mac: a .deb, which updates itself
# as the other apps do (signed by scripts/release.sh; the updater installs it with
# `pkexec dpkg -i`). No AppImage: its bundler, linuxdeploy, is an AppImage itself, slow and
# fragile under emulation. scripts/release.sh runs it; run it alone to try the Linux build, once
# the frontend is built:
#
#   pnpm desktop build && ./scripts/linux/build.sh <out-dir> [tauri-config]
#
# It builds the working tree as it is (what git tracks or would add, not what it ignores), with
# the frontend this Mac built (desktop/dist, and the extension it bundles, extension/dist), in a
# container of the image scripts/linux/Dockerfile makes (built once, then reused): only Rust and
# the Tauri CLI run there, no Node. It copies the bundle into <out-dir>:
#
#   Xsocial_<version>_amd64.deb
#
# What it shares with the container, and why:
#
# - the Mac's ~/.cargo/registry, read offline: every crate in Cargo.lock is already there (a
#   crate's source is the same on every platform), so the build needs no crates.io index;
# - a Docker volume it keeps between builds and releases, the Linux build folder
#   (`xsocial-linux-target`), so a build compiles only what changed since the last;
# - the updater's signing key, from TAURI_SIGNING_PRIVATE_KEY, when set;
# - how many jobs Cargo runs at once, CARGO_BUILD_JOBS, when set: release.sh's `--parallel` sets
#   it, sharing half the Mac's cores among the builds; unset, Cargo uses every core it sees.
#
# The source goes in as a copy, never mounted: building writes into it (Tauri's generated
# schemas, src-tauri/gen), which would leave Linux's in the Mac's tree. On Apple Silicon the
# container runs as x64 under emulation, so a first build takes a while.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"

out="${1:?usage: scripts/linux/build.sh <out-dir> [tauri-config]}"
config="${2:-}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"

# The frontend the app bundles, built on this Mac, as release.sh does once for all three builds:
# without it, the app would bundle a stale one, or none.
for built in desktop/dist/index.html extension/dist/manifest.json; do
	[ -f "$built" ] || {
		echo "error: $built is missing; build the frontend first: pnpm desktop build" >&2
		exit 1
	}
done

image=xsocial-linux
docker info > /dev/null 2>&1 || {
	echo "error: Docker is not running; start Docker Desktop" >&2
	exit 1
}

# The image, with the Tauri CLI at the version desktop/package.json pins: "2.12.1".
cli=$(node -p "require('./desktop/package.json').devDependencies['@tauri-apps/cli']")
echo "==> Preparing the Linux build image (Tauri CLI $cli)"
docker build --quiet --platform linux/amd64 --build-arg TAURI_CLI="$cli" --tag "$image" \
	scripts/linux > /dev/null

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

# The Tauri config to merge over tauri.conf.json, if one is given, passed in as text, since the
# container sees none of the Mac's files but those mounted.
merged=""
if [ -n "$config" ]; then
	merged="$(cat "$config")"
fi

# source_files: the files the container builds from, each ended by a NUL (names may hold spaces):
# what git tracks or would add, as they are on disk, a deleted one left out; then the built
# frontend, which .gitignore keeps out of that list.
source_files() {
	git ls-files -z --cached --others --exclude-standard | while IFS= read -r -d '' file; do
		[ -f "$file" ] && printf '%s\0' "$file"
	done
	find desktop/dist extension/dist -type f -print0
}

# In the container: the source unpacked into /work, then the .deb built by the Tauri CLI, the
# frontend left as it came (`beforeBuildCommand` empty, which Tauri skips), and copied out. The
# Mac's tar leaves out its own metadata (`._` files, extended attributes), which Linux's has no
# use for.
echo "==> Building Linux (x64)"
source_files | COPYFILE_DISABLE=1 tar --no-mac-metadata --no-xattrs --null -T - -cf - |
	docker run --rm --interactive --platform linux/amd64 \
		--env TAURI_SIGNING_PRIVATE_KEY \
		--env TAURI_SIGNING_PRIVATE_KEY_PASSWORD \
		--env CARGO_BUILD_JOBS \
		--env CONFIG="$merged" \
		--env PREBUILT='{"build":{"beforeBuildCommand":""}}' \
		--env CARGO_NET_OFFLINE=true \
		--volume "$HOME/.cargo/registry:/usr/local/cargo/registry" \
		--volume xsocial-linux-target:/work/target \
		--volume "$out:/out" \
		"$image" bash -euo pipefail -c '
			tar -x -C /work
			cd /work/desktop/src-tauri
			args=(--bundles deb --config "$PREBUILT")
			if [ -n "$CONFIG" ]; then
				echo "$CONFIG" > /tmp/config.json
				args+=(--config /tmp/config.json)
			fi
			cargo tauri build "${args[@]}"
			cp /work/target/release/bundle/deb/*.deb /out/
		'
ls -l "$out"
