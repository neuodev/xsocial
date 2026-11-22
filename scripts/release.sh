#!/usr/bin/env bash
# Releases Xsocial from this Mac: builds the desktop app's installers for macOS, Windows and Linux,
# one after another, migrates and deploys the API they talk to, tags the release on GitHub with its
# notes, and uploads the installers to Cloudflare R2, the one place users and the installed apps
# download them from, then empties the build folders. It runs here rather than on GitHub's runners, whose macOS and
# Windows minutes cost far more than the build is worth.
#
# The API goes out after every installer built, and before any is published: an app that updates
# finds the API it expects already there.
#
#   ./scripts/release.sh              a new release, or the one that stopped part-way, asked which
#   ./scripts/release.sh --resume     goes on with the release that stopped, without asking
#   ./scripts/release.sh --fresh      starts over, whatever a release before did
#   ./scripts/release.sh --parallel   builds the platforms at once, sharing half the Mac's cores
#   ./scripts/release.sh --sequential builds them one after another, each with every core (the
#                                     default)
#   ./scripts/release.sh --macos      an urgent release for macOS alone (below)
#   ./scripts/release.sh --skip-tests skips the API's tests, when one failed for a reason that
#                                     is not the release's (a flaky timing): the API still
#                                     deploys, untested by this run
#
# `--parallel` or `--sequential` goes with `--resume` or `--fresh`: `--resume --parallel`. Either
# way, only the builds run at once: what goes over the network (the API's migration and deploy,
# the GitHub release, each file put on R2) goes one at a time, each whole before the next, so a
# slow or flaky connection carries one upload at a time.
#
# Safe to run again, doing no work twice. The release is small steps, each one piece of work (a
# platform's build, one object put on R2), noted in
# .releasing/<version>/ once it succeeded, with the commit the release started from. A run that
# stopped (a build failed, the network dropped, Ctrl-C) goes on from the first step not done:
#
#   ==> Tested the API: done before
#   ==> Building linux 2.4.1                     ← only the build that failed builds again
#   ==> Put desktop/2.4.1/Xsocial_2.4.1_amd64.deb on R2
#
# What a step made must still be there for it to count as done (a build's installers, a file
# gathered into target/installers/<version>/, written whole or not at all). Files already on R2
# are never made again: missing here, they are downloaded back from it, so what goes up is what
# went up before. A platform built again (its build failed, target/ was
# emptied) has its disk image, its files and each of their uploads made again, so every update
# file goes out with its own signature. Run from another commit than the one the stopped release
# started from, it starts over, as resuming would mix two commits' builds. The record goes once
# the release is out: nothing to resume.
#
# `--macos` releases for Macs alone, when a fix cannot wait for the Windows and Linux builds: it
# builds, gathers and uploads the macOS files only, needs no Docker, NSIS nor cargo-xwin, and
# still tests and deploys the API and tags the release. What it costs the others:
#
# - `latest/Xsocial-setup.exe` and `latest/Xsocial.deb` stay the last full release's.
# - `latest/update.json`, which every installed app reads, names the Macs alone (its one
#   `version` is for every platform it names, and the others have no file of it), so until the
#   next full release a Windows or Linux app's check for updates fails: in its log when it
#   checks by itself, as a toast when its user asks. Their apps stay on the version they have.
# - That version is then out for Macs alone: the next full release is a new version.
#
# A release started with `--macos` resumes as one, whatever a later run asks: its platforms are
# in its record.
#
# It releases the app's version, the `version` in desktop/package.json, from `main` as pushed:
# bump the version in a PR, merge it, pull, then run it. A fresh release refuses to start from
# another commit than origin/main, or a version already released, so the repo, its builds and
# its releases always show the same version. Uncommitted changes do not stop it: every installer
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
# The API (api/) is tested first (`pnpm api test:release`, before any build), then, once the installers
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
# Where each platform's build leaves its installers.
mac="$target/universal-apple-darwin/release/bundle"
windows="$target/windows/x86_64-pc-windows-msvc/release/bundle/nsis"
linux="$target/linux/$version"

# fail <message>: stops the release with the message.
fail() {
	echo "error: $1" >&2
	exit 1
}

