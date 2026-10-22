#!/usr/bin/env bash
# Makes an account invitation and prints its code (docs/cloud.md, §3): whoever accepts it in the
# app creates an account, then their first org. It's how today's users and anyone starting a new
# org come in; an org's admins invite their own members from the app.
#
#   ./scripts/invite.sh            # into the local D1 that `pnpm api dev` serves
#   ./scripts/invite.sh --remote   # into the deployed one
#
# Send the code however you like (chat, in person). It works once, for 7 days. Only its SHA-256
# is stored, as the API keeps it (api/src/secrets.rs), so it can't be read back: lost, make
# another. The local D1 needs its migrations first:
# `pnpm --dir api exec wrangler d1 migrations apply xsocial --local`.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"

case "${1:-}" in
"") where="--local" ;;
--remote) where="--remote" ;;
*)
	echo "usage: $0 [--remote]" >&2
	exit 1
	;;
esac

# The invitation:
# - its id, a random UUID, lower-case as the API's random::id writes one;
# - its code, 128 random bits as URL-safe base64 with no padding, 22 characters, as the API
#   writes its secrets: base64's "+" and "/" become "-" and "_", and its "==" padding goes;
# - the code's SHA-256 in hex, what the table keeps (`-r` prints "<hash> *stdin");
# - now, and 7 days from now, in milliseconds (to the second is plenty).
id=$(uuidgen | tr '[:upper:]' '[:lower:]')
code=$(openssl rand -base64 16 | tr '+/' '-_' | tr -d '=')
hash=$(printf '%s' "$code" | openssl dgst -sha256 -r | cut -d' ' -f1)
seconds=$(date +%s)
expiry=$((seconds + 7 * 24 * 60 * 60))
now=$((seconds * 1000))
expires=$((expiry * 1000))

pnpm --dir "$root/api" exec wrangler d1 execute xsocial "$where" --yes --command \
	"INSERT INTO invitations (id, code_hash, created_at, expires_at) VALUES ('$id', '$hash', $now, $expires)" \
	> /dev/null

# The expiry as a date: `-r` on macOS, `-d @` on Linux.
until=$(date -u -r "$expiry" 2> /dev/null || date -u -d "@$expiry")
echo "Account invitation ($where): $code"
echo "Works once, until $until."
