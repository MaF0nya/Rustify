"""Presses in the client's own window without the real mouse: python tools/press.py step step ...
Steps, with places in units of the interface: click:X,Y  double:X,Y  right:X,Y  move:X,Y  wheel:X,Y,STEPS  drag:X,Y,X2,Y2  rdrag:X,Y,X2,Y2 (right button)  rhold: the same without letting go
key:CODE  text:WORDS  wait:SECONDS  shot:FILE  focus  copied (something new is in the clipboard)  close"""
import ctypes, os, sys, time
from ctypes import wintypes as w
import shot

ZOOM = 1.0954451
user = ctypes.windll.user32
user.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
window = user.FindWindowW(os.environ.get("RUSTIFY_NAME", "Rustify"), None)  # a test copy has its own name
if not window: raise SystemExit("no window")
post = lambda message, a=0, b=0: user.PostMessageW(window, message, a, b)


def place(x, y): return int(float(y) * ZOOM) << 16 | int(float(x) * ZOOM)


for step in sys.argv[1:]:
    kind, _, rest = step.partition(":")
    n = rest.split(",")
    if kind in ("click", "double", "right", "move", "drag", "rdrag", "rhold"):
        at = place(n[0], n[1]); post(0x200, 0, at)
        if kind == "click": post(0x201, 1, at); post(0x202, 0, at)
        if kind == "double": post(0x201, 1, at); post(0x202, 0, at); post(0x203, 1, at); post(0x202, 0, at)
        if kind == "right": post(0x204, 2, at); post(0x205, 0, at)
        if kind == "rdrag":
            to = place(n[2], n[3]); post(0x204, 2, at); post(0x200, 2, to); post(0x205, 0, to)
        if kind == "rhold": # until the next `right`
            to = place(n[2], n[3]); post(0x204, 2, at); post(0x200, 2, to)
        if kind == "drag":
            to = place(n[2], n[3]); post(0x201, 1, at); post(0x200, 1, to); post(0x202, 0, to)
    elif kind == "wheel":
        at = place(n[0], n[1]); post(0x200, 0, at); post(0x20A, (int(float(n[2]) * 120) & 0xffff) << 16, 0)
    elif kind == "key": post(0x100, int(rest), 0)
    elif kind == "text":
        units = rest.encode("utf-16-le")
        for i in range(0, len(units), 2): post(0x102, units[i] | units[i + 1] << 8, 0)
    elif kind == "focus": post(0x7)
    elif kind == "copied": post(0x31D)
    elif kind == "wait": time.sleep(float(rest))
    elif kind == "shot": shot.shot()[0].save(rest)
    elif kind == "close": post(0x10)
    else: raise SystemExit(f"unknown step {step}")
    if kind != "wait": time.sleep(0.05)
