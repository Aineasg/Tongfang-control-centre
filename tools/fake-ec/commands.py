"""The commands the vendor's own window sends, one per step.

A step is (title, topic, message). Values that get written (PL1, fan duties)
are odd, recognisable numbers so they can be spotted in the log.
"""

from dataclasses import dataclass, field
from typing import Callable

FAN_TOPIC = "Fan/Control"
SETTING_TOPIC = "Setting/Control"
BATTERY_TOPIC = "BatteryProtection/Control"

# Setting/Control actions that only need their name (SettingAciton enum).
SETTING_SWITCHES = (
    "WINKEY_LOCK", "WINKEY_UNLOCK", "FNKEY_LOCK", "FNKEY_UNLOCK",
    "TOUCHPAD_OFF", "TOUCHPAD_ON", "NUMPAD_LOCK", "NUMPAD_UNLOCK",
    "COPILOTKEY_LOCK", "COPILOTKEY_UNLOCK", "USB_CHARGER_ON", "USB_CHARGER_OFF",
    "ACRECOVERY_TOGGLE_ON", "ACRECOVERY_TOGGLE_OFF",
    "BATTERYLOGO_TOGGLE_ON", "BATTERYLOGO_TOGGLE_OFF",
    "FN_WITH1_HOTKEY_TOGGLE_ON", "FN_WITH1_HOTKEY_TOGGLE_OFF",
    "LCDOverdrive_ON", "LCDOverdrive_OFF", "LOCALDIMMING_ON", "LOCALDIMMING_OFF",
    "GPU_HOTSWAP_ON", "GPU_HOTSWAP_OFF",
    "DGPU_DIRECT_CONNECT_TOGGLE_ON", "DGPU_DIRECT_CONNECT_TOGGLE_OFF",
    "DGPU_DIRECT_CONNECT_TOGGLE_IGPU",
    "IGPU_ONLY_CONNECT_RB_ON", "IGPU_ONLY_CONNECT_RB_OFF", "IGPU_ONLY_CONNECT_RB_AUTO",
    "DEEPSLEEP_OFF", "Uni_ON", "Uni_OFF", "Omni_ON", "Omni_OFF",
)


def fan(action: str, **fields) -> dict:
    return dict({"Action": action}, **fields)


def curve(table_name: str, side: str, first_duty: int) -> dict:
    """A fan curve command: 16 duty points, first_duty then up in steps of 2."""
    message = {"Action": "SET_FAN_SPEED_CURVE_SETTING", "Name": table_name, "Type": side}
    for point in range(16):
        message[f"T{point}"] = str(first_duty + 2 * point)
    return message


def mode(name: str) -> dict:
    return {"Action": f"OPERATING_{name}_MODE", "ProfileIndex": 0}


def detail(**fields) -> tuple:
    """One custom-mode setting, titled by what it sets."""
    title = "custom " + ", ".join(f"{key} = {value}" for key, value in fields.items())
    return title, FAN_TOPIC, fan("SET_OPERATING_MODE_DETAIL", **fields)


def custom_steps(table_name: str) -> list:
    """Fan curves and fan boost while in custom mode."""
    respective = fan("SET_FAN_CONTROL_RESPECTIVE", Name=table_name, FanControlRespective=True)
    together = fan("SET_FAN_CONTROL_RESPECTIVE", Name=table_name, FanControlRespective=False)
    restore = fan("RESTORE_FAN_SPEED_CURVE_SETTING", Name=table_name)
    return [
        ("separate CPU and GPU fans", FAN_TOPIC, respective),
        ("CPU fan curve 11..41", FAN_TOPIC, curve(table_name, "CPU", 11)),
        ("GPU fan curve 51..81", FAN_TOPIC, curve(table_name, "GPU", 51)),
        ("custom mode again", FAN_TOPIC, mode("CUSTOM")),
        ("restore default curve", FAN_TOPIC, restore),
        ("fans together again", FAN_TOPIC, together),
        ("fan boost on", FAN_TOPIC, fan("FAN_BOOST_ON")),
        ("fan boost off", FAN_TOPIC, fan("FAN_BOOST_OFF")),
    ]


