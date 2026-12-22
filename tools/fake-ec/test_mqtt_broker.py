"""Checks the stand-in message server with a hand-written client."""

import socket
import struct
import unittest

import mqtt_broker


def packet(kind_and_flags: int, body: bytes) -> bytes:
    return bytes([kind_and_flags, len(body)]) + body


def text(value: str) -> bytes:
    return struct.pack(">H", len(value)) + value.encode()


def connect_packet() -> bytes:
    return packet(0x10, text("MQTT") + bytes([4, 2, 0, 60]) + text("tester"))


class BrokerTest(unittest.TestCase):
    def setUp(self):
        self.received = []
        self.broker = mqtt_broker.Broker(0, lambda topic, payload: self.received.append((topic, payload)))
        self.addCleanup(self.broker.close)
        self.client = socket.create_connection(("127.0.0.1", self.broker.port), timeout=5)
        self.addCleanup(self.client.close)
        self.client.sendall(connect_packet())
        self.assertEqual(self.client.recv(4), b"\x20\x02\x00\x00")

    def test_a_subscriber_gets_what_is_published(self):
        self.client.sendall(packet(0x82, struct.pack(">H", 7) + text("Fan/Control") + b"\x01"))
        self.assertEqual(self.client.recv(5), b"\x90\x03\x00\x07\x00")

        self.broker.publish("Fan/Control", b"{}")

        self.assertEqual(self.client.recv(64), packet(0x30, text("Fan/Control") + b"{}"))

    def test_a_publish_is_acknowledged_and_reported(self):
        self.client.sendall(packet(0x32, text("Fan/Status") + struct.pack(">H", 9) + b"hi"))
        self.assertEqual(self.client.recv(4), b"\x40\x02\x00\x09")
        self.assertEqual(self.received, [("Fan/Status", b"hi")])


if __name__ == "__main__":
    unittest.main()