# Whether a word is among the others: `among macos "${platforms[@]}"`.
among() {
	local wanted="$1" word
	shift
	for word in "$@"; do
		[ "$word" = "$wanted" ] && return 0
	done
	return 1
}

# --- The release's record ---------------------------------------------------------------

# How it was asked to start: "fresh", "resume", or "" to ask (or resume, with no one to ask).
asked=""
# How the platforms build: "sequential", one after another, each with every core; or "parallel",
# at once, sharing half of them (`build`, below).
builds=sequential
# The platforms released: all three, or macOS alone with `--macos`.
platforms=(macos windows linux)
# Whether the API's tests run first: "run", or "skip" with `--skip-tests`.
tests=run
for flag in "$@"; do
	case "$flag" in
		--fresh) asked=fresh ;;
		--resume) asked=resume ;;
		--parallel) builds=parallel ;;
		--sequential) builds=sequential ;;
		--macos) platforms=(macos) ;;
		--skip-tests) tests=skip ;;
		*) fail "usage: scripts/release.sh [--resume | --fresh] [--parallel | --sequential] [--macos] [--skip-tests]" ;;
	esac
done

# The record: the commit the release started from (`commit`), and each step it finished, one a
# line, in the order done (`done`): "tested the API", "built macos",
# "put desktop/2.4.1/Xsocial_2.4.1_amd64.deb on R2"… Outside target/, which the cleanup empties, so a release
# stopped while cleaning up still knows it is out.
state="$root/.releasing/$version"
done_file="$state/done"
head=$(git rev-parse HEAD)

# Whether a step was done in this release: `done_before "built macos"`.
done_before() {
	grep -qxF "$1" "$done_file"
}

# Notes a step as done.
finished() {
	echo "$1" >> "$done_file"
}

# Forgets a step was done, so it runs again: what it made is gone, or was made from a build made
# again since (`forget "packed dmg"` once macOS built again).
forget() {
	grep -vxF "$1" "$done_file" > "$done_file.next" || true
	mv "$done_file.next" "$done_file"
}

# A step's name as a line of the log starts: "tested the API" → "Tested the API". By hand, as
# macOS's bash (3.2) has no `${name^}`.
titled() {
	printf '%s%s' "$(printf '%s' "${1:0:1}" | tr '[:lower:]' '[:upper:]')" "${1:1}"
}

# step <name> <command> [arguments]: runs the command, unless done before in this release, and
# notes it done once it succeeded (`set -e` stops the release at a failure, before the note).
step() {
	local name="$1"
	shift
	if done_before "$name"; then
		echo "==> $(titled "$name"): done before"
		return
	fi
	echo "==> $(titled "$name")"
	"$@"
	finished "$name"
}

# How this run starts:
#
# | a stopped release of this version | its commit | asked    | starts  |
# | --------------------------------- | ---------- | -------- | ------- |
# | none, or nothing finished         | any        | any      | fresh   |
# | some steps finished               | HEAD's     | --resume | resumed |
# | some steps finished               | HEAD's     | --fresh  | fresh   |
# | some steps finished               | HEAD's     | nothing  | asked (resumed with no terminal) |
# | some steps finished               | another    | any      | fresh, saying why |
mode=fresh
if [ -s "$done_file" ] && [ -f "$state/commit" ]; then
	if [ "$(cat "$state/commit")" != "$head" ]; then
		echo "==> A release of $version stopped part-way on another commit; starting over"
	elif [ "$asked" = resume ]; then
		mode=resume
	elif [ -z "$asked" ] && [ ! -t 0 ]; then
		mode=resume
	elif [ -z "$asked" ]; then
		read -r -p "A release of $version stopped after $(wc -l < "$done_file" | tr -d ' ') steps, the last \"$(tail -1 "$done_file")\". Resume it? [Y/n] " answer
		case "$answer" in
			[nN]*) mode=fresh ;;
			*) mode=resume ;;
		esac
	fi
fi

# A fresh release forgets what any release of this version did before, and the files it gathered,
# which a file there would pass for this release's.
if [ "$mode" = fresh ]; then
	rm -rf "$state" "$out"
	mkdir -p "$state"
	echo "$head" > "$state/commit"
	echo "${platforms[*]}" > "$state/platforms"
	: > "$done_file"
