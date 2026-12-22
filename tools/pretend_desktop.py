#!/usr/bin/env python3
"""A pretend Wayland desktop with no screen, for testing the window while it is
hidden. It runs a program, shows its window, hides it (a hidden window gets no
"draw the next frame" message), shows it again, and asks all the while whether
the program still answers, as Hyprland does before it says "not responding".

    tools/pretend_desktop.py PROGRAM [ARGUMENT...]
"""
import array
import os
import re
import select
import socket
import struct
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

PROTOCOL_FILES = ["/usr/share/wayland/wayland.xml",
                  "/usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml"]
GLOBALS = [("wl_compositor", 5), ("wl_subcompositor", 1), ("wl_shm", 1), ("xdg_wm_base", 6)]
VISIBLE_SECONDS, HIDDEN_SECONDS, START_SECONDS = 3, 8, 15
PING_EVERY, ANSWER_WITHIN, FRAME_SECONDS = 0.5, 2.0, 1 / 60
STATE_ACTIVATED, STATE_SUSPENDED = 4, 9


def read_requests():
    """{interface: [(request name, [argument types], interface of the new object)]}"""
    found = {}
    for path in PROTOCOL_FILES:
        text = open(path).read()
        for name, body in re.findall(r'<interface name="(\w+)".*?>(.*?)</interface>', text, re.S):
            requests = []
            for block in re.findall(r'<request [^>]*/>|<request .*?</request>', body, re.S):
                arguments = re.findall(r'<arg\s+(.*?)/>', block, re.S)
                types = [re.search(r'type="(\w+)"', item).group(1) for item in arguments]
                made = [re.search(r'interface="(\w+)"', item) for item in arguments if 'type="new_id"' in item]
                made = made[0].group(1) if made and made[0] else None
                requests.append((re.search(r'name="(\w+)"', block).group(1), types, made))
            found[name] = requests
    return found


