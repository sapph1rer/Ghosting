#!/usr/bin/env bash
# Installs or updates the relay on Ubuntu 24.04. push.ps1 copies this folder and the program there and runs it.
#   bash setup.sh [domain] [--ntfy]      --ntfy also sets up push for phones that kill the app in the background
# Safe to run again: messages waiting in /var/lib/ghosting stay, and a relay that won't start is rolled back.
set -euo pipefail
cd "$(dirname "$0")"
domain=ghostrelay.link ntfy=
for a in "$@"; do case $a in --ntfy) ntfy=1 ;; -*) echo "Unknown option $a" >&2; exit 2 ;; *) domain=$a ;; esac; done
[[ $domain =~ ^[a-z0-9.-]+$ ]] || { echo "Not a domain: $domain" >&2; exit 2; }
[ "$(id -u)" = 0 ] || { echo "Run it as root (sudo)." >&2; exit 1; }
[ -f relay ] || { echo "The relay program is missing next to this script." >&2; exit 1; }
command -v ntfy >/dev/null && ntfy=1 # an update keeps what is there

export DEBIAN_FRONTEND=noninteractive
apt_get() { apt-get -o DPkg::Lock::Timeout=300 -qq -y "$@" >/dev/null; }
if ! command -v caddy >/dev/null; then
    apt_get update
    apt_get install ca-certificates curl gnupg ufw unattended-upgrades
    curl -fsSL https://dl.cloudsmith.io/public/caddy/stable/gpg.key | gpg --dearmor --yes -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
    curl -fsSL https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt -o /etc/apt/sources.list.d/caddy-stable.list
    chmod o+r /usr/share/keyrings/caddy-stable-archive-keyring.gpg /etc/apt/sources.list.d/caddy-stable.list
    apt_get update
    apt_get install caddy
fi
if [ -n "$ntfy" ] && ! command -v ntfy >/dev/null; then
    curl -fsSL https://archive.ntfy.sh/apt/keyring.gpg -o /usr/share/keyrings/ntfy.gpg
    chmod o+r /usr/share/keyrings/ntfy.gpg
    echo "deb [arch=$(dpkg --print-architecture) signed-by=/usr/share/keyrings/ntfy.gpg] https://archive.ntfy.sh/apt stable main" >/etc/apt/sources.list.d/ntfy.list
    apt_get update
    apt_get install ntfy
fi

if ! command -v turnserver >/dev/null; then
    apt_get update
    apt_get install coturn
fi

