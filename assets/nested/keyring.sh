#!/bin/bash
# Runs inside the sandbox before the session bus. The session HOME starts empty,
# so the first Secret Service request would make gnome-keyring prompt for a
# password for a new login keyring. A plaintext keyring with locking off never
# prompts. An existing keyring, kept from an earlier session, is left alone.
set -eu
umask 077
keyrings="$HOME/.local/share/keyrings"
[ -e "$keyrings/default" ] && exit 0
mkdir -p "$keyrings"
chmod 700 "$keyrings"
printf '[keyring]\ndisplay-name=login\nctime=0\nmtime=0\nlock-on-idle=false\nlock-after=false\n' >"$keyrings/login.keyring"
printf 'login' >"$keyrings/default"
