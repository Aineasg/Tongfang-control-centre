"""Read and write one EC byte through acpi_call, the same route the app uses."""

import fcntl
import time

ACPI_CALL = "/proc/acpi/call"
METHOD = r"\_SB.AMW0.WMBC 0 4"
READ_OPERATION = 1 << 40
# An EC panicked after a fast burst of writes, so every call waits.
PAUSE_SECONDS = 0.3


class EcError(Exception):
    pass


def read_command(address: int) -> str:
    return f"{METHOD} {READ_OPERATION + address}"


def write_command(address: int, value: int) -> str:
    return f"{METHOD} {(value << 16) + address}"


def decode(reply: str) -> int:
    """The byte in a WMBC reply; an EcError if the call did not work."""
    text = reply.strip().rstrip("\0")
    if not text or "Error" in text or "AE_" in text or text == "not called":
        raise EcError(f"acpi_call answered {text!r}")
    try:
        parts = [int(part, 16) for part in text.strip("{}").split(",")]
    except ValueError as error:
        raise EcError(f"acpi_call answered {text!r}") from error
    if parts[:4] == [0xFE] * 4:
        raise EcError("the EC mailbox is busy or timed out")
    return parts[0] & 0xFF


class AcpiEc:
    """The real EC."""

    def _call(self, command: str) -> str:
        try:
            # The lock is the one the app takes, so the two cannot interleave.
            with open(ACPI_CALL, "r") as lock:
                fcntl.flock(lock, fcntl.LOCK_EX)
                with open(ACPI_CALL, "w") as handle:
                    handle.write(command)
                with open(ACPI_CALL, "r") as handle:
                    reply = handle.read()
        except OSError as error:
            raise EcError(f"cannot use {ACPI_CALL}: {error}") from error
        time.sleep(PAUSE_SECONDS)
        return reply

    def read(self, address: int) -> int:
        return decode(self._call(read_command(address)))

    def write(self, address: int, value: int):
        decode(self._call(write_command(address, value)))
