#!/usr/bin/env bash
set -e
cargo build --release
install -m 755 target/release/s7bridge /usr/local/bin/
useradd -r -s /sbin/nologin s7bridge 2>/dev/null || true
mkdir -p /etc/s7bridge /var/lib/s7bridge
chown s7bridge /var/lib/s7bridge
[ -f /etc/s7bridge/config.toml ] || cp config.example.toml /etc/s7bridge/config.toml
install -m 644 systemd/s7bridge.service /etc/systemd/system/
systemctl daemon-reload
systemctl enable s7bridge
echo ""
echo "Next steps:"
echo "  1. s7bridge --set-password  → paste hash into /etc/s7bridge/config.toml"
echo "  2. systemctl start s7bridge"
echo "  3. journalctl -u s7bridge -f"