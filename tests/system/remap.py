"""A keyboard whose A key Input Remapper changes into B, for hardware.sh.
Usage, as root in the virtual machine (it has python-evdev for Input Remapper):
    remap.py settings <account>  writes that change in the account's settings
    remap.py press               plugs the keyboard in, presses A and waits for
                                 the B, ends with an error when none came
"""
import json
import pwd
import select
import shutil
import sys
import time
from pathlib import Path

from evdev import InputDevice, UInput, ecodes, list_devices

NAME = "Test keyboard"


def settings(account):
    user = pwd.getpwnam(account)
    folder = Path(user.pw_dir, ".config/input-remapper-2")
    preset = folder / "presets" / NAME / "test.json"
    preset.parent.mkdir(parents=True)
    (folder / "config.json").write_text(json.dumps({"version": "2.2.1", "autoload": {NAME: "test"}}))
    key = {"type": ecodes.EV_KEY, "code": ecodes.KEY_A}
    preset.write_text(json.dumps([{"input_combination": [key], "target_uinput": "keyboard", "output_symbol": "KEY_B"}]))
    for path in (folder, *folder.rglob("*")):
        shutil.chown(path, user.pw_uid, user.pw_gid)


def press():
    limit = time.monotonic() + 30
    with UInput({ecodes.EV_KEY: list(range(1, 128))}, name=NAME, phys="test/input0") as keyboard:
        while time.monotonic() < limit:
            # (where Input Remapper types the changed keys, once it has some)
            typed = [device for device in map(InputDevice, list_devices()) if device.name == "input-remapper keyboard"]
            for value in (1, 0):
                keyboard.write(ecodes.EV_KEY, ecodes.KEY_A, value)
                keyboard.syn()
                time.sleep(0.05)
            for device in select.select(typed, [], [], 1)[0]:
                keys = {event.code for event in device.read() if event.type == ecodes.EV_KEY}
                print("Came out:", [ecodes.KEY[key] for key in keys])
                sys.exit(keys != {ecodes.KEY_B})
    sys.exit("No changed key in 30 s")


if sys.argv[1] == "settings":
    settings(sys.argv[2])
else:
    press()