def detail_steps() -> list:
    """The settings page of custom mode, then back to the defaults."""
    return [
        detail(PL1="66"), detail(PL2="77"), detail(PL4="99"),
        detail(CpuTccOffsetSwitch="1"), detail(CpuTccOffset="7"),
        detail(CpuTccOffsetSwitch="0"),
        detail(FanSwitchSpeedEnabled="1"), detail(FanSwitchSpeed="700"),
        detail(FanSwitchSpeedEnabled="0"),
        detail(CPUPerformanceAndOverClockMenuSwitch_ON="1"),
        detail(CPUPerformanceAndOverClockMenuSwitch_OFF="0"),
        detail(OverClockingSwitch="1"), detail(OverClockingSwitch="0"),
        detail(GpuDynamicBoostSwitch="1"), detail(GpuDynamicBoost="11"),
        detail(GpuConfigurableTGPTarget="101"), detail(GpuCoreClockOffsetOC="15"),
        detail(GpuMemoryClockOffsetOC="25"), detail(GpuDynamicBoostSwitch="0"),
        ("restore custom defaults", FAN_TOPIC, fan("RESTORE_OPERATING_MODE_DETAIL")),
    ]


def other_steps() -> list:
    """Battery protection, keyboard and screen switches."""
    result = [("smart balance on", FAN_TOPIC, fan("SET_BALANCE_SMART", SmartBalanceSwitch=1)),
              ("smart balance off", FAN_TOPIC, fan("SET_BALANCE_SMART", SmartBalanceSwitch=0))]
    for name in ("HEALTHYMODE", "BALANCEDMODE", "PERFORMANCEDMODE"):
        result.append((f"battery {name}", BATTERY_TOPIC, {"Action": name}))
    for name in SETTING_SWITCHES:
        result.append((name, SETTING_TOPIC, {"Action": name}))
    for name in ("PowerLight_ON", "PowerLight_Brightness", "PowerLight_OFF"):
        result.append((name, SETTING_TOPIC, {"Action": name, "Brightness": 33}))
    result.append(("keyboard light timer 7 min", SETTING_TOPIC,
                   {"Action": "KEYBOARD_LIGHTBAR_TIMER_ON", "Mins": 7}))
    result.append(("keyboard light timer off", SETTING_TOPIC,
                   {"Action": "KEYBOARD_LIGHTBAR_TIMER_OFF"}))
    return result


@dataclass
class Group:
    """Steps that share one freshly started service."""
    name: str
    steps: Callable  # takes the fan table name
    prelude: list = field(default_factory=list)
    # Launch twice, so the vendor's fan tables are in place for the second one.
    saved_tables: bool = False


ENTER_CUSTOM = [("enter CUSTOM mode", FAN_TOPIC, mode("CUSTOM"))]
ASK_CURVE = ("ask for fan curve", FAN_TOPIC, fan("GET_FAN_SPEED_CURVE_SETTING"))


def one_mode(name: str) -> Group:
    """The service only acts on the first ready-made mode, so each starts fresh."""
    return Group(f"{name} mode", lambda table: [
        (f"{name} mode", FAN_TOPIC, mode(name)),
        ("fan boost on", FAN_TOPIC, fan("FAN_BOOST_ON")),
        ("fan boost off", FAN_TOPIC, fan("FAN_BOOST_OFF")),
    ])


def from_custom(name: str) -> Group:
    """A ready-made mode entered from custom mode, as a user would switch."""
    return Group(f"custom then {name}", lambda table: [(f"{name} mode", FAN_TOPIC, mode(name))],
                 ENTER_CUSTOM)


def saved_table_steps(table_name: str) -> list:
    """Custom mode with a real table: enter, edit a curve, leave."""
    return [
        ASK_CURVE,
        ("enter CUSTOM mode", FAN_TOPIC, mode("CUSTOM")),
        ("ask for fan curve again", FAN_TOPIC, fan("GET_FAN_SPEED_CURVE_SETTING")),
        ("CPU fan curve 11..41", FAN_TOPIC, curve(table_name, "CPU", 11)),
        ("custom mode once more", FAN_TOPIC, mode("CUSTOM")),
        ("GAMING mode", FAN_TOPIC, mode("GAMING")),
    ]


GROUPS = [
    Group("custom with saved table", saved_table_steps, saved_tables=True),
    from_custom("GAMING"),
    from_custom("OFFICE"),
    from_custom("TURBO"),
    one_mode("OFFICE"),
    one_mode("GAMING"),
    one_mode("TURBO"),
    Group("custom fan curves", lambda table: [ASK_CURVE] + custom_steps(table), ENTER_CUSTOM),
    Group("custom settings", lambda table: detail_steps(), ENTER_CUSTOM),
    Group("other switches", lambda table: other_steps()),
]