# Every port SSH listens on stays open, so turning the firewall on can't lock you out.
ports=$({ sshd -T 2>/dev/null || true; } | awk '$1 == "port" { print $2 }')
for p in ${ports:-22} ${SSH_CONNECTION:+${SSH_CONNECTION##* }} 80 443; do ufw allow "$p/tcp" >/dev/null; done
ufw allow 3478 >/dev/null # calls, udp and tcp
ufw logging off >/dev/null # it would write down the addresses of blocked visitors
ufw --force enable >/dev/null

# The TURN server and the relay know the same secret, made here once.
secret=/etc/ghosting-turn.secret
[ -s "$secret" ] || (umask 077; openssl rand -hex 32 >"$secret")
address=$(ip -4 route get 1.1.1.1 | sed -n 's/.* src \([0-9.]*\).*/\1/p')
[ -n "$address" ] || { echo "This server has no IPv4 address." >&2; exit 1; }
turn=$(sed "s/ghostrelay\.link/$domain/g; s/ADDRESS/$address/g; s/SECRET/$(cat "$secret")/" turnserver.conf)
mkdir -p /etc/systemd/system/coturn.service.d
if [ "$turn" != "$(cat /etc/turnserver.conf 2>/dev/null)" ] || ! cmp -s coturn.conf /etc/systemd/system/coturn.service.d/ghosting.conf || ! systemctl is-active -q coturn; then
    install -m 640 -g turnserver /dev/null /etc/turnserver.conf
    echo "$turn" >/etc/turnserver.conf
    install -m 644 coturn.conf /etc/systemd/system/coturn.service.d/ghosting.conf
    sed -i 's/^#*TURNSERVER_ENABLED=.*/TURNSERVER_ENABLED=1/' /etc/default/coturn
    systemctl daemon-reload
    systemctl enable -q coturn
    systemctl restart coturn || echo "The server for calls didn't start; everything else works." >&2
fi

[ -e /etc/ghosting-dashboard.hash ] || install -m 600 /dev/null /etc/ghosting-dashboard.hash # filled by dashboard.sh
unit=$(sed "s/ghostrelay\.link/$domain/g" ghosting-relay.service)
[ -n "$ntfy" ] || unit=$(sed '/GHOSTING_PUSH/d' <<<"$unit")
# An update of the website alone doesn't disconnect anybody.
if ! cmp -s relay /usr/local/bin/relay || [ "$unit" != "$(cat /etc/systemd/system/ghosting-relay.service 2>/dev/null)" ] || ! systemctl is-active -q ghosting-relay; then
    old=
    if [ -f /usr/local/bin/relay ]; then cp -p /usr/local/bin/relay /usr/local/bin/relay.old; old=1; fi
    install -m 755 relay /usr/local/bin/relay.new
    mv /usr/local/bin/relay.new /usr/local/bin/relay
    echo "$unit" >/etc/systemd/system/ghosting-relay.service
    systemctl daemon-reload
    systemctl enable -q ghosting-relay
    systemctl restart ghosting-relay || true

    # Any answer will do: a plain request to /ws is refused, but only a running relay refuses it.
    up() { for _ in $(seq 20); do curl -s -o /dev/null -m 2 http://127.0.0.1:8080/ws && return; sleep 0.5; done; return 1; }
    if ! up; then
        journalctl -u ghosting-relay -n 15 --no-pager >&2
        if [ -n "$old" ]; then
            mv /usr/local/bin/relay.old /usr/local/bin/relay
            systemctl restart ghosting-relay
            up && echo "The new relay didn't start. The previous one is running again." >&2
        fi
        exit 1
    fi
fi

# Floods from one address, and half-open connections.
install -m 644 guard.nft /etc/ghosting-guard.nft
install -m 644 ghosting-guard.service /etc/systemd/system/ghosting-guard.service
printf '%s\n' 'net.ipv4.tcp_syncookies = 1' 'net.ipv4.tcp_max_syn_backlog = 4096' 'net.ipv4.tcp_synack_retries = 3' 'net.netfilter.nf_conntrack_tcp_timeout_syn_recv = 30' >/etc/sysctl.d/60-ghosting.conf
nft -c -f guard.nft
systemctl daemon-reload
systemctl enable -q ghosting-guard
systemctl restart ghosting-guard
sysctl -q -p /etc/sysctl.d/60-ghosting.conf || echo "Some network settings weren't accepted here." >&2

# The website: unpacked beside the old one, then swapped, so visitors never see half of it.
if [ -f site.tar ]; then
    rm -rf /var/www/ghosting.new /var/www/ghosting.old
    mkdir -p /var/www/ghosting.new
    tar -xf site.tar -C /var/www/ghosting.new --no-same-owner --no-same-permissions
    chmod -R u=rwX,go=rX /var/www/ghosting.new
    [ -f /var/www/ghosting.new/en/index.html ] && [ -f /var/www/ghosting.new/update.json ] || { echo "The website is incomplete." >&2; exit 1; }
    if [ -d /var/www/ghosting ]; then mv /var/www/ghosting /var/www/ghosting.old; fi
    mv /var/www/ghosting.new /var/www/ghosting
    rm site.tar
fi

if [ -n "$ntfy" ]; then
    sed "s/ghostrelay\.link/$domain/g" ntfy-server.yml >/etc/ntfy/server.yml
    systemctl enable -q ntfy
    systemctl restart ntfy
    for _ in $(seq 20); do [ -f /var/lib/ntfy/user.db ] && break; sleep 0.5; done
    ntfy access everyone 'up*' write-only >/dev/null
fi
caddy=$(sed "s/ghostrelay\.link/$domain/g" Caddyfile)
[ -n "$ntfy" ] || caddy=$(sed '/^push\./,/^}/d' <<<"$caddy")
grep -q "in front of the relay" /etc/caddy/Caddyfile 2>/dev/null || cp /etc/caddy/Caddyfile /etc/caddy/Caddyfile.before-ghosting
echo "$caddy" >Caddyfile.new
caddy validate --config Caddyfile.new --adapter caddyfile >/dev/null 2>&1 || { echo "Caddy refused its settings; the old ones stay." >&2; exit 1; }
install -m 644 Caddyfile.new /etc/caddy/Caddyfile
systemctl enable -q caddy
systemctl reload-or-restart caddy

echo "The relay is running."
insecure=
[[ $domain == *.localhost ]] && insecure=-k # Caddy signs its own certificate for a name that never leaves this machine
for _ in $(seq 30); do
    code=$(curl -s $insecure -o /dev/null -m 3 -w '%{http_code}' "https://$domain/ws" 2>/dev/null || true)
    [[ $code == 4?? ]] && { echo "Ready: wss://$domain/ws"; exit 0; }
    sleep 2
done
echo "But https://$domain doesn't answer yet. Check that its DNS record points here (DNS only, grey cloud) and that ports 80 and 443 are open at the VPS provider." >&2
exit 1
