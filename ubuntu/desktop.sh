#!/bin/bash
# Makes a small desktop on a machine without one, such as GitHub's, and runs a command in it: a screen, a session bus,
# the desktop portals and an unlocked keyring, as on a person's Ubuntu.
set -euo pipefail
export XDG_RUNTIME_DIR=/run/user/$(id -u) XDG_CURRENT_DESKTOP=ubuntu:GNOME XDG_SESSION_TYPE=x11 DISPLAY=:77 GDK_BACKEND=x11 LANG=C.UTF-8
sudo loginctl enable-linger "$USER"
for _ in $(seq 30); do [ -S "$XDG_RUNTIME_DIR/bus" ] && break; sleep 1; done
export DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus
# The usual portal needs GNOME Shell, which isn't here.
mkdir -p ~/.config/xdg-desktop-portal
printf '[preferred]\ndefault=gtk\norg.freedesktop.impl.portal.Secret=gnome-keyring\n' > ~/.config/xdg-desktop-portal/portals.conf
mkdir -p ~/.config/gtk-4.0 && printf '[Settings]\ngtk-font-name=Ubuntu Sans 11\n' > ~/.config/gtk-4.0/settings.ini # as on Ubuntu
Xvfb :77 -screen 0 1280x860x24 > /dev/null 2>&1 &
sleep 2
systemctl --user import-environment DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE GDK_BACKEND
dbus-update-activation-environment DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE GDK_BACKEND
openbox > /dev/null 2>&1 &
printf 'test' | gnome-keyring-daemon --unlock --components=secrets > /dev/null
gsettings set org.gnome.desktop.interface toolkit-accessibility true || true
"$@"
