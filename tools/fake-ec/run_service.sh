#!/usr/bin/env bash
# Inside the box: load the fake EC in the .NET Wine folder, then record.
export WINEDEBUG="${WINEDEBUG:--all}" XDG_RUNTIME_DIR=/tmp
# The virtual screen needs no 3D, and the NVIDIA driver crashes without /sys.
mkdir -p /tmp/.X11-unix
rm -f /work/ec.log
# The service starts Windows tools that Wine lacks; a program that does nothing will do.
cp /work/bin/noop.exe "$WINEPREFIX/drive_c/windows/system32/CheckNetIsolation.exe"
cp /work/bin/fakeec.sys "$WINEPREFIX/drive_c/windows/system32/drivers/"
# start= auto: Wine shuts down between commands, which unloads drivers again.
# Forget what earlier runs saved, so every run starts the same.
wine reg delete 'HKLM\Software\OEM' /f
rm -rf "$WINEPREFIX/drive_c/ProgramData/ControlCenter"
wine sc create ACPIDriver type= kernel start= auto binPath= 'C:\windows\system32\drivers\fakeec.sys'
wine sc start ACPIDriver
wine 'C:\windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe' /nologo /target:library \
    /platform:x64 /r:System.Management.dll '/out:Z:\work\vendor\hook.dll' \
    'Z:\work\tools\hook.cs' 'Z:\work\tools\probe.cs' || exit 1
xvfb-run -a -s "-extension GLX -screen 0 1024x768x24" python3 -B /work/tools/record.py
wineserver -k
