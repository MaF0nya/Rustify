"""Picture of the client's own window (never of another program): python tools/shot.py out.png [window class]"""
import ctypes, os, sys, time
from ctypes import wintypes as w
from PIL import Image

user, gdi = ctypes.windll.user32, ctypes.windll.gdi32
user.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
user.FindWindowW.restype = w.HWND
user.GetDC.restype = gdi.CreateCompatibleDC.restype = w.HDC
gdi.CreateCompatibleBitmap.restype = gdi.SelectObject.restype = w.HGDIOBJ


def shot(name=os.environ.get("RUSTIFY_NAME", "Rustify")):
    window = user.FindWindowW(name, None)
    if not window: raise SystemExit(f"no window {name}")
    r = w.RECT(); user.GetClientRect(w.HWND(window), ctypes.byref(r))
    at = w.POINT(); user.ClientToScreen(w.HWND(window), ctypes.byref(at))
    dc = user.GetDC(None); memory = gdi.CreateCompatibleDC(w.HDC(dc)); bitmap = gdi.CreateCompatibleBitmap(w.HDC(dc), r.right, r.bottom)
    gdi.SelectObject(w.HDC(memory), w.HGDIOBJ(bitmap))
    before = time.time(); user.PrintWindow(w.HWND(window), w.HDC(memory), 3); after = time.time()  # only the client area, with DirectComposition
    head = (ctypes.c_uint32 * 10)(40, r.right, ctypes.c_uint32(-r.bottom).value, 1 | 32 << 16)
    pixels = ctypes.create_string_buffer(r.right * r.bottom * 4)
    gdi.GetDIBits(w.HDC(memory), w.HGDIOBJ(bitmap), 0, r.bottom, pixels, head, 0)
    gdi.DeleteObject(w.HGDIOBJ(bitmap)); gdi.DeleteDC(w.HDC(memory)); user.ReleaseDC(None, w.HDC(dc))
    return Image.frombuffer("RGB", (r.right, r.bottom), pixels, "raw", "BGRX", 0, 1), (at.x, at.y), (before, after)


if __name__ == "__main__":
    picture, at, times = shot(*sys.argv[2:3])
    picture.save(sys.argv[1]); print(picture.size, "at", at, f"{(times[1] - times[0]) * 1000:.0f} ms")
