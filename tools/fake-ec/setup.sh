#!/usr/bin/env bash
# Build the run folder the recorder needs. Only this step reaches the network
# (winetricks fetches Microsoft's .NET into the run folder, nothing else).
# Usage: setup.sh <run folder> <vendor MyControlCenter folder> <EC RAM dump>
set -eu
source_folder="$(cd "$(dirname "$0")" && pwd)"
run="$1"
vendor="$2"
ec_image="$3"

mkdir -p "$run/bin" "$run/tools" "$run/dmi" "$run/home"
"$source_folder/build.sh" "$run/bin"
cp -r "$vendor" "$run/vendor"
cp "$run/bin/UEFI_Firmware.dll" "$run/vendor/"
cp "$ec_image" "$run/ec_image.bin"
cp "$source_folder"/*.py "$source_folder"/*.cs "$source_folder/run_service.sh" "$run/tools/"
# The service asks what machine it runs on.
for name in board_name board_vendor product_name product_sku product_version sys_vendor; do
    cat "/sys/class/dmi/id/$name" > "$run/dmi/$name"
done
VENDOR_RUN="$run" "$source_folder/box.sh" net bash -c \
    'wineboot -u && xvfb-run -a winetricks -q dotnet48 > /work/dotnet.log 2>&1; wineserver -w'
test -f "$run/prefix/drive_c/windows/Microsoft.NET/Framework64/v4.0.30319/csc.exe"
echo "ready: VENDOR_RUN=$run $source_folder/box.sh nonet bash /work/tools/run_service.sh"