else
	echo "==> Resuming the release of $version after $(wc -l < "$done_file" | tr -d ' ') steps"
	# The platforms it started with, whatever this run asks ("macos", or all three); a record
	# from before platforms were noted is of all three.
	if [ -f "$state/platforms" ]; then
		read -r -a platforms < "$state/platforms"
	fi
fi
echo "==> Releasing $version for ${platforms[*]}"

# --- Checks, before minutes of building ---------------------------------------------------

# Homebrew installs LLVM and LLD without linking them into its bin/, to keep Apple's clang the
# default. The Windows build needs their clang-cl, llvm-rc and lld-link.
export PATH="$(brew --prefix llvm)/bin:$(brew --prefix lld)/bin:$PATH"

# The tools of the platforms released: GitHub's for every release, NSIS and the cross-compiling
# tools for Windows, Docker for Linux.
tools=(gh)
if among windows "${platforms[@]}"; then tools+=(makensis cargo-xwin clang-cl llvm-rc lld-link); fi
if among linux "${platforms[@]}"; then tools+=(docker); fi
for tool in "${tools[@]}"; do
	command -v "$tool" > /dev/null || fail "$tool is missing; see the top of scripts/release.sh for what to install"
done
if among linux "${platforms[@]}"; then
	docker info > /dev/null 2>&1 || fail "Docker is not running; open Docker Desktop"
fi

# A fresh release starts from main as pushed, of a version not released yet. A resumed one goes
# on from the commit it started from (HEAD's, checked above), even should main have moved since,
# and its GitHub release may be tagged already: its step takes it as it is.
if [ "$mode" = fresh ]; then
	git fetch --quiet origin main
	[ "$head" = "$(git rev-parse origin/main)" ] ||
		fail "HEAD is not origin/main; merge the version bump, then \`git switch main && git pull\`"
	if gh release view "$tag" > /dev/null 2>&1; then
		fail "$tag is already released; bump the version in desktop/package.json and Cargo.toml, or, if its release stopped part-way, run with --resume"
	fi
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

# Every test of the API, its files side by side, 4 at a time (api/tests.sh): first, so a
# failing one stops the release before minutes of building, and before anything goes out. With
# `--skip-tests`, skipped, and not noted done: a later run without it tests then.
if [ "$tests" = skip ]; then
	echo "==> Skipped the API's tests (--skip-tests): the API deploys untested by this release"
else
	step "tested the API" pnpm api test:release
fi

# --- Build ------------------------------------------------------------------------------

# The config the macOS and Windows builds merge over tauri.conf.json:
#
# - they also make the signed update files (on macOS the app as a .tar.gz, on Windows the
#   installer itself), which tauri.conf.json leaves off so a plain `pnpm desktop bundle` needs
#   no key;
# - the frontend they bundle is built once, beforehand, rather than by each:
#   `beforeBuildCommand` (tauri.conf.json's `pnpm build`) set empty, which Tauri skips. (`null`
#   would not do: Tauri's merge keeps a key set to null.)
here="$(mktemp -d)/here.json"
echo '{"bundle":{"createUpdaterArtifacts":true},"build":{"beforeBuildCommand":""}}' > "$here"

# The three builds, each one platform's installers. The Tauri CLI is run directly, not through
# turbo, which would build the frontend again in each. Windows builds in a target folder of its
# own, target/windows, so its build scripts (target/release, whatever the target) stay apart from
# macOS's.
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
build_linux() {
	scripts/linux/build.sh "$linux"
}

# What each build leaves, by which a release knows it is still there (gone since a
# `cargo clean`, say): `installers_of macos`.
installers_of() {
	case "$1" in
		macos) echo "$mac/macos/Xsocial.app.tar.gz" "$mac/macos/Xsocial.app.tar.gz.sig" ;;
		windows) echo "$windows/Xsocial_${version}_x64-setup.exe" "$windows/Xsocial_${version}_x64-setup.exe.sig" ;;
		linux) echo "$linux/Xsocial_${version}_amd64.deb" ;;
	esac
}

