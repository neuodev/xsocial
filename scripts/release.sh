#!/usr/bin/env bash
# Releases Xsocial from this Mac: builds the desktop app's installers for macOS, Windows and Linux,
# side by side, migrates and deploys the API they talk to, publishes the installers as a GitHub
# release, and uploads them to Cloudflare R2, where users and the installed apps download them,
# then empties the build folders. It runs here rather than on GitHub's runners, whose macOS and
# Windows minutes cost far more than the build is worth.
#
# The API goes out after every installer built, and before any is published: an app that updates
# finds the API it expects already there.
#
#   ./scripts/release.sh
#
# It releases the app's version, the `version` in desktop/package.json, from `main` as pushed:
# bump the version in a PR, merge it, pull, then run it. It refuses to start from another
# commit than origin/main or a version already released, so the repo, its builds and its
# releases always show the same version. Uncommitted changes do not stop it: every installer
# and the API are built from the files as they are (scripts/linux/build.sh copies the working
# tree into its container).
#
# The installers are deliberately not code signed (see "Installing" in the README):
#
# - macOS: one universal DMG (Apple Silicon and Intel), ad-hoc signed ("-" in
#   tauri.conf.json), which Apple Silicon needs to run it at all.
# - Windows: an NSIS setup .exe that installs for the current user, no administrator rights
#   needed. It is cross-compiled: Rust's MSVC target, linked by `cargo-xwin` against
#   Microsoft's SDK (which it downloads once to ~/.cache/cargo-xwin), and packed by NSIS.
#   Tauri supports this only for unsigned installers, which ours are.
# - Linux: an x64 .deb, built in Docker (scripts/linux/build.sh): Tauri links the app against
#   Linux's GTK and WebKit, so it cannot be cross-compiled from macOS as Windows is. Signed here,
#   it updates itself: the updater installs the next one with `pkexec dpkg -i`. No AppImage.
#
# The API (api/) is tested first (`pnpm api test`, before any build), then, once the installers
# are built, migrated (`pnpm api migrate:remote`) and deployed (`pnpm api deploy`) to
# https://api.xsocial.ahmedghait.com, and asked for its /health.
#
# Once, install what it needs and sign in, and set the API's secret:
#
#   brew install nsis llvm lld
#   brew install --cask docker      (then open Docker Desktop; it must be running)
#   cargo install --locked cargo-xwin
#   gh auth login
#   pnpm --dir api exec wrangler login
#   pnpm --dir api exec wrangler secret put SECRETS_KEY
#
# The update files are signed with the private key at ~/.tauri/xsocial-updater.key (see
# "Updates" in the README), or the one in TAURI_SIGNING_PRIVATE_KEY if set. The key has no
# password.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

version=$(node -p "require('./desktop/package.json').version")
tag="v$version"
# The Cargo workspace's build output (the root Cargo.toml), where Tauri writes the bundles.
target="$root/target"
out="$target/installers/$version"

# fail <message>: stops the release with the message.
fail() {
	echo "error: $1" >&2
	exit 1
}

# --- Checks, before minutes of building ---------------------------------------------------

# Homebrew installs LLVM and LLD without linking them into its bin/, to keep Apple's clang the
# default. The Windows build needs their clang-cl, llvm-rc and lld-link.
export PATH="$(brew --prefix llvm)/bin:$(brew --prefix lld)/bin:$PATH"

for tool in makensis cargo-xwin clang-cl llvm-rc lld-link gh docker; do
	command -v "$tool" > /dev/null || fail "$tool is missing; see the top of scripts/release.sh for what to install"
done
docker info > /dev/null 2>&1 || fail "Docker is not running; open Docker Desktop"

git fetch --quiet origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] ||
	fail "HEAD is not origin/main; merge the version bump, then \`git switch main && git pull\`"
if gh release view "$tag" > /dev/null 2>&1; then
	fail "$tag is already released; bump the version in desktop/package.json and Cargo.toml"
fi
pnpm --dir api exec wrangler whoami > /dev/null 2>&1 ||
	fail "wrangler is not signed in; run \`pnpm --dir api exec wrangler login\`"
# The deployed API seals the org's secrets with SECRETS_KEY (api/src/cipher.rs), and refuses to
# without it.
pnpm --dir api exec wrangler secret list 2> /dev/null | grep -q '"SECRETS_KEY"' ||
	fail "the API has no SECRETS_KEY; run \`pnpm --dir api exec wrangler secret put SECRETS_KEY\`"

