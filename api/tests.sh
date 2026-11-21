#!/usr/bin/env bash
# Runs every test of the API for a release (`pnpm api test:release`, scripts/release.sh): the
# unit tests (src/), and each file of tests/, which serves its own API with `wrangler dev`
# (packages/testing, `Api::start`: its own ports, folder and D1). Each file is a test program;
# they run side by side, half as many at once as the machine has cores (`jobs`, below), as every
# one runs a `wrangler dev`, and all 37 at once would spin a laptop's fans up. A change is
# checked by its own files' tests alone, through cargo (`pnpm api test -- --test diffs reads_a`;
# AGENTS.md), never this.
#
#   pnpm api test:release                    every test
#   pnpm api test:release -- adds_leads      those whose name holds `adds_leads`, in every file
#
# The Worker is built once, first: every `wrangler dev` runs the build (wrangler.jsonc, `build`),
# and several at once would write build/ over each other while others read it. XSOCIAL_API_BUILT,
# which the test programs pass on to `wrangler dev`, tells package.json's `build` it is done.
# A file run alone (`cargo test --test leads`) builds as always.
set -euo pipefail
cd "$(dirname "$0")"

# How many test programs run at once: half the machine's cores, at least one (18 cores → 9,
# 8 → 4, 1 → 1). `getconf` answers on macOS and Linux alike.
jobs=$(($(getconf _NPROCESSORS_ONLN) / 2))
[ "$jobs" -ge 1 ] || jobs=1

echo "==> Building the Worker"
pnpm run build
export XSOCIAL_API_BUILT=1

# The test programs, compiled once, as cargo names them in its JSON messages (one per line): each
# test target's `executable`, its file's name beside it, "leads /…/target/debug/deps/leads-028d…".
# Its diagnostics go to the terminal, as a plain `cargo test` shows them.
echo "==> Compiling the tests"
programs=$(cargo test --no-run --message-format=json-render-diagnostics | node -e '
	let input = "";
	process.stdin.on("data", (chunk) => (input += chunk)).on("end", () => {
		for (const line of input.split("\n")) {
			if (!line.startsWith("{")) continue;
			const message = JSON.parse(line);
			if (message.reason !== "compiler-artifact" || !message.profile.test) continue;
			if (message.executable) console.log(`${message.target.name} ${message.executable}`);
		}
	});
')

# Each program's output and exit status, kept apart until all end, in a folder removed on the way
# out: "$logs/leads.log", "$logs/leads.status".
logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT

# A script's background jobs ignore Ctrl-C: on Ctrl-C (or a kill), stop everything in the run's
# process group, the test programs (whose `wrangler dev`s stop with them) and this script.
trap 'trap - INT TERM; kill 0' INT TERM

# Every program run, from the API's folder, as cargo runs them, at most `jobs` at once (xargs -P:
# macOS's bash 3.2 has no `wait -n`). Each line "leads /…/leads-028d…" is one run, the filter
# words given (XSOCIAL_TEST_ARGS, split on spaces) passed on to it.
export XSOCIAL_TEST_ARGS="$*" XSOCIAL_TEST_LOGS="$logs"
count=$(printf '%s\n' "$programs" | grep -c .)
echo "==> Running $count test programs, $jobs at a time"
printf '%s\n' "$programs" | xargs -P "$jobs" -L 1 bash -c '
	# shellcheck disable=SC2086 # the filter words, split on purpose
	"$1" $XSOCIAL_TEST_ARGS > "$XSOCIAL_TEST_LOGS/$0.log" 2>&1
	echo "$?" > "$XSOCIAL_TEST_LOGS/$0.status"
' || true
trap - INT TERM

# Each program's output, in cargo's order, so a file's lines stay together; the names of those
# that failed (or never said how they ended), said at the end: "tests failed in: leads metrics".
failed=()
while read -r name _; do
	echo
	echo "==> $name"
	cat "$logs/$name.log" 2> /dev/null || true
	[ "$(cat "$logs/$name.status" 2> /dev/null)" = "0" ] || failed+=("$name")
done <<< "$programs"

[ "${#failed[@]}" -eq 0 ] || {
	echo "error: tests failed in: ${failed[*]}" >&2
	exit 1
}
echo "==> All $count test programs passed"
