#!/usr/bin/env bash
# Sets or changes the password of the dashboard (https://ghostrelay.link/desk). Run it on the server:
#   sudo bash ghosting-setup/dashboard.sh          sets a new password, for the name "dev"
#   sudo bash ghosting-setup/dashboard.sh --off    turns the dashboard off
# Only a slow hash of the password is kept (Argon2id). Whoever is logged in is logged out.
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "Run it as root (sudo)." >&2; exit 1; }
file=/etc/ghosting-dashboard.hash
new=$(mktemp /etc/ghosting-dashboard.XXXXXX) # readable by root alone
trap 'stty echo 2>/dev/null || true; rm -f "$new"' EXIT
if [ "${1:-}" != --off ]; then
    stty -echo
    echo "15 characters or more. Nothing shows while you type."
    /usr/local/bin/relay password dev >"$new" || { echo "Nothing was changed." >&2; exit 1; }
    stty echo
fi
mv "$new" "$file"
systemctl restart ghosting-relay
echo "Done. Everybody's apps reconnect by themselves in a few seconds."
