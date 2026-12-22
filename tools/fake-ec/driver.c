/* A pretend Uniwill EC for Wine: it answers as \\.\ACPIDriver from a memory
 * image and writes down every request. It touches no hardware at all. */
/* Wine's driver headers need these three first, in this order. */
#include <stdarg.h>
#include <ntstatus.h>
#define WIN32_NO_STATUS
#include <windef.h>
#include <winternl.h>
#include <ddk/wdm.h>
#include "fake_ec.h"

int __cdecl _snprintf(char *buffer, size_t size, const char *format, ...);

static UCHAR ec_memory[EC_SIZE];

static HANDLE open_file(const WCHAR *path, ACCESS_MASK access, ULONG disposition)
{
    UNICODE_STRING name;
    OBJECT_ATTRIBUTES attributes;
    IO_STATUS_BLOCK status_block;
    HANDLE handle = NULL;

    RtlInitUnicodeString(&name, path);
    InitializeObjectAttributes(&attributes, &name, OBJ_CASE_INSENSITIVE | OBJ_KERNEL_HANDLE,
                               NULL, NULL);
    if (ZwCreateFile(&handle, access | SYNCHRONIZE, &attributes, &status_block, NULL,
                     FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ | FILE_SHARE_WRITE, disposition,
                     FILE_SYNCHRONOUS_IO_NONALERT, NULL, 0))
        return NULL;
    return handle;
}

static void log_line(const char *text, int length)
{
    IO_STATUS_BLOCK status_block;
    HANDLE handle = open_file(L"\\??\\Z:\\work\\ec.log", FILE_APPEND_DATA, FILE_OPEN_IF);

    if (!handle || length <= 0) return;
    ZwWriteFile(handle, NULL, NULL, NULL, &status_block, (void *)text, length, NULL, NULL);
    ZwClose(handle);
}

static void load_memory(void)
{
    IO_STATUS_BLOCK status_block;
    HANDLE handle = open_file(L"\\??\\Z:\\work\\ec_image.bin", FILE_READ_DATA, FILE_OPEN);
    char line[64];

    if (handle) {
        NtReadFile(handle, NULL, NULL, NULL, &status_block, ec_memory, EC_SIZE, NULL, NULL);
        ZwClose(handle);
    }
    log_line(line, _snprintf(line, sizeof(line), "START image %s\r\n",
                             handle ? "loaded" : "MISSING"));
}

/* The real firmware answers 0x0F5D=FD, 0x0F5E=C9 by copying factory fan table
   number [0x0F5F] over 0x0F00-0x0F5F. The numbers here are made up and differ
   per table, so it shows which table the service files where. */
static void copy_factory_table(void)
{
    UCHAR number = ec_memory[0x0F5F];
    char line[64];
    int fan, point;

    for (fan = 0; fan < 2; fan++) {
        UCHAR *rows = ec_memory + 0x0F00 + fan * 0x30;

        for (point = 0; point < 16; point++) {
            int used = point < 10;
            int duty = point > 10 ? 100 : number * 10 + point * 5;

            rows[point] = used ? (UCHAR)(48 + point * 4 + fan) : 0xFF;
            rows[16 + point] = (point >= 1 && point <= 10) ? (UCHAR)(42 + point * 4 + fan) : 0xFF;
            rows[32 + point] = (UCHAR)(2 * (duty > 100 ? 100 : duty));
        }
    }
    log_line(line, _snprintf(line, sizeof(line), "FACTORY table %u copied\r\n", number));
}

/* Returns the 32-bit answer and logs the request. */
static ULONG handle_request(ULONG code, const ULONG *input, ULONG input_length)
{
    char line[160];
    ULONG first = input_length >= 4 ? input[0] : 0;
    ULONG second = input_length >= 8 ? input[1] : 0;
    ULONG address = first & (EC_SIZE - 1);

    if (code == IOCTL_EC_READ && input_length >= 4) {
        log_line(line, _snprintf(line, sizeof(line), "R 0x%04X = 0x%02X\r\n",
                                 address, ec_memory[address]));
        return ec_memory[address];
    }
    if (code == IOCTL_EC_WRITE && input_length >= 8) {
        log_line(line, _snprintf(line, sizeof(line), "W 0x%04X = 0x%02X (was 0x%02X)\r\n",
                                 address, second & 0xFF, ec_memory[address]));
        ec_memory[address] = (UCHAR)second;
        if (address == 0x0F5E && (UCHAR)second == 0xC9 && ec_memory[0x0F5D] == 0xFD)
            copy_factory_table();
        return 0;
    }
    log_line(line, _snprintf(line, sizeof(line), "OTHER code=0x%08X len=%u in=0x%08X,0x%08X\r\n",
                             code, input_length, first, second));
    return 0;
}

static NTSTATUS finish(IRP *irp, ULONG_PTR length)
{
    irp->IoStatus.Status = STATUS_SUCCESS;
    irp->IoStatus.Information = length;
    IoCompleteRequest(irp, IO_NO_INCREMENT);
    return STATUS_SUCCESS;
}

static NTSTATUS WINAPI open_or_close(DEVICE_OBJECT *device, IRP *irp)
{
    return finish(irp, 0);
}

static NTSTATUS WINAPI device_control(DEVICE_OBJECT *device, IRP *irp)
{
    IO_STACK_LOCATION *stack = IoGetCurrentIrpStackLocation(irp);
    ULONG *buffer = irp->AssociatedIrp.SystemBuffer;
    ULONG output_length = stack->Parameters.DeviceIoControl.OutputBufferLength;
    ULONG answer = handle_request(stack->Parameters.DeviceIoControl.IoControlCode, buffer,
                                  stack->Parameters.DeviceIoControl.InputBufferLength);

    if (output_length < sizeof(answer)) return finish(irp, 0);
    *buffer = answer;
    return finish(irp, sizeof(answer));
}

NTSTATUS WINAPI DriverEntry(DRIVER_OBJECT *driver, UNICODE_STRING *registry_path)
{
    UNICODE_STRING device_name, link_name;
    DEVICE_OBJECT *device;
    NTSTATUS status;

    RtlInitUnicodeString(&device_name, L"\\Device\\ACPIDriver");
    RtlInitUnicodeString(&link_name, L"\\DosDevices\\ACPIDriver");
    status = IoCreateDevice(driver, 0, &device_name, FILE_DEVICE_UNKNOWN, 0, FALSE, &device);
    if (status) return status;
    status = IoCreateSymbolicLink(&link_name, &device_name);
    if (status) return status;
    driver->MajorFunction[IRP_MJ_CREATE] = open_or_close;
    driver->MajorFunction[IRP_MJ_CLOSE] = open_or_close;
    driver->MajorFunction[IRP_MJ_DEVICE_CONTROL] = device_control;
    load_memory();
    return STATUS_SUCCESS;
}