# The release's files each platform makes, as gathered into $out and put on R2: `files_of linux`.
# The macOS disk image and its update file (the app as a .tar.gz, under the version, as every
# file of a release is, so versions never overwrite each other once uploaded), the Windows
# installer, which is its own update file, and the Linux .deb, each update file with its
# signature.
files_of() {
	case "$1" in
		macos) echo "Xsocial_${version}_universal.dmg Xsocial_${version}_universal.app.tar.gz Xsocial_${version}_universal.app.tar.gz.sig" ;;
		windows) echo "Xsocial_${version}_x64-setup.exe Xsocial_${version}_x64-setup.exe.sig" ;;
		linux) echo "Xsocial_${version}_amd64.deb Xsocial_${version}_amd64.deb.sig" ;;
	esac
}

# A platform's installer, as $out names it: `installer_of windows` → Xsocial_2.4.1_x64-setup.exe.
installer_of() {
	case "$1" in
		macos) echo "Xsocial_${version}_universal.dmg" ;;
		windows) echo "Xsocial_${version}_x64-setup.exe" ;;
		linux) echo "Xsocial_${version}_amd64.deb" ;;
	esac
}

# The name a platform's installer has in R2's `latest/`, the link we give users.
latest_of() {
	case "$1" in
		macos) echo Xsocial.dmg ;;
		windows) echo Xsocial-setup.exe ;;
		linux) echo Xsocial.deb ;;
	esac
}

# Whether every file of a list is there: `all_there a b`.
all_there() {
	local file
	for file in "$@"; do
		[ -f "$file" ] || return 1
	done
}

# Whether all of a platform's files are gathered in $out, or put on R2 under the version.
gathered() {
	local file
	for file in $(files_of "$1"); do
		[ -f "$out/$file" ] || return 1
	done
}
on_r2() {
	local file
	for file in $(files_of "$1"); do
		done_before "put desktop/$version/$file on R2" || return 1
	done
}

# A platform built again: its files differ from any uploaded (a build is never byte for byte the
# same, nor its signature), so each upload of them is to make again, and the manifest naming their
# signatures, as are its disk image and its files gathered; installed apps then never get a
# signature of another file than the one they download.
remade() {
	local platform="$1" file
	forget "built $platform"
	if [ "$platform" = macos ]; then forget "packed the disk image"; fi
	for file in $(files_of "$platform"); do
		rm -f "$out/$file"
		forget "put desktop/$version/$file on R2"
	done
	forget "put desktop/latest/$(latest_of "$platform") on R2"
	forget "put desktop/latest/update.json on R2"
}

# Where each platform's files come from, the first that holds:
#
# | its files                                     | then                                   |
# | --------------------------------------------- | -------------------------------------- |
# | gathered in $out                              | nothing to do                          |
# | all put on R2 under the version               | downloaded back, as uploaded           |
# | built in this release, its installers there   | gathered from them                     |
# | none of these (a build failed, target/ empty) | built, and uploaded again              |
restoring=()
building=()
for platform in "${platforms[@]}"; do
	# shellcheck disable=SC2046 # the installers' paths hold no spaces
	if gathered "$platform"; then
		echo "==> $(titled "$platform")'s files: gathered before"
	elif on_r2 "$platform"; then
		restoring+=("$platform")
	elif done_before "built $platform" && all_there $(installers_of "$platform"); then
		echo "==> Built $platform: done before"
	else
		building+=("$platform")
		remade "$platform"
	fi
done

# What the builds bundle, built once: the extension and the shared packages, then the desktop's
# frontend into desktop/dist (turbo.json, `build`), which the Linux build copies into its
# container. The Rust targets of the macOS and Windows builds, added to the toolchain pinned in
# rust-toolchain.toml at the root, which rustup reads from any folder below it; added ones are
# skipped. Both only when something builds.
prepare() {
	(cd desktop/src-tauri && rustup target add aarch64-apple-darwin x86_64-apple-darwin x86_64-pc-windows-msvc)
	pnpm desktop build
}

# The builds still to make, as asked (`--sequential`, the default, or `--parallel`). One that fails
# does not stop the others: each that succeeded is noted, then the failed are named, "builds
# failed: windows linux", so running the release again builds only those. Each
# `build_<platform>` is one command, so `if` (or `wait`) reads that command's status.
build() {
	if [ "$builds" = parallel ] && [ "${#building[@]}" -gt 1 ]; then
		build_in_parallel
	else
		build_in_turn
	fi
}

