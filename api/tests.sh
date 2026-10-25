#!/usr/bin/env bash
# Runs the API's tests (`pnpm api test`), every test program at once: the unit tests (src/), and
# each file of tests/, which serves its own API with `wrangler dev` (packages/testing,
# `Api::start`: its own ports, folder and D1). `cargo test` runs them one after another, each
# waiting for the one before to serve and finish; side by side, the run takes about as long as
# the slowest file.
#
#   pnpm api test                  every test
#   pnpm api test -- adds_leads    those whose name holds `adds_leads`, in every file
#
# The Worker is built once, first: every `wrangler dev` runs the build (wrangler.jsonc, `build`),
# and 26 at once would write build/ over each other while others read it. XSOCIAL_API_BUILT,
# which the test programs pass on to `wrangler dev`, tells package.json's `build` it is done.
# A file run alone (`cargo test --test leads`) builds as always.
set -euo pipefail
cd "$(dirname "$0")"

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

# Each program's output, kept apart until it ends, in a folder removed on the way out.
logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT

# A script's background jobs ignore Ctrl-C: on Ctrl-C (or a kill), stop everything in the run's
# process group, the test programs (whose `wrangler dev`s stop with them) and this script.
trap 'trap - INT TERM; kill 0' INT TERM

# Every program started, from the API's folder, as cargo runs them; its process in `pids`, its
# name at the same place in `names`.
pids=()
names=()
while read -r name program; do
	"$program" "$@" > "$logs/$name.log" 2>&1 &
	pids+=("$!")
	names+=("$name")
done <<< "$programs"
echo "==> Running ${#pids[@]} test programs side by side"

# Each program's output once it ends, in cargo's order, so a file's lines stay together; the
# names of those that failed, said at the end: "tests failed in: leads metrics".
failed=()
for i in "${!pids[@]}"; do
	name="${names[$i]}"
	status=0
	wait "${pids[$i]}" || status=$?
	echo
	echo "==> $name"
	cat "$logs/$name.log"
	[ "$status" -eq 0 ] || failed+=("$name")
done
trap - INT TERM

[ "${#failed[@]}" -eq 0 ] || {
	echo "error: tests failed in: ${failed[*]}" >&2
	exit 1
}
echo "==> All ${#pids[@]} test programs passed"