if [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
	key="$HOME/.tauri/xsocial-updater.key"
	[ -f "$key" ] || fail "no updater key at $key, nor in TAURI_SIGNING_PRIVATE_KEY"
	export TAURI_SIGNING_PRIVATE_KEY="$(cat "$key")"
fi

# Our key has no password, which Tauri must be told by an empty one: unset, it asks for one
# after each build, through turbo, which gives it no keyboard to read the answer from, so the
# release hangs there.
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""

# --- The API's tests --------------------------------------------------------------------

# Every test of the API, its files side by side (api/tests.sh), about a minute: first, so a
# failing one stops the release before minutes of building, and before anything goes out.
echo "==> Testing the API"
pnpm api test

# --- Build ------------------------------------------------------------------------------

# The Rust targets of the macOS and Windows builds, added to the toolchain pinned in
# rust-toolchain.toml at the root, which rustup reads from any folder below it. Already added
# ones are skipped.
(cd desktop/src-tauri && rustup target add aarch64-apple-darwin x86_64-apple-darwin x86_64-pc-windows-msvc)

# The config the macOS and Windows builds merge over tauri.conf.json:
#
# - they also make the signed update files (on macOS the app as a .tar.gz, on Windows the
#   installer itself), which tauri.conf.json leaves off so a plain `pnpm desktop bundle` needs
#   no key;
# - they run here side by side, so the frontend they bundle is built once, beforehand, rather
#   than by each: `beforeBuildCommand` (tauri.conf.json's `pnpm build`) set empty, which Tauri
#   skips. (`null` would not do: Tauri's merge keeps a key set to null.)
here="$(mktemp -d)/here.json"
echo '{"bundle":{"createUpdaterArtifacts":true},"build":{"beforeBuildCommand":""}}' > "$here"

# What the three builds bundle, built once: the extension and the shared packages, then the
# desktop's frontend into desktop/dist (turbo.json, `build`). The Linux build, in Docker, builds
# its own from its own copy of the source.
echo "==> Building the frontend"
pnpm desktop build

# The three builds, each one platform's installers. The Tauri CLI is run directly, not through
# turbo, which would build the frontend again in each. Windows builds in a target folder of its
# own, target/windows: cargo locks the one it builds in for the whole build (its build scripts'
# folder, target/release, whatever the target), so sharing macOS's, the two would take turns.
#
# macOS builds the app alone here (`--bundles app`), with its update files, made from the app;
# its disk image is packed once the three are done (below).
build_macos() {
	pnpm --dir desktop exec tauri build --target universal-apple-darwin --bundles app \
		--config "$here"
}
build_windows() {
	CARGO_TARGET_DIR="$target/windows" pnpm --dir desktop exec tauri build \
		--runner cargo-xwin --target x86_64-pc-windows-msvc --config "$here"
}
# In Docker, into a folder of its own: the .deb. Without the updater config, as Tauri makes
# update files on Linux for an AppImage only; the .deb is signed once built (below).
linux="$target/linux/$version"
build_linux() {
	scripts/linux/build.sh "$linux"
}

# start <name> <function>: runs the build in the background, each line of its output headed
# by its name, so the three read apart as they interleave:
#
#   [macos]       Compiling xsocial v2.0.0
#   [linux] ==> Building Linux (x64)
#
# Its process goes in `pids`, its name at the same place in `names`. The subshell keeps
# `set -o pipefail`, so it fails as the build does, not as the loop heading its lines.
pids=()
names=()
start() {
	(
		"$2" 2>&1 | while IFS= read -r line; do
			printf '[%s] %s\n' "$1" "$line"
		done
	) &
	pids+=("$!")
	names+=("$1")
}

# A script's background jobs ignore Ctrl-C, so stopping the release would leave them building:
# on Ctrl-C (or a kill), stop everything in the release's process group, the builds and this
# script.
trap 'trap - INT TERM; kill 0' INT TERM

echo "==> Building macOS (universal), Windows (x64) and Linux (x64) $version, side by side"
start macos build_macos
start windows build_windows
start linux build_linux

# Every build is waited for, so none is left running, before saying which failed, if any:
# "builds failed: windows linux; see their lines above".
failed=()
for i in "${!pids[@]}"; do
	wait "${pids[$i]}" || failed+=("${names[$i]}")
done
trap - INT TERM
[ "${#failed[@]}" -eq 0 ] || fail "builds failed: ${failed[*]}; see their lines above"

# The macOS disk image, packed from the app just built, now that nothing else builds: its script
# (bundle_dmg.sh) mounts the image, has Finder lay out its window, and unmounts it, giving up
# after 3 tries while Finder or Spotlight still holds it. Beside two release builds, it gave up;
# alone, it takes a few seconds. Without the updater config: the update files are the app's,
# made above.
echo "==> Packing the macOS disk image"
pnpm --dir desktop exec tauri bundle --target universal-apple-darwin --bundles dmg

# One flat folder of the release's files. Tauri names the macOS update file after the app
# alone, `Xsocial.app.tar.gz`; it takes the version, as every file of a release does, so
# versions never overwrite each other once uploaded.
rm -rf "$out"
mkdir -p "$out"
mac="$target/universal-apple-darwin/release/bundle"
windows="$target/windows/x86_64-pc-windows-msvc/release/bundle/nsis"
cp "$mac/dmg/Xsocial_${version}_universal.dmg" "$out/"
cp "$mac/macos/Xsocial.app.tar.gz" "$out/Xsocial_${version}_universal.app.tar.gz"
cp "$mac/macos/Xsocial.app.tar.gz.sig" "$out/Xsocial_${version}_universal.app.tar.gz.sig"
cp "$windows/Xsocial_${version}_x64-setup.exe" "$windows/Xsocial_${version}_x64-setup.exe.sig" "$out/"
cp "$linux/Xsocial_${version}_amd64.deb" "$out/"

# The .deb's signature, Xsocial_<version>_amd64.deb.sig beside it, made with the updater's key
# (TAURI_SIGNING_PRIVATE_KEY, above) as Tauri signs the others' update files: an installed .deb
# downloads the next one and installs it only if this signature checks out.
#
# `--app-version` binds the signature to the version, as `tauri build` does for the others by
# itself: its trusted comment then reads `timestamp:…\tfile:Xsocial_2.3.0_amd64.deb\tversion:2.3.0`.
# Without it, the app refuses the update (`requireSignedVersion` in tauri.conf.json): "The update
# signature does not specify the version it was signed for".
pnpm --dir desktop exec tauri signer sign --app-version "$version" \
	"$out/Xsocial_${version}_amd64.deb" > /dev/null
ls -l "$out"

# --- The API ----------------------------------------------------------------------------

# Its database's new migrations first, then the Worker, which reads them. The deploy runs none
# of the API's tests itself (turbo.json, `deploy`): the release ran them first.
#
# wrangler asks before applying migrations ("About to apply 3 migration(s) … continue?"), but turbo
# gives the task no keyboard, so the release would wait there for good. Under CI=true (which
# turbo.json passes through to `migrate:remote`) it answers yes itself, and says so in the log.
echo "==> Migrating the API's database"
CI=true pnpm api migrate:remote

echo "==> Deploying the API"
pnpm api deploy

# Its /health (api/src/health.rs) answers 200 once the new Worker runs and reads its D1
# (`{"ok":true,"migrations":31}`), 500 when D1 fails it. It answers within moments; a first
# deploy to the custom domain, once Cloudflare has made its certificate and DNS has the name: so
# asked every 5 seconds, for up to 2 minutes.
echo "==> Checking the API"
api="https://api.xsocial.ahmedghait.com/health"
for _ in $(seq 1 24); do
	curl --silent --fail --max-time 10 "$api" > /dev/null && break
	sleep 5
done
curl --silent --fail --max-time 10 "$api" > /dev/null || fail "$api does not answer"

# --- GitHub release ---------------------------------------------------------------------

# Tagged on the commit just built, with notes GitHub writes from the merged PRs since the last
# release, which the installed apps also show (update.json's `notes`).
echo "==> Publishing the GitHub release $tag"
gh release create "$tag" "$out"/* --target "$(git rev-parse HEAD)" --title "$tag" --generate-notes

# --- R2 ---------------------------------------------------------------------------------

# Uploads to the `xsocial-assets` R2 bucket, served at https://xsocial.ahmedghait.com, each
# file twice: under its version, kept for good, and under fixed names in `latest/`, the links
# we give users. The update files and their signatures go under the version too, and
# `latest/update.json`, which the installed apps read, points to them. For release 1.2.0:
#
#   desktop/1.2.0/Xsocial_1.2.0_universal.dmg           desktop/latest/Xsocial.dmg
#   desktop/1.2.0/Xsocial_1.2.0_x64-setup.exe           desktop/latest/Xsocial-setup.exe
#   desktop/1.2.0/Xsocial_1.2.0_amd64.deb               desktop/latest/Xsocial.deb
#   desktop/1.2.0/Xsocial_1.2.0_universal.app.tar.gz    desktop/latest/update.json
#   (and each update file's .sig)

# put <file> <key> <content-type> <cache-control>: the file downloads under its key's own name.
put() {
	pnpm --dir api exec wrangler r2 object put "xsocial-assets/desktop/$2" --remote \
		--file "$1" \
		--content-type "$3" \
		--content-disposition "attachment; filename=\"$(basename "$2")\"" \
		--cache-control "$4"
}

echo "==> Uploading to R2"
# A version's files never change; `latest/` changes with every release.
for file in "$out"/*; do
	put "$file" "$version/$(basename "$file")" application/octet-stream "public, max-age=31536000, immutable"
done
put "$out/Xsocial_${version}_universal.dmg" latest/Xsocial.dmg application/octet-stream no-cache
put "$out/Xsocial_${version}_x64-setup.exe" latest/Xsocial-setup.exe application/octet-stream no-cache
put "$out/Xsocial_${version}_amd64.deb" latest/Xsocial.deb application/octet-stream no-cache

# The manifest the installed apps read (Tauri's updater format): the version, the release's
# notes, and per platform the update file's address and signature. The universal macOS file
# serves both kinds of Mac. Uploaded last, once every file it points to is up, so no app reads
# of an update it cannot download yet.
manifest="$(mktemp -d)/update.json"
VERSION="$version" OUT="$out" NOTES="$(gh release view "$tag" --json body --jq .body)" \
	node --input-type=module > "$manifest" << 'SCRIPT'
import { readFileSync } from "node:fs";
const { VERSION: version, OUT: out, NOTES: notes } = process.env;
const update = (file) => ({
  signature: readFileSync(`${out}/${file}.sig`, "utf8").trim(),
  url: `https://xsocial.ahmedghait.com/desktop/${version}/${file}`,
});
const mac = update(`Xsocial_${version}_universal.app.tar.gz`);
const manifest = {
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: {
    "darwin-aarch64": mac,
    "darwin-x86_64": mac,
    "windows-x86_64": update(`Xsocial_${version}_x64-setup.exe`),
    // Under its bundle's key, which the updater looks up first: an installed .deb asks for
    // `linux-x86_64-deb`. Not plain `linux-x86_64`, which an AppImage of 2.0.0 falls back to,
    // and would then install a .deb as itself.
    "linux-x86_64-deb": update(`Xsocial_${version}_amd64.deb`),
  },
};
console.log(JSON.stringify(manifest, null, 2));
SCRIPT
cat "$manifest"
pnpm --dir api exec wrangler r2 object put xsocial-assets/desktop/latest/update.json --remote \
	--file "$manifest" \
	--content-type application/json \
	--cache-control no-cache

# --- Cleanup ----------------------------------------------------------------------------

# Reached only once everything above succeeded (`set -e`), with the release on GitHub and R2:
#
# - empties the workspace's target/: the release builds of macOS and Windows (a few GB, Windows's
#   in target/windows), the release's files gathered in $out, and the debug builds that pile up
#   between releases (see `[profile.dev]` in the root Cargo.toml);
# - empties turbo's local cache, which keeps a copy of every `bundle` task's output, the
#   installers again, a few hundred MB a release.
#
# It keeps the Linux build's Docker volume (`xsocial-linux-target`, scripts/linux/build.sh): the
# next release's Linux build, compiled under emulation, then compiles only what changed. Remove
# it by hand to reclaim its few GB: `docker volume rm xsocial-linux-target`.
#
# The next `cargo` or `pnpm dev` builds from scratch, which takes a few minutes, once.
echo "==> Cleaning up the build"
cargo clean
rm -rf "$root/.turbo/cache"

echo "==> Released $tag"