class Desktop:
    def __init__(self, connection, suspends):
        self.connection, self.suspends = connection, suspends
        self.requests = read_requests()
        self.objects = {1: "wl_display"}
        self.buffered = b""
        self.pending, self.committed = {}, []   # frame messages asked for, by surface; then committed
        self.shell = self.toplevel = self.xdg_surface = None
        self.surface_buffers, self.releases = {}, []
        self.visible, self.serial = True, 0
        self.frames = 0
        self.ping_sent = None
        self.longest_silence = 0.0

    def send(self, target, event, *numbers, text=None):
        body = b"".join(struct.pack("<I", number) for number in numbers)
        if text is not None:
            raw = text.encode() + b"\0"
            body += struct.pack("<I", len(raw)) + raw.ljust(-(-len(raw) // 4) * 4, b"\0")
        self.connection.sendall(struct.pack("<II", target, (8 + len(body)) << 16 | event) + body)

    def next_serial(self):
        self.serial += 1
        return self.serial

    def configure(self):
        states = [STATE_ACTIVATED] if self.visible or not self.suspends else [STATE_SUSPENDED]
        self.send(self.toplevel, 0, 1060, 740, 4 * len(states), *states)
        self.send(self.xdg_surface, 0, self.next_serial())

    def show(self, visible):
        self.visible = visible
        self.configure()

    def handle(self, target, opcode, body):
        interface = self.objects.get(target)
        if interface is None:
            return
        name, types, made = self.requests[interface][opcode]
        values, at = [], 0
        for kind in types:
            if kind == "fd":
                continue
            if kind == "new_id" and made is None:      # wl_registry.bind names its interface
                length = struct.unpack_from("<I", body, at)[0]
                made = body[at + 4:at + 3 + length].decode()
                at += 4 + -(-length // 4) * 4 + 4
                values.append(struct.unpack_from("<I", body, at)[0])
                at += 4
            elif kind in ("string", "array"):
                length = struct.unpack_from("<I", body, at)[0]
                values.append(None)
                at += 4 + -(-length // 4) * 4
            else:
                values.append(struct.unpack_from("<I", body, at)[0])
                at += 4
            if kind == "new_id":
                self.objects[values[-1]] = made
        self.act(interface, name, target, values)

    def act(self, interface, name, target, values):
        if (interface, name) == ("wl_display", "sync"):
            self.send(values[0], 0, self.next_serial())
            self.forget(values[0])
        elif (interface, name) == ("wl_display", "get_registry"):
            for number, (offered, version) in enumerate(GLOBALS, 1):
                raw = offered.encode() + b"\0"
                raw = struct.pack("<II", number, len(raw)) + raw.ljust(-(-len(raw) // 4) * 4, b"\0")
                raw += struct.pack("<I", version)
                self.connection.sendall(struct.pack("<II", values[0], (8 + len(raw)) << 16) + raw)
        elif name == "bind":
            if self.objects[values[-1]] == "wl_shm":
                self.send(values[-1], 0, 0)
                self.send(values[-1], 0, 1)
            elif self.objects[values[-1]] == "xdg_wm_base":
                self.shell = values[-1]
        elif interface == "wl_surface":
            self.surface_request(name, target, values)
        elif name == "get_xdg_surface":
            self.xdg_surface = values[0]
        elif name == "get_toplevel":
            self.toplevel = values[0]
        elif name == "pong":
            self.longest_silence = max(self.longest_silence, time.monotonic() - self.ping_sent)
            self.ping_sent = None
        if name == "destroy":
            self.forget(target)

    def surface_request(self, name, surface, values):
        if name == "frame":
            self.pending.setdefault(surface, []).append(values[0])
        elif name == "attach":
            self.surface_buffers.setdefault(surface, []).append(values[0])
        elif name == "commit":
            self.committed += self.pending.pop(surface, [])
            buffers = self.surface_buffers.get(surface, [])
            if buffers:
                self.frames += 1
                self.releases += buffers[:-1]    # a real desktop keeps the newest one
                self.surface_buffers[surface] = buffers[-1:]
            elif self.toplevel:
                self.configure()

    def forget(self, number):
        self.objects.pop(number, None)
        self.send(1, 1, number)

    def draw_tick(self):
        for buffer in self.releases:
            if self.objects.get(buffer) == "wl_buffer":
                self.send(buffer, 0)
        self.releases = []
        if self.visible:
            for callback in self.committed:
                self.send(callback, 0, int(time.monotonic() * 1000) & 0xFFFFFFFF)
                self.forget(callback)
            self.committed = []

    def read(self):
        data, controls, _, _ = self.connection.recvmsg(65536, socket.CMSG_SPACE(28 * 4))
        for _, _, raw in controls:
            for descriptor in array.array("i", raw[:len(raw) // 4 * 4]):
                os.close(descriptor)
        if not data:
            raise ConnectionError("the program closed its connection")
        self.buffered += data
        while len(self.buffered) >= 8:
            target, second = struct.unpack_from("<II", self.buffered)
            if len(self.buffered) < second >> 16:
                return
            body, self.buffered = self.buffered[8:second >> 16], self.buffered[second >> 16:]
            self.handle(target, second & 0xFFFF, body)

    def run_for(self, seconds, until=lambda: False):
        """Frames drawn and whether every question was answered in time."""
        end, first, next_ping = time.monotonic() + seconds, self.frames, 0
        answered = True
        while time.monotonic() < end and not until():
            if select.select([self.connection], [], [], FRAME_SECONDS)[0]:
                self.read()
            self.draw_tick()
            now = time.monotonic()
            if self.shell and self.ping_sent is None and now >= next_ping:
                self.ping_sent, next_ping = now, now + PING_EVERY
                self.send(self.shell, 0, self.next_serial())
            if self.ping_sent and now - self.ping_sent > ANSWER_WITHIN:
                answered = False
        return self.frames - first, answered


def test(program, suspends):
    folder = tempfile.mkdtemp(prefix="pretend-desktop-")
    listener = socket.socket(socket.AF_UNIX)
    listener.bind(f"{folder}/wayland")
    listener.listen(1)
    listener.settimeout(START_SECONDS)
    environment = {**os.environ, "WAYLAND_DISPLAY": f"{folder}/wayland", "XDG_STATE_HOME": folder,
                   "LIBGL_ALWAYS_SOFTWARE": "1", "PREVIEW_STAY": "1",
                   "__EGL_VENDOR_LIBRARY_FILENAMES": "/usr/share/glvnd/egl_vendor.d/50_mesa.json"}
    environment.pop("DISPLAY", None)
    child = subprocess.Popen(program, env=environment)
    good, lines = True, []
    try:
        desktop = Desktop(listener.accept()[0], suspends)
        desktop.run_for(START_SECONDS, until=lambda: desktop.frames > 2)
        steps = [("shown", True, VISIBLE_SECONDS), ("hidden", False, HIDDEN_SECONDS), ("shown again", True, VISIBLE_SECONDS)]
        for name, visible, seconds in steps:
            desktop.show(visible)
            frames, answered = desktop.run_for(seconds)
            ok = answered and (frames > 1 if visible else frames < 30)
            good = good and ok
            lines.append(f"{'PASS' if ok else 'FAIL'}  {name}: {frames} frames, "
                         f"{'answers' if answered else 'DOES NOT ANSWER'}")
        lines.append(f"      longest wait for an answer: {desktop.longest_silence * 1000:.0f} ms")
    finally:
        child.kill()
        child.wait()
        listener.close()
        subprocess.run(["rm", "-r", folder], check=False)
    return good, lines


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    with ThreadPoolExecutor() as both:
        results = list(both.map(lambda suspends: test(sys.argv[1:], suspends), (False, True)))
    for title, (_, lines) in zip(("hidden without being told:", "hidden, and told so:"), results):
        print(title, *lines, sep="\n")
    sys.exit(0 if all(good for good, _ in results) else 1)
