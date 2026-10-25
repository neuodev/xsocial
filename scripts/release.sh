#!/usr/bin/env bash
# Releases Xsocial from this Mac: builds the desktop app's installers for macOS, Windows and Linux,
# migrates and deploys the API they talk to, publishes the installers as a GitHub release, and
# uploads them to Cloudflare R2, where users and the installed apps download them, then empties
# the build folders. It runs here rather than on GitHub's runners, whose macOS and Windows
# minutes cost far more than the build is worth.
#
# The API goes out after every installer built, and before any is published: an app that updates
# finds the API it expects already there.
#
#   ./scripts/release.sh
#
# It releases the app's version, the `version` in desktop/package.json, from `main` as pushed:
# bump the version in a PR, merge it, pull, then run it. It refuses to start from anything
# else (uncommitted changes, another commit than origin/main, a version already released), so
# the repo, its builds and its releases always show the same version.
#
# The installers are deliberately not code signed (see "Installing" in the README):
#
# - macOS: one universal DMG (Apple Silicon and Intel), ad-hoc signed ("-" in
#   tauri.conf.json), which Apple Silicon needs to run it at all.
# - Windows: an NSIS setup .exe that installs for the current user, no administrator rights
#   needed. It is cross-compiled: Rust's MSVC target, linked by `cargo-xwin` against
#   Microsoft's SDK (which it downloads once to ~/.cache/cargo-xwin), and packed by NSIS.
#   Tauri supports this only for unsigned installers, which ours are.
# - Linux: an x64 AppImage, which updates itself, and a .deb, built in Docker
#   (scripts/linux/build.sh): Tauri links the app against Linux's GTK and WebKit, so it cannot be
#   cross-compiled from macOS as Windows is.
#
# The API (api/) is migrated (`pnpm api migrate:remote`) and deployed (`pnpm api deploy`, which
# runs its checks and tests first) to https://api.xsocial.ahmedghait.com, then asked for its
# /health.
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

[ -z "$(git status --porcelain)" ] || fail "uncommitted changes; release from a clean main"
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

# --- Build ------------------------------------------------------------------------------

# The Rust targets of both builds, added to the toolchain pinned in rust-toolchain.toml at the
# root, which rustup reads from any folder below it. Already added ones are skipped.
(cd desktop/src-tauri && rustup target add aarch64-apple-darwin x86_64-apple-darwin x86_64-pc-windows-msvc)

# Release builds also make the signed update files (on macOS the app as a .tar.gz, on Windows
# the installer itself), which tauri.conf.json leaves off so a plain `pnpm desktop bundle`
# needs no key. A config file Tauri merges over tauri.conf.json.
updater="$(mktemp -d)/updater.json"
echo '{"bundle":{"createUpdaterArtifacts":true}}' > "$updater"

# One after the other, not in parallel: both builds share the target folder, which cargo locks.
# Turbo builds the extension and the shared packages first.
echo "==> Building macOS $version (universal)"
pnpm desktop bundle -- --target universal-apple-darwin --config "$updater"

echo "==> Building Windows $version (x64)"
pnpm desktop bundle -- --runner cargo-xwin --target x86_64-pc-windows-msvc --config "$updater"

# In Docker, into a folder of its own: the AppImage, its .sig, and the .deb.
echo "==> Building Linux $version (x64)"
linux="$target/linux/$version"
scripts/linux/build.sh "$linux" "$updater"

# One flat folder of the release's files. Tauri names the macOS update file after the app
# alone, `Xsocial.app.tar.gz`; it takes the version, as every file of a release does, so
# versions never overwrite each other once uploaded.
rm -rf "$out"
mkdir -p "$out"
mac="$target/universal-apple-darwin/release/bundle"
windows="$target/x86_64-pc-windows-msvc/release/bundle/nsis"
cp "$mac/dmg/Xsocial_${version}_universal.dmg" "$out/"
cp "$mac/macos/Xsocial.app.tar.gz" "$out/Xsocial_${version}_universal.app.tar.gz"
cp "$mac/macos/Xsocial.app.tar.gz.sig" "$out/Xsocial_${version}_universal.app.tar.gz.sig"
cp "$windows/Xsocial_${version}_x64-setup.exe" "$windows/Xsocial_${version}_x64-setup.exe.sig" "$out/"
cp "$linux/Xsocial_${version}_amd64.AppImage" "$linux/Xsocial_${version}_amd64.AppImage.sig" "$out/"
cp "$linux/Xsocial_${version}_amd64.deb" "$out/"
ls -l "$out"

# --- The API ----------------------------------------------------------------------------

# Its database's new migrations first, then the Worker, which reads them. A deploy runs the API's
# checks and tests first (turbo.json, `deploy`), and stops the release if one fails.
#
# wrangler asks before applying migrations ("About to apply 3 migration(s) … continue?"), but turbo
# gives the task no keyboard, so the release would wait there for good. Under CI=true (which
# turbo.json passes through to `migrate:remote`) it answers yes itself, and says so in the log.
echo "==> Migrating the API's database"
CI=true pnpm api migrate:remote

echo "==> Deploying the API"
pnpm api deploy

# The new Worker answers within moments, a first deploy to the custom domain once Cloudflare has
# made its certificate: asked every 5 seconds, for up to 2 minutes.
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
#   desktop/1.2.0/Xsocial_1.2.0_amd64.AppImage          desktop/latest/Xsocial.AppImage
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
put "$out/Xsocial_${version}_amd64.AppImage" latest/Xsocial.AppImage application/octet-stream no-cache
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
    "linux-x86_64": update(`Xsocial_${version}_amd64.AppImage`),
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
# - empties the workspace's target/: the release builds of both platforms (a few GB), the
#   release's files gathered in $out, and the debug builds that pile up between releases (see
#   `[profile.dev]` in the root Cargo.toml);
# - empties turbo's local cache, which keeps a copy of every `bundle` task's output, the
#   installers again, a few hundred MB a release;
# - removes the Docker volume of the Linux build (scripts/linux/build.sh), its own target/.
#
# The next `cargo` or `pnpm dev` builds from scratch, which takes a few minutes, once.
echo "==> Cleaning up the build"
cargo clean
rm -rf "$root/.turbo/cache"
docker volume rm --force xsocial-linux-target > /dev/null

echo "==> Released $tag"
