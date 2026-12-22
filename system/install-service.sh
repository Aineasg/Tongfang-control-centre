#!/usr/bin/env bash
# Build the Control Centre, install it, and run it as your user service.
# Run it yourself: the service writes to the EC as soon as it starts.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
old_unit=control-center-power-profile-sync.service
unit=control-center.service

if pgrep -x control-center >/dev/null && ! systemctl --user is-active --quiet "$unit"; then
    echo "Close the Control Centre window first, then run this again." >&2
    exit 1
fi

cargo build --release --manifest-path "$root/Cargo.toml"

# The old service goes first: it holds the mode button. Its program and unit
# file are left on disk, so going back is one command (printed below).
if systemctl --user is-enabled --quiet "$old_unit" 2>/dev/null; then
    systemctl --user disable --now "$old_unit"
fi

install -Dm755 "$root/target/release/control-center" "$HOME/.local/bin/control-center"
install -Dm644 "$root/system/systemd/$unit" "$HOME/.config/systemd/user/$unit"
systemctl --user daemon-reload
systemctl --user enable "$unit"
systemctl --user restart "$unit"

sleep 2
systemctl --user --no-pager status "$unit" | head -n 5
"$HOME/.local/bin/control-center" status

cat <<END

Installed. To go back:
  systemctl --user disable --now $unit && systemctl --user enable --now $old_unit
The build folder can be emptied with: cargo clean --manifest-path "$root/Cargo.toml"
END
