"""Sends real pointer and keyboard input to the KWin session on the current private bus, through
the compositor's own libei interface, so it takes the same path as a physical device.

Usage: input.py ACTION...   where ACTION is click:X,Y or wheel:X,Y,NOTCHES or key:EVDEV_CODE or
sleep:SECONDS
"""

import ctypes
import os
import select
import sys
import time

from gi.repository import Gio, GLib

# Capabilities and event types from libei.h.
POINTER, POINTER_ABSOLUTE, KEYBOARD, SCROLL, BUTTON = 1 << 0, 1 << 1, 1 << 2, 1 << 4, 1 << 5
EVERY_DEVICE = 63  # KWin leaves the keyboard out when asked for less.
SEAT_ADDED, DEVICE_RESUMED = 3, 8
BTN_LEFT = 0x110

if os.environ.get("WAYLAND_DISPLAY") != "bloodrune-test":
    sys.exit("input.py: refusing to send input outside the test compositor")

ei = ctypes.CDLL("libei.so.1")
PTR, INT, U32, F64 = ctypes.c_void_p, ctypes.c_int, ctypes.c_uint32, ctypes.c_double
for name, result, *args in [
    ("ei_new_sender", PTR, PTR),
    ("ei_setup_backend_fd", INT, PTR, INT),
    ("ei_get_fd", INT, PTR),
    ("ei_dispatch", None, PTR),
    ("ei_get_event", PTR, PTR),
    ("ei_event_get_type", INT, PTR),
    ("ei_event_unref", PTR, PTR),
    ("ei_event_get_seat", PTR, PTR),
    ("ei_event_get_device", PTR, PTR),
    ("ei_device_ref", PTR, PTR),
    ("ei_device_has_capability", ctypes.c_bool, PTR, INT),
    ("ei_device_start_emulating", None, PTR, U32),
    ("ei_device_pointer_motion_absolute", None, PTR, F64, F64),
    ("ei_device_button_button", None, PTR, U32, ctypes.c_bool),
    ("ei_device_scroll_discrete", None, PTR, ctypes.c_int32, ctypes.c_int32),
    ("ei_device_keyboard_key", None, PTR, U32, ctypes.c_bool),
    ("ei_device_frame", None, PTR, ctypes.c_uint64),
]:
    getattr(ei, name).restype, getattr(ei, name).argtypes = result, args

bus = Gio.bus_get_sync(Gio.BusType.SESSION)
reply, fds = bus.call_with_unix_fd_list_sync(
    "org.kde.KWin", "/org/kde/KWin/EIS/RemoteDesktop", "org.kde.KWin.EIS.RemoteDesktop",
    "connectToEIS", GLib.Variant("(i)", (EVERY_DEVICE,)),
    None, Gio.DBusCallFlags.NONE, 5000, None, None,
)
context = ei.ei_new_sender(None)
if ei.ei_setup_backend_fd(context, fds.get(reply.unpack()[0])) != 0:
    sys.exit("input.py: cannot connect to the compositor's input interface")

pointer = keyboard = None
deadline = time.monotonic() + 5
while not (pointer and keyboard):
    if time.monotonic() > deadline:
        sys.exit("input.py: the compositor offered no pointer and keyboard")
    select.select([ei.ei_get_fd(context)], [], [], 0.2)
    ei.ei_dispatch(context)
    while event := ei.ei_get_event(context):
        kind = ei.ei_event_get_type(event)
        if kind == SEAT_ADDED:
            # Variadic, ends with NULL.
            ei.ei_seat_bind_capabilities(
                PTR(ei.ei_event_get_seat(event)),
                INT(POINTER), INT(POINTER_ABSOLUTE), INT(KEYBOARD), INT(SCROLL), INT(BUTTON),
                PTR(None))
        elif kind == DEVICE_RESUMED:
            device = ei.ei_device_ref(ei.ei_event_get_device(event))
            if ei.ei_device_has_capability(device, POINTER_ABSOLUTE):
                pointer = device
            if ei.ei_device_has_capability(device, KEYBOARD):
                keyboard = device
        # Releasing a sync event is what answers it, so the handshake stalls without this.
        ei.ei_event_unref(event)
for device in {pointer, keyboard}:
    ei.ei_device_start_emulating(device, 1)


def send(device, call, *args):
    call(device, *args)
    ei.ei_device_frame(device, time.monotonic_ns() // 1000)
    ei.ei_dispatch(context)
    time.sleep(0.03)


for action in sys.argv[1:]:
    kind, _, value = action.partition(":")
    if kind == "click":
        send(pointer, ei.ei_device_pointer_motion_absolute, *map(float, value.split(",")))
        send(pointer, ei.ei_device_button_button, BTN_LEFT, True)
        send(pointer, ei.ei_device_button_button, BTN_LEFT, False)
    elif kind == "wheel":
        x, y, notches = map(float, value.split(","))
        send(pointer, ei.ei_device_pointer_motion_absolute, x, y)
        # One notch is 120.
        send(pointer, ei.ei_device_scroll_discrete, 0, int(notches * 120))
    elif kind == "key":
        send(keyboard, ei.ei_device_keyboard_key, int(value), True)
        send(keyboard, ei.ei_device_keyboard_key, int(value), False)
    elif kind == "sleep":
        time.sleep(float(value))
    else:
        sys.exit(f"input.py: unknown action {action}")
