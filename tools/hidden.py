"""Runs a command on a desktop of its own that no monitor shows: python tools/hidden.py command arguments...
Everything it starts stays there too, so the windows of the test copies do not get in the way."""
import ctypes, subprocess, sys
from ctypes import wintypes as w

user, kernel = ctypes.windll.user32, ctypes.windll.kernel32
user.CreateDesktopW.restype = w.HANDLE
NAME = "RustifyTests"


class Startup(ctypes.Structure):
    _fields_ = [("cb", w.DWORD), ("reserved", w.LPWSTR), ("desktop", w.LPWSTR), ("title", w.LPWSTR), ("numbers", w.DWORD * 7), ("flags", w.DWORD), ("show", w.WORD), ("more", w.WORD), ("bytes", ctypes.c_void_p), ("handles", w.HANDLE * 3)]


class Process(ctypes.Structure): _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("id", w.DWORD), ("thread_id", w.DWORD)]


desktop = user.CreateDesktopW(NAME, None, None, 0, 0x10000000, None)  # GENERIC_ALL
if not desktop: raise SystemExit(f"no desktop: {kernel.GetLastError()}")
start, made = Startup(), Process()
start.cb, start.desktop, start.flags = ctypes.sizeof(start), NAME, 0x100  # STARTF_USESTDHANDLES
kernel.GetStdHandle.restype = w.HANDLE
start.handles[:] = [kernel.GetStdHandle(n & 0xffffffff) for n in (-10, -11, -12)]
for handle in start.handles: kernel.SetHandleInformation(w.HANDLE(handle), 1, 1)
if not kernel.CreateProcessW(None, ctypes.create_unicode_buffer(subprocess.list2cmdline(sys.argv[1:])), None, None, True, 0x08000000, None, None, ctypes.byref(start), ctypes.byref(made)):  # CREATE_NO_WINDOW
    raise SystemExit(f"did not start: {kernel.GetLastError()}")
kernel.WaitForSingleObject(w.HANDLE(made.process), 0xffffffff)
code = w.DWORD(); kernel.GetExitCodeProcess(w.HANDLE(made.process), ctypes.byref(code))
sys.exit(code.value)