# One after another, so they never compete for the Mac's cores, memory and disk: each has them all.
build_in_turn() {
	local failed=() platform
	for platform in "${building[@]}"; do
		echo "==> Building $platform $version"
		if "build_$platform"; then
			finished "built $platform"
		else
			failed+=("$platform")
		fi
	done
	[ "${#failed[@]}" -eq 0 ] ||
		fail "builds failed: ${failed[*]}; see their lines above, then run the release again to build only those"
}

# The cores each build may use when they build at once: half the Mac's, shared among them, at
# least one each. 18 cores, 3 builds → 18 / 2 / 3 = 3 each; 18 cores, 2 builds → 4 each; 2 cores,
# 3 builds → 1 each.
cores_each() {
	local half=$(($(sysctl -n hw.ncpu) / 2))
	local each=$((half / ${#building[@]}))
	[ "$each" -ge 1 ] || each=1
	echo "$each"
}

# prefixed <platform>: writes each line it reads with the platform before it, so the builds'
# interleaved output still says whose each line is: "[windows] Compiling tauri v2.9.1".
prefixed() {
	local line
	while IFS= read -r line; do
		printf '[%s] %s\n' "$1" "$line"
	done
}

# All at once, each in the background with its share of half the cores (`cores_each`), as Cargo's
# `CARGO_BUILD_JOBS` (passed into the Linux container too: scripts/linux/build.sh), its output
# prefixed with its platform. Each build's status is its own: `pipefail` makes a pipeline fail
# when its build does, not only when `prefixed` does. Only this shell notes what finished, once
# each build has, so two builds never write the record at once.
build_in_parallel() {
	local cores pids=() failed=() platform index
	cores=$(cores_each)
	echo "==> Building ${building[*]} $version at once, $cores cores each (half of this Mac's $(sysctl -n hw.ncpu))"
	for platform in "${building[@]}"; do
		(
			export CARGO_BUILD_JOBS="$cores"
			"build_$platform" 2>&1 | prefixed "$platform"
		) &
		pids+=("$!")
	done
	for index in "${!building[@]}"; do
		platform="${building[$index]}"
		if wait "${pids[$index]}"; then
			finished "built $platform"
			echo "==> Built $platform"
		else
			failed+=("$platform")
			echo "==> Building $platform failed; see its [$platform] lines above"
		fi
	done
	[ "${#failed[@]}" -eq 0 ] ||
		fail "builds failed: ${failed[*]}; see their lines above, then run the release again to build only those"
}

if [ "${#building[@]}" -gt 0 ]; then
	echo "==> Preparing the builds (the frontend, Rust's targets)"
	prepare
	build
fi

# The macOS disk image, packed from the app just built, now that nothing else builds: its script
# (bundle_dmg.sh) mounts the image, has Finder lay out its window, and unmounts it, giving up
# after 3 tries while Finder or Spotlight still holds it. Beside two release builds, it gave up;
# alone, it takes a few seconds. Without the updater config: the update files are the app's,
# made above. Only to gather it: not for macOS files gathered or downloaded back already.
dmg="$mac/dmg/Xsocial_${version}_universal.dmg"
if [ ! -f "$out/Xsocial_${version}_universal.dmg" ] && ! among macos "${restoring[@]+"${restoring[@]}"}"; then
	[ -f "$dmg" ] || forget "packed the disk image"
	step "packed the disk image" pnpm --dir desktop exec tauri bundle --target universal-apple-darwin --bundles dmg
fi

# --- The release's files ----------------------------------------------------------------

# The release's files, one flat folder, $out: each file there is gathered, as it is written whole
# or not at all, so a run that stopped gathers only those missing.

# place <from> <name>: copies a file into $out under `name`, unless there already, whole or not
# at all (written beside it, then moved in place), so a copy cut short never passes for the file.
place() {
	[ -f "$out/$2" ] && return
	mkdir -p "$out"
	cp "$1" "$out/.$2.part"
	mv "$out/.$2.part" "$out/$2"
}

# A platform's files as put on R2 under the version, downloaded back into $out, each whole or not
# at all, those missing alone: what went up stays what goes up, `latest/` and the manifest with it.
restore() {
	local file
	mkdir -p "$out"
	for file in $(files_of "$1"); do
		[ -f "$out/$file" ] && continue
		pnpm --dir api exec wrangler r2 object get "xsocial-assets/desktop/$version/$file" --remote \
			--file "$out/.$file.part"
		mv "$out/.$file.part" "$out/$file"
	done
}

gather_macos() {
	place "$dmg" "Xsocial_${version}_universal.dmg"
	place "$mac/macos/Xsocial.app.tar.gz" "Xsocial_${version}_universal.app.tar.gz"
	place "$mac/macos/Xsocial.app.tar.gz.sig" "Xsocial_${version}_universal.app.tar.gz.sig"
}
gather_windows() {
	place "$windows/Xsocial_${version}_x64-setup.exe" "Xsocial_${version}_x64-setup.exe"
	place "$windows/Xsocial_${version}_x64-setup.exe.sig" "Xsocial_${version}_x64-setup.exe.sig"
}
gather_linux() {
	place "$linux/Xsocial_${version}_amd64.deb" "Xsocial_${version}_amd64.deb"
}

# The .deb's signature, Xsocial_<version>_amd64.deb.sig beside it, made with the updater's key
# (TAURI_SIGNING_PRIVATE_KEY, above) as Tauri signs the others' update files: an installed .deb
# downloads the next one and installs it only if this signature checks out.
#
# `--app-version` binds the signature to the version, as `tauri build` does for the others by
# itself: its trusted comment then reads `timestamp:…\tfile:Xsocial_2.3.0_amd64.deb\tversion:2.3.0`.
# Without it, the app refuses the update (`requireSignedVersion` in tauri.conf.json): "The update
# signature does not specify the version it was signed for".
sign_deb() {
	pnpm --dir desktop exec tauri signer sign --app-version "$version" \
		"$out/Xsocial_${version}_amd64.deb" > /dev/null
}

# Each platform's missing files: downloaded back from R2, or gathered from its build, the .deb
# then signed (its signature missing alone: a .deb gathered and signed is never signed twice, nor
# one downloaded back).
for platform in "${platforms[@]}"; do
	gathered "$platform" && continue
	if among "$platform" "${restoring[@]+"${restoring[@]}"}"; then
		echo "==> Downloading $platform's files back from R2"
		restore "$platform"
		continue
	fi
	echo "==> Gathering $platform's files"
	"gather_$platform"
	if [ "$platform" = linux ] && [ ! -f "$out/Xsocial_${version}_amd64.deb.sig" ]; then
		sign_deb
	fi
done
ls -l "$out"

# --- The API ----------------------------------------------------------------------------

# Its database's new migrations first, then the Worker, which reads them. The deploy runs none
# of the API's tests itself (turbo.json, `deploy`): the release ran them first.
#
# wrangler asks before applying migrations ("About to apply 3 migration(s) … continue?"), but turbo
# gives the task no keyboard, so the release would wait there for good. Under CI=true (which
# turbo.json passes through to `migrate:remote`) it answers yes itself, and says so in the log.
migrate() {
	CI=true pnpm api migrate:remote
}
step "migrated the API's database" migrate
step "deployed the API" pnpm api deploy

# Its /health (api/src/health.rs) answers 200 once the new Worker runs and reads its D1
# (`{"ok":true,"migrations":31}`), 500 when D1 fails it. It answers within moments; a first
# deploy to the custom domain, once Cloudflare has made its certificate and DNS has the name: so
# asked every 5 seconds, for up to 2 minutes.
healthy() {
	local api="https://api.xsocial.ahmedghait.com/health"
	for _ in $(seq 1 24); do
		curl --silent --fail --max-time 10 "$api" > /dev/null && return
		sleep 5
	done
	fail "$api does not answer"
}
step "checked the API answers" healthy

# --- GitHub release ---------------------------------------------------------------------

# The release's tag, on the commit just built, and its notes, which GitHub writes from the merged
# PRs since the last release and the installed apps show (update.json's `notes`). No files: they
# are on R2 alone. Already there (made by a run whose record was lost), it is taken as it is.
create_release() {
	gh release view "$tag" > /dev/null 2>&1 && return
	gh release create "$tag" --target "$head" --title "$tag" --generate-notes
}
step "created the GitHub release $tag" create_release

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
#
# Each object is a step of its own; a put replaces what is under its key.

# put <file> <key> <content-type> <cache-control>: the file downloads under its key's own name.
put() {
	pnpm --dir api exec wrangler r2 object put "xsocial-assets/desktop/$2" --remote \
		--file "$1" \
		--content-type "$3" \
		--content-disposition "attachment; filename=\"$(basename "$2")\"" \
		--cache-control "$4"
}

# A version's files never change; `latest/` changes with every release, each platform released
# putting its installer there (the others' stay the last release's, with `--macos`).
for platform in "${platforms[@]}"; do
	for file in $(files_of "$platform"); do
		step "put desktop/$version/$file on R2" \
			put "$out/$file" "$version/$file" application/octet-stream "public, max-age=31536000, immutable"
	done
done
for platform in "${platforms[@]}"; do
	step "put desktop/latest/$(latest_of "$platform") on R2" \
		put "$out/$(installer_of "$platform")" "latest/$(latest_of "$platform")" \
		application/octet-stream no-cache
done

# The manifest the installed apps read (Tauri's updater format): the version, the release's
# notes, and per platform released the update file's address and signature (the Macs alone with
# `--macos`). The universal macOS file serves both kinds of Mac. Put last, once every file it
# points to is up, so no app reads of an update it cannot download yet.
announce() {
	local manifest
	manifest="$(mktemp -d)/update.json"
	VERSION="$version" OUT="$out" PLATFORMS="${platforms[*]}" \
		NOTES="$(gh release view "$tag" --json body --jq .body)" \
		node --input-type=module > "$manifest" << 'SCRIPT'
import { readFileSync } from "node:fs";
const { VERSION: version, OUT: out, NOTES: notes, PLATFORMS: released } = process.env;
const update = (file) => ({
  signature: readFileSync(`${out}/${file}.sig`, "utf8").trim(),
  url: `https://xsocial.ahmedghait.com/desktop/${version}/${file}`,
});
// Each platform's entries, by the updater's keys, read only for the platforms released.
const entriesOf = {
  macos: () => {
    const mac = update(`Xsocial_${version}_universal.app.tar.gz`);
    return { "darwin-aarch64": mac, "darwin-x86_64": mac };
  },
  windows: () => ({ "windows-x86_64": update(`Xsocial_${version}_x64-setup.exe`) }),
  // Under its bundle's key, which the updater looks up first: an installed .deb asks for
  // `linux-x86_64-deb`. Not plain `linux-x86_64`, which an AppImage of 2.0.0 falls back to,
  // and would then install a .deb as itself.
  linux: () => ({ "linux-x86_64-deb": update(`Xsocial_${version}_amd64.deb`) }),
};
const platforms = Object.assign(
  {},
  ...released.split(" ").map((platform) => entriesOf[platform]()),
);
const manifest = { version, notes, pub_date: new Date().toISOString(), platforms };
console.log(JSON.stringify(manifest, null, 2));
SCRIPT
	cat "$manifest"
	pnpm --dir api exec wrangler r2 object put xsocial-assets/desktop/latest/update.json --remote \
		--file "$manifest" \
		--content-type application/json \
		--cache-control no-cache
}
step "put desktop/latest/update.json on R2" announce

# --- Cleanup ----------------------------------------------------------------------------

# Reached only once everything above succeeded (`set -e`), the release tagged and its files on R2:
#
# - empties turbo's local cache, which keeps a copy of every `bundle` task's output, the
#   installers again, a few hundred MB a release;
# - empties the workspace's target/: the release builds of macOS and Windows (a few GB, Windows's
#   in target/windows), the release's files gathered in $out, and the debug builds that pile up
#   between releases (see `[profile.dev]` in the root Cargo.toml);
# - forgets the release's record: it is out, nothing is left to resume.
#
# It keeps the Linux build's Docker volume (`xsocial-linux-target`, scripts/linux/build.sh): the
# next release's Linux build, compiled under emulation, then compiles only what changed. Remove
# it by hand to reclaim its few GB: `docker volume rm xsocial-linux-target`.
#
# The next `cargo` or `pnpm dev` builds from scratch, which takes a few minutes, once.
step "emptied turbo's cache" rm -rf "$root/.turbo/cache"
step "emptied target/" cargo clean
rm -rf "$state"
rmdir "$root/.releasing" 2> /dev/null || true

echo "==> Released $tag"
