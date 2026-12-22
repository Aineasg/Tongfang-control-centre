/* Stands in for the vendor's UEFI_Firmware.dll inside the sandbox. It serves
 * copies of the firmware variables from files and never touches firmware. */
#include <windows.h>

#define VARIABLE_SIZE 0x200 /* the buffer size the real library uses */

static unsigned char variable[VARIABLE_SIZE];
static unsigned char door[VARIABLE_SIZE];
static unsigned char gpu_present[VARIABLE_SIZE];

/* Loads a copy once; returns NULL like the real library when there is none. */
static unsigned char *load(const char *path, unsigned char *memory)
{
    static int loaded[3];
    int slot = memory == variable ? 0 : memory == door ? 1 : 2;
    DWORD length = 0;
    HANDLE file;

    if (loaded[slot]) return memory;
    file = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (file == INVALID_HANDLE_VALUE) return NULL;
    ReadFile(file, memory, VARIABLE_SIZE, &length, NULL);
    CloseHandle(file);
    loaded[slot] = 1;
    return memory;
}

static void append(const char *text, DWORD length)
{
    HANDLE file = CreateFileA("Z:\\work\\ec.log", FILE_APPEND_DATA,
                              FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_ALWAYS, 0, NULL);
    DWORD written = 0;

    if (file == INVALID_HANDLE_VALUE) return;
    WriteFile(file, text, length, &written, NULL);
    CloseHandle(file);
}

/* Notes a write: the range asked for and the bytes of the buffer in that range. */
static void note_write(const char *name, int start, int end, const unsigned char *buffer)
{
    char line[2048];
    int length = wsprintfA(line, "W UEFI %s %d..%d :", name, start, end);
    int i;

    for (i = start; buffer && i >= 0 && i <= end && i < VARIABLE_SIZE && length < 2000; i++)
        length += wsprintfA(line + length, " %02X", buffer[i]);
    length += wsprintfA(line + length, "\r\n");
    append(line, length);
}

__declspec(dllexport) unsigned char *ReadUefi(int start, int end)
{
    return load("Z:\\work\\nvram_OemMagicVariable.bin", variable);
}

__declspec(dllexport) unsigned char *ReadUefiExt(int start, int end)
{
    return load("Z:\\work\\nvram_OemMagicDoor.bin", door);
}

__declspec(dllexport) unsigned char *ReadUefiGPU(int start, int end)
{
    return load("Z:\\work\\nvram_OemDgpuPresent.bin", gpu_present);
}

__declspec(dllexport) void WriteUefi(int start, int end, unsigned char *buffer)
{
    note_write("OemMagicVariable", start, end, buffer);
}

__declspec(dllexport) void WriteUefiExt(int start, int end, unsigned char *buffer)
{
    note_write("OemMagicDoor", start, end, buffer);
}

__declspec(dllexport) int IsHighSpeedSSD(void)
{
    return 0;
}

BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID reserved)
{
    return TRUE;
}
