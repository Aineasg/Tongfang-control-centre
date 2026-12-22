// Windows calls used by recorder.ps1. READ ONLY: there is deliberately no
// EC write command and no firmware-variable write anywhere in this folder.
// Kept to C# 5 so Windows PowerShell 5.1 can compile it.
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

public static class CcNative
{
    // Same command the vendor's own OSDTpDetect.exe uses to read one EC byte.
    const uint IoctlEcRead = 0x9C40A488;
    const uint GenericReadWrite = 0xC0000000;
    const uint ShareReadWrite = 3;
    const uint OpenExisting = 3;

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Ansi)]
    static extern IntPtr CreateFile(string name, uint access, uint share, IntPtr security,
        uint creation, uint flags, IntPtr template);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool DeviceIoControl(IntPtr device, uint code, ref int input, int inputSize,
        ref int output, int outputSize, out int returned, IntPtr overlapped);

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Ansi)]
    static extern int GetFirmwareEnvironmentVariable(string name, string guid, byte[] buffer, int size);

    // Reading firmware variables needs a privilege that even admins must switch on.
    [StructLayout(LayoutKind.Sequential, Pack = 4)]
    struct TokenPrivileges { public int Count; public long Luid; public int Attributes; }

    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool OpenProcessToken(IntPtr process, uint access, out IntPtr token);

    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Ansi)]
    static extern bool LookupPrivilegeValue(string system, string name, out long luid);

    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool AdjustTokenPrivileges(IntPtr token, bool disableAll,
        ref TokenPrivileges state, int length, IntPtr previous, IntPtr returnedLength);

    [DllImport("kernel32.dll")]
    static extern IntPtr GetCurrentProcess();

    public static IntPtr OpenDriver()
    {
        IntPtr device = CreateFile(@"\\.\ACPIDriver", GenericReadWrite, ShareReadWrite,
            IntPtr.Zero, OpenExisting, 0, IntPtr.Zero);
        if (device == new IntPtr(-1)) throw new Win32Exception();
        return device;
    }

    public static int ReadEcByte(IntPtr device, int address)
    {
        int output = 0;
        int returned;
        if (!DeviceIoControl(device, IoctlEcRead, ref address, 4, ref output, 4, out returned, IntPtr.Zero))
            throw new Win32Exception();
        return output & 0xFF;
    }

    public static byte[] ReadFirmwareVariable(string name, string guid)
    {
        EnablePrivilege("SeSystemEnvironmentPrivilege");
        byte[] buffer = new byte[4096];
        int length = GetFirmwareEnvironmentVariable(name, guid, buffer, buffer.Length);
        if (length == 0) throw new Win32Exception();
        byte[] data = new byte[length];
        Array.Copy(buffer, data, length);
        return data;
    }

    static void EnablePrivilege(string name)
    {
        const uint AdjustAndQuery = 0x28;
        const int Enabled = 2;
        IntPtr token;
        TokenPrivileges state = new TokenPrivileges();
        state.Count = 1;
        state.Attributes = Enabled;
        if (!OpenProcessToken(GetCurrentProcess(), AdjustAndQuery, out token)) throw new Win32Exception();
        if (!LookupPrivilegeValue(null, name, out state.Luid)) throw new Win32Exception();
        if (!AdjustTokenPrivileges(token, false, ref state, 0, IntPtr.Zero, IntPtr.Zero))
            throw new Win32Exception();
    }
}
