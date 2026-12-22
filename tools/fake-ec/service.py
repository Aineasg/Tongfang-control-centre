"""The vendor service as a process: start it clean, ask if it still answers."""

import json
import os
import shutil
import subprocess
import time
from pathlib import Path

WORK = Path("/work")
SERVICE_FOLDER = WORK / "vendor"
STATE_FOLDER = WORK / "prefix/drive_c/ProgramData/ControlCenter"
FAN_TOPIC = "Fan/Control"
# Vendor fan tables to put back after the first launch has blanked them.
SAVED_TABLES = WORK / "tables"
START_TIMEOUT_SECONDS = 180
# The service keeps starting up for a while after it has connected.
STARTUP_SETTLE_SECONDS = 60
ANSWER_TIMEOUT_SECONDS = 10


class Service:
    def __init__(self, broker, messages: list, output):
        self.broker = broker
        self.messages = messages
        self.output = output
        self.process = None
        self.holder = None

    def stop(self):
        if self.process:
            self.process.kill()
            self.process.wait()
            self.process = None
            time.sleep(5)

    def reset_ec(self):
        """Reload the fake EC from its image. One Windows program is kept open
        so Wine stays up and the driver stays loaded."""
        if self.holder:
            self.holder.kill()
            subprocess.run(["wineserver", "-k"], check=False)
            time.sleep(3)
        self.holder = subprocess.Popen(["wine", "cmd", "/c", "pause"], stdin=subprocess.PIPE,
                                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(5)
        subprocess.run(["wine", "sc", "start", "ACPIDriver"], stdout=subprocess.DEVNULL,
                       check=False)
        time.sleep(3)

    def forget(self):
        subprocess.run(["wine", "reg", "delete", r"HKLM\Software\OEM", "/f"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)
        shutil.rmtree(STATE_FOLDER, ignore_errors=True)

    def restore_tables(self):
        shutil.copytree(SAVED_TABLES, SERVICE_FOLDER / "UserFanTables", dirs_exist_ok=True)

    def start(self, keep_state: bool = False) -> bool:
        """A fresh EC and service; unless keep_state, nothing remembered."""
        self.stop()
        self.reset_ec()
        if not keep_state:
            self.forget()
        # hook.dll redirects the service's WMI calls; see hook.cs.
        environment = dict(os.environ, APPDOMAIN_MANAGER_TYPE="Hook.Manager",
                           COMPlus_ZapDisable="1", COMPlus_JITMinOpts="1",
                           APPDOMAIN_MANAGER_ASM="hook, Version=0.0.0.0, "
                           "Culture=neutral, PublicKeyToken=null")
        self.process = subprocess.Popen(["wine", "GCUService.exe"], cwd=SERVICE_FOLDER,
                                        env=environment, stdout=self.output,
                                        stderr=subprocess.STDOUT)
        connected = self._wait_until_listening()
        time.sleep(STARTUP_SETTLE_SECONDS)
        return connected

    def _wait_until_listening(self) -> bool:
        deadline = time.time() + START_TIMEOUT_SECONDS
        while time.time() < deadline and self.process.poll() is None:
            if FAN_TOPIC in self.broker.topics():
                return True
            time.sleep(1)
        return False

    def answers(self) -> bool:
        """Ask for the status and see whether one comes back."""
        seen = len(self.messages)
        self.broker.publish(FAN_TOPIC, json.dumps({"Action": "GETSTATUS"}).encode())
        deadline = time.time() + ANSWER_TIMEOUT_SECONDS
        while time.time() < deadline:
            if any(topic == "Fan/Status" for _, topic, _ in self.messages[seen:]):
                return True
            time.sleep(0.5)
        return False
