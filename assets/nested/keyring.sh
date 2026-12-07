#!/bin/bash
# Runs inside the sandbox before the session bus. The session HOME starts empty,
# so the first Secret Service request would make gnome-keyring prompt for a
# password for a new login keyring. A plaintext keyring with locking off never
# prompts. A keyring already there is left alone.
set -eu
umask 077
keyrings="${XDG_DATA_HOME:-$HOME/.local/share}/keyrings"
if [ -e "$keyrings/default" ] || [ -e "$keyrings/login.keyring" ]; then
  exit 0
fi
mkdir -p "$keyrings"
chmod 700 "$keyrings"
printf '[keyring]\ndisplay-name=login\nctime=0\nmtime=0\nlock-on-idle=false\nlock-after=false\n' >"$keyrings/login.keyring"
printf 'login' >"$keyrings/default"
