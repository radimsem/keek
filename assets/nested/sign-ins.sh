#!/bin/bash
set -eu
src="${KEEK_SIGN_INS:-/keek/sign-ins}"
[ -d "$src" ] || exit 0
cp -a "$src/." "$HOME/"
