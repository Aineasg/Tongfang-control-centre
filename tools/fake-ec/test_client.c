/* Checks the fake EC: a known read, a write, and reading it back. */
#include <windows.h>
#include "fake_ec.h"

static DWORD ec(HANDLE device, DWORD code, DWORD address, DWORD value)
{
    DWORD input[2] = { address, value };
    DWORD output = 0xFFFFFFFF, returned = 0;

    DeviceIoControl(device, code, input, code == IOCTL_EC_WRITE ? 8 : 4,
                    &output, sizeof(output), &returned, NULL);
    return output;
}

void start(void)
{
    HANDLE device = CreateFileA("\\\\.\\ACPIDriver", GENERIC_READ | GENERIC_WRITE, 3, NULL,
                                OPEN_EXISTING, 0, NULL);
    if (device == INVALID_HANDLE_VALUE) ExitProcess(1);
    /* 0x0730 is the gaming-mode default PL1 (75 W) in the dump. */
    if (ec(device, IOCTL_EC_READ, 0x0730, 0) != 0x4B) ExitProcess(2);
    ec(device, IOCTL_EC_WRITE, 0x0F20, 0x5A);
    if (ec(device, IOCTL_EC_READ, 0x0F20, 0) != 0x5A) ExitProcess(3);
    ExitProcess(0);
}
