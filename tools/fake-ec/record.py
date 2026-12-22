"""Run inside the box: start the vendor service against the fake EC, send it
the official commands one at a time, and note what it writes after each."""

import json
import subprocess
import time

import commands
import mqtt_broker
from service import WORK, Service

EC_LOG = WORK / "ec.log"
PORT = 13688
SETTLE_SECONDS = 8
# Mode switches rewrite the whole fan table and take longer.
MODE_SETTLE_SECONDS = 20
GROUPS_FILE = WORK / "groups.txt"

messages = []


def on_publish(topic: str, payload: bytes):
    messages.append((time.time(), topic, payload.decode(errors="replace")))


def log_lines() -> list:
    return EC_LOG.read_text(errors="replace").splitlines() if EC_LOG.exists() else []


def table_name() -> str:
    """The fan table the service says is in use, else the custom profile's."""
    for _, topic, payload in reversed(messages):
        if topic == "Fan/Table" and '"Name"' in payload:
            return json.loads(payload).get("Name", "M4T1")
    return "M4T1"


def report_step(report, title: str, lines: list, said: list):
    reads = sum(line.startswith("R ") for line in lines)
    report.write(f"\n=== {title} ({reads} reads)\n")
    for line in lines:
        if not line.startswith("R "):
            report.write(line + "\n")
    for _, topic, payload in said:
        report.write(f"said {topic}: {payload[:300]}\n")
    report.flush()


def run_step(broker, report, title: str, topic: str, message: dict):
    seen_lines, seen_messages = len(log_lines()), len(messages)
    if topic not in broker.topics():
        report.write(f"\nNOBODY IS LISTENING on {topic}\n")
    broker.publish(topic, json.dumps(message).encode())
    is_mode = message.get("Action", "").startswith("OPERATING_")
    time.sleep(MODE_SETTLE_SECONDS if is_mode else SETTLE_SECONDS)
    report_step(report, title, log_lines()[seen_lines:], messages[seen_messages:])


def restart(service, report, group):
    """A fresh service, then whatever puts it back where the group needs it."""
    seen = len(log_lines())
    connected = service.start()
    if group.saved_tables:
        service.stop()
        service.restore_tables()
        seen = len(log_lines())
        connected = service.start(keep_state=True)
    report_step(report, f"service start (listening: {connected})", log_lines()[seen:], [])
    for step in group.prelude:
        run_step(service.broker, report, *step)


def run_group(service, report, group):
    report.write(f"\n######## {group.name}\n")
    restart(service, report, group)
    for step in group.steps(table_name()):
        run_step(service.broker, report, *step)
        if not service.answers():
            report.write(f"\nSTOPPED ANSWERING after: {step[0]}\n")
            restart(service, report, group)


def wanted_groups() -> list:
    """All groups, or only those named (one per line) in groups.txt."""
    if not GROUPS_FILE.exists():
        return commands.GROUPS
    names = GROUPS_FILE.read_text().splitlines()
    return [group for group in commands.GROUPS if group.name in names]


def main():
    broker = mqtt_broker.Broker(PORT, on_publish)
    with open(WORK / "report.txt", "w") as report, open(WORK / "service.log", "w") as output:
        service = Service(broker, messages, output)
        for group in wanted_groups():
            run_group(service, report, group)
        report.write("\n=== message server\n" + "\n".join(broker.events) + "\n")
        service.stop()
        service.holder.kill()


if __name__ == "__main__":
    main()
