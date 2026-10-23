#!/usr/bin/env bash
# Installs the command-line tools the API's scripts run into api/.tools/, at the versions pinned
# in Cargo.toml's [package.metadata.tools], as npm installs dev dependencies into node_modules.
# `pnpm install` runs it (package.json, `postinstall`); so does `pnpm --dir api run tools` after
# `pnpm api clean`.
#
# The first install compiles the tool, which takes about half a minute; installing a version
# already there takes a tenth of a second. Nothing is installed outside the project.
set -euo pipefail

# The Linux build of the desktop app (scripts/linux/build.sh) installs the packages to bundle the
# app alone, and needs none of the API's tools.
if [ "${XSOCIAL_NO_API_TOOLS:-}" = "1" ]; then
	exit 0
fi

cd "$(dirname "$0")"

# worker-build's version, from its line in [package.metadata.tools]:
#   worker-build = "0.8.7"   →   0.8.7
version=$(sed -n '/^\[package\.metadata\.tools\]/,/^\[/ s/^worker-build = "\(.*\)"$/\1/p' Cargo.toml)
if [ -z "$version" ]; then
	echo "error: no worker-build version in Cargo.toml's [package.metadata.tools]" >&2
	exit 1
fi

cargo install --quiet --locked --root .tools "worker-build@$version"
