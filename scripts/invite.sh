#!/usr/bin/env bash
# Makes an account invitation for one email and prints its code (docs/cloud.md, §3): whoever
# holds it creates the account of that email in the app, with only a password, then their first
# org. It's how today's users and anyone starting a new org come in; an org's admins invite
# their own members from the app.
#
#   ./scripts/invite.sh jane@example.com            # into the local D1 that `pnpm api dev` serves
#   ./scripts/invite.sh jane@example.com --remote   # into the deployed one
#
# Send the code however you like (chat, in person). It is 5 digits, works once, for 7 days, for
# that email only. Only its SHA-256 is stored, as the API keeps it (api/src/secrets.rs), so it
# can't be read back: lost, make another. The local D1 needs its migrations first:
# `pnpm api migrate:local`.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"

usage() {
	echo "usage: $0 <email> [--remote]" >&2
	exit 1
}

# Trimmed and lower-cased, as the API stores an email (api/src/email.rs); something@something.
email=$(printf '%s' "${1:-}" | tr '[:upper:]' '[:lower:]' | sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//')
[[ "$email" =~ ^[^@[:space:]\']+@[^@[:space:]\']+$ ]] || usage

case "${2:-}" in
"") where="--local" ;;
--remote) where="--remote" ;;
*) usage ;;
esac

# Runs `sql` on the D1, and prints its answer as JSON.
d1() {
	pnpm --dir "$root/api" exec wrangler d1 execute xsocial "$where" --yes --json --command "$1"
}

# The invitation:
# - its id, a random UUID, lower-case as the API's random::id writes one;
# - now, and 7 days from now, in milliseconds (to the second is plenty).
id=$(uuidgen | tr '[:upper:]' '[:lower:]')
seconds=$(date +%s)
expiry=$((seconds + 7 * 24 * 60 * 60))
now=$((seconds * 1000))
expires=$((expiry * 1000))

# Its code: 5 random digits, "04821", as the API draws them (random::below): 4 random bytes as a
# number, drawn again when at or past 4,294,900,000 (the largest multiple of 100,000 they hold),
# so every code is as likely; then its SHA-256 in hex (`-r` prints "<hash> *stdin"). A code an
# open invitation already has isn't added (`WHERE NOT EXISTS`), and another is drawn.
for _ in 1 2 3 4 5; do
	draw=4294900000
	while ((draw >= 4294900000)); do
		draw=$(od -An -N4 -tu4 /dev/urandom | tr -d ' ')
	done
	code=$(printf '%05d' $((draw % 100000)))
	hash=$(printf '%s' "$code" | openssl dgst -sha256 -r | cut -d' ' -f1)

	d1 "INSERT INTO invitations (id, code_hash, email, created_at, expires_at)
	    SELECT '$id', '$hash', '$email', $now, $expires
	    WHERE NOT EXISTS (SELECT 1 FROM invitations WHERE code_hash = '$hash'
	        AND accepted_at IS NULL AND revoked_at IS NULL AND expires_at > $now)" > /dev/null
	if d1 "SELECT id FROM invitations WHERE id = '$id'" | grep -q "$id"; then
		# The expiry as a date: `-r` on macOS, `-d @` on Linux.
		until=$(date -u -r "$expiry" 2> /dev/null || date -u -d "@$expiry")
		echo "Account invitation for $email ($where): $code"
		echo "Works once, until $until."
		exit 0
	fi
done

echo "Every code drawn was taken; try again." >&2
exit 1
