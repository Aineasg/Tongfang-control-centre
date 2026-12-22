#!/usr/bin/env bash
# Run a command walled off from this laptop. Usage: box.sh net|nonet command...
# Visible inside: /usr (read-only) and the folder $VENDOR_RUN as /work. Nothing else:
# no /sys (EC debugfs, firmware variables), no /proc/acpi, no real /home.
set -eu
: "${VENDOR_RUN:?set VENDOR_RUN to the run folder}"
work="$VENDOR_RUN"
network=()
if [ "$1" = net ]; then
    network=(--share-net --ro-bind /etc/resolv.conf /etc/resolv.conf)
fi
shift
exec bwrap --unshare-all "${network[@]}" --die-with-parent --new-session --clearenv \
    --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/bin /sbin \
    --symlink usr/lib /lib --symlink usr/lib /lib64 \
    --ro-bind /etc/fonts /etc/fonts --ro-bind /etc/ssl /etc/ssl \
    --ro-bind /etc/ca-certificates /etc/ca-certificates \
    --ro-bind "$(dirname "$(readlink -f "$0")")/hosts" /etc/hosts \
    --ro-bind "$work/dmi" /sys/class/dmi/id \
    --proc /proc --tmpfs /proc/acpi --dev /dev --tmpfs /tmp --tmpfs /home --tmpfs /run \
    --bind "$work" /work --chdir /work \
    --setenv HOME /work/home --setenv PATH /usr/bin --setenv LANG C.UTF-8 \
    --setenv WINEPREFIX /work/prefix --setenv WINEARCH win64 \
    "$@"
