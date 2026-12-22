"""Just enough of an MQTT 3.1.1 server for the vendor service to talk to.

It accepts any login, sends everything out at QoS 0 and keeps nothing. It only
ever listens on this machine.
"""

import socket
import struct
import threading

CONNECT, PUBLISH, PUBREL, SUBSCRIBE, UNSUBSCRIBE, PINGREQ, DISCONNECT = 1, 3, 6, 8, 10, 12, 14


def encode(first_byte: int, body: bytes) -> bytes:
    """Add the fixed header: type byte, then the length in 7-bit pieces."""
    header = bytearray([first_byte])
    length = len(body)
    while True:
        piece, length = length % 128, length // 128
        header.append(piece + (128 if length else 0))
        if not length:
            return bytes(header) + body


def read_packet(stream):
    """Return (type, flags, body), or None when the other side has gone."""
    first = stream.read(1)
    if not first:
        return None
    length, factor = 0, 1
    while True:
        piece = stream.read(1)
        if not piece:
            return None
        length += (piece[0] & 127) * factor
        factor *= 128
        if not piece[0] & 128:
            break
    return first[0] >> 4, first[0] & 15, stream.read(length)


class Broker:
    def __init__(self, port: int, on_publish):
        self.on_publish = on_publish
        self.subscribers = {}  # connection -> set of topics
        self.lock = threading.Lock()
        self.events = []  # connects, subscriptions and drops, for the report
        self.server = socket.create_server(("127.0.0.1", port))
        self.port = self.server.getsockname()[1]
        threading.Thread(target=self._accept, daemon=True).start()

    def close(self):
        self.server.close()

    def topics(self) -> set:
        """Every topic that some client is currently listening to."""
        with self.lock:
            return set().union(*self.subscribers.values()) if self.subscribers else set()

    def publish(self, topic: str, payload: bytes):
        data = encode(0x30, struct.pack(">H", len(topic.encode())) + topic.encode() + payload)
        with self.lock:
            for connection, wanted in self.subscribers.items():
                if topic in wanted:
                    connection.sendall(data)

    def _send(self, connection, data: bytes):
        with self.lock:
            connection.sendall(data)

    def _accept(self):
        while True:
            try:
                connection, _ = self.server.accept()
            except OSError:
                return
            threading.Thread(target=self._serve, args=(connection,), daemon=True).start()

    def _serve(self, connection):
        reason = "closed by the client"
        with connection, connection.makefile("rb") as stream:
            try:
                while True:
                    packet = read_packet(stream)
                    if packet is None or packet[0] == DISCONNECT:
                        break
                    self._handle(connection, *packet)
            except OSError as error:
                reason = str(error)
        with self.lock:
            topics = self.subscribers.pop(connection, set())
        self.events.append(f"a client left ({reason}), it listened to {sorted(topics)}")

    def _handle(self, connection, kind, flags, body):
        if kind == CONNECT:
            self.events.append("a client connected")
            self._send(connection, b"\x20\x02\x00\x00")
        elif kind == PUBLISH:
            self._receive(connection, flags, body)
        elif kind == PUBREL:
            self._send(connection, encode(0x70, body[:2]))
        elif kind == SUBSCRIBE:
            self._subscribe(connection, body)
        elif kind == UNSUBSCRIBE:
            self._send(connection, encode(0xB0, body[:2]))
        elif kind == PINGREQ:
            self._send(connection, b"\xd0\x00")

    def _receive(self, connection, flags, body):
        quality = (flags >> 1) & 3
        end = 2 + struct.unpack(">H", body[:2])[0]
        topic = body[2:end].decode(errors="replace")
        if quality:
            answer = 0x40 if quality == 1 else 0x50
            self._send(connection, encode(answer, body[end:end + 2]))
            end += 2
        self.on_publish(topic, body[end:])
        self.publish(topic, body[end:])

    def _subscribe(self, connection, body):
        position, granted, topics = 2, bytearray(), set()
        while position < len(body):
            length = struct.unpack(">H", body[position:position + 2])[0]
            topics.add(body[position + 2:position + 2 + length].decode(errors="replace"))
            position += 3 + length
            granted.append(0)
        self.events.append(f"subscribed to {sorted(topics)}")
        self._send(connection, encode(0x90, body[:2] + bytes(granted)))
        with self.lock:
            self.subscribers.setdefault(connection, set()).update(topics)
