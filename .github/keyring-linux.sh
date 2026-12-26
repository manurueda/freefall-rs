#!/usr/bin/env bash
# What Dardo does with the keyring of a desktop, tried with the real one of GNOME: in
# a session and a folder of its own, open and then locked.
set -euo pipefail
if [ -z "${DARDO_KEYRING:-}" ]; then
  sudo apt-get update
  sudo apt-get install -y --no-install-recommends dbus gnome-keyring
  DARDO_KEYRING=$(mktemp -d)
  export DARDO_KEYRING XDG_DATA_HOME=$DARDO_KEYRING XDG_RUNTIME_DIR=$DARDO_KEYRING
  exec dbus-run-session -- "$0"
fi
try() { cargo test --locked -p dardo-vault --test keyring -- --ignored --exact "$1"; }
echo -n a-password | gnome-keyring-daemon --unlock --daemonize --components=secrets
try a_key_is_kept_until_it_is_forgotten
pkill -x -u "$(id -u)" gnome-keyring-d
while pgrep -x -u "$(id -u)" gnome-keyring-d > /dev/null; do sleep 0.1; done
gnome-keyring-daemon --daemonize --components=secrets
try a_locked_one_says_whose_keys_it_has
