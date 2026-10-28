#!/usr/bin/env bash
# Resets an account's password to a temporary one and prints it (docs/cloud.md, §6): there is no
# "forgot password" in the app, as no email is ever sent, so once we've checked who is asking, we
# give them this one, they sign in with it, and change it in the app's account settings.
#
#   ./scripts/reset.sh jane@example.com            # in the local D1 that `pnpm api dev` serves
#   ./scripts/reset.sh jane@example.com --remote   # in the deployed one
#
# It also ends every session of the account, as a password change in the app ends the others
# (api/src/accounts.rs, `change_password`), and forgets its failed sign-ins, so the throttle
# doesn't hold the new password back (api/src/throttle.rs). Send the password however you like
# (chat, in person); only its hash is stored, so it can't be read back: lost, run this again.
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

# The account, by its email: its id, a UUID, or nothing when no account has that email.
id=$(d1 "SELECT id FROM users WHERE email = '$email'" | sed -n 's/.*"id": *"\([0-9a-f-]*\)".*/\1/p')
if [[ -z "$id" ]]; then
	echo "No account has the email $email ($where)." >&2
	exit 1
fi

# The temporary password, and its hash as the API stores one (api/src/password.rs), on two lines:
# - 4 groups of 4 characters drawn evenly (`randomInt`) from 31 that can't be misread (no 0/o,
#   1/l/i): "k7mp-x9qr-t2hw-c4nd", 19 characters (the API asks for 12 or more), 31^16 ≈ 2^79;
# - Argon2id with the API's parameters (4 MiB, 1 pass, 1 lane, a 32-byte hash) and 16 random
#   bytes of salt, in the PHC format, base64 without padding:
#   "$argon2id$v=19$m=4096,t=1,p=1$<salt>$<hash>". Node's own Argon2id (Node 24.7 and later)
#   gives the same bytes as the API's `argon2` crate for the same password and salt.
secret=$(node -e '
const crypto = require("node:crypto");
const letters = "abcdefghjkmnpqrstuvwxyz23456789";
const group = () => Array.from({ length: 4 }, () => letters[crypto.randomInt(letters.length)]).join("");
const password = [group(), group(), group(), group()].join("-");
const salt = crypto.randomBytes(16);
const hash = crypto.argon2Sync("argon2id", { message: password, nonce: salt, parallelism: 1, tagLength: 32, memory: 4096, passes: 1 });
const base64 = (bytes) => bytes.toString("base64").replace(/=+$/, "");
console.log(password);
console.log(`$argon2id$v=19$m=4096,t=1,p=1$${base64(salt)}$${base64(hash)}`);
')
password=$(printf '%s\n' "$secret" | sed -n 1p)
hash=$(printf '%s\n' "$secret" | sed -n 2p)

# Now in milliseconds (to the second is plenty), for `updated_at`.
now=$(($(date +%s) * 1000))

# The new password, every session ended, and the email's failed sign-ins forgotten. The IPs'
# are left: they hold back guessing from an address, whoever it was guessing at.
d1 "UPDATE users SET password = '$hash', updated_at = $now WHERE id = '$id';
    DELETE FROM sessions WHERE user_id = '$id';
    DELETE FROM throttles WHERE key = 'email:$email'" > /dev/null

echo "Temporary password for $email ($where): $password"
echo "Every device of theirs is signed out. They sign in with it, then change it in the app."
