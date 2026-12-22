#!/usr/bin/env bash
# Build the fake EC driver and its test client. Usage: build.sh <output folder>
set -eu
source_folder="$(cd "$(dirname "$0")" && pwd)"
out="$1"
libs=/usr/lib/wine/x86_64-windows
compile() {
    clang --target=x86_64-pc-windows-msvc -ffreestanding -fno-builtin -fno-stack-protector \
        -mno-stack-arg-probe -O1 -w -isystem /usr/include/wine/windows \
        -isystem /usr/include/wine/msvcrt -c "$source_folder/$1.c" -o "$out/$1.obj"
}
compile driver
lld-link /nologo /nodefaultlib /driver /subsystem:native /entry:DriverEntry \
    "/out:$out/fakeec.sys" "$out/driver.obj" "$libs/libntoskrnl.a" "$libs/libntdll.a"
compile test_client
lld-link /nologo /nodefaultlib /subsystem:console /entry:start \
    "/out:$out/test_client.exe" "$out/test_client.obj" "$libs/libkernel32.a"
compile fake_uefi
lld-link /nologo /nodefaultlib /dll /entry:DllMain "/out:$out/UEFI_Firmware.dll" \
    "$out/fake_uefi.obj" "$libs/libkernel32.a" "$libs/libuser32.a"
compile noop
lld-link /nologo /nodefaultlib /subsystem:console /entry:start \
    "/out:$out/noop.exe" "$out/noop.obj" "$libs/libkernel32.a"
