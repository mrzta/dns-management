#!/bin/bash
# Builds the app and packs it as a snap: ubuntu/OpsDeskNs-ubuntu.snap. Runs on Ubuntu 26.04 or newer, with Rust, libadwaita-1-dev and snapcraft.
# OPSDESK_NS_VERSION is the version to show.
set -euo pipefail
cd "$(dirname "$0")"
export OPSDESK_NS_VERSION=${OPSDESK_NS_VERSION:-1.4.0}
cargo build --release --locked
rm -rf stage
install -D target/release/opsdesk-ns stage/bin/opsdesk-ns
install -D -m 644 data/tools.opsdesk.ns.desktop stage/share/applications/tools.opsdesk.ns.desktop
install -D -m 644 data/tools.opsdesk.ns.svg stage/share/icons/hicolor/scalable/apps/tools.opsdesk.ns.svg
install -D -m 644 licences.txt stage/share/doc/opsdesk-ns/licences.txt
echo "$OPSDESK_NS_VERSION" > stage/version
# On a machine that is only used for this, such as GitHub's, no container is needed.
sudo snapcraft pack --destructive-mode --output OpsDeskNs-ubuntu.snap
sudo chown "$(id -u):$(id -g)" OpsDeskNs-ubuntu.snap
