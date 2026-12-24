"""All checks at once, on a desktop that no monitor shows: python tools/check.py
The tests; random presses in eight copies; quick passes of the mouse over the home page, after which nothing may stay lit; the narrow player."""
import ctypes, os, random, subprocess, sys, time
from ctypes import wintypes as w

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__))); PROGRAM = os.path.join(ROOT, "target/quick/rustify.exe")
ZOOM = 1.0954451
KEYS = [8, 9, 13, 27, 32, 33, 34, 35, 36, 37, 38, 39, 40, 46, 122, 65, 70, 76, 77, 81, 83, 90, 112, 114, 0xB3]
VIEWS = [["--sing"], ["--sing", "--friends"], ["--sing", "--english"], ["--sing", "--liked"]] * 2
user = ctypes.windll.user32
user.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
user.SendMessageTimeoutW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM, w.UINT, w.UINT, ctypes.c_void_p]


def start(name, args, **more):
    env = dict(os.environ, RUSTIFY_NAME=name, RUSTIFY_COPIED="0123456789abcdef0123456789abcdef", RUSTIFY_API="http://127.0.0.1:9", **more)
    copy = subprocess.Popen([PROGRAM, *args], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    for _ in range(300):
        time.sleep(.02)
        if window := user.FindWindowW(name, None): time.sleep(.6); return copy, window
    copy.kill(); raise SystemExit(f"no window {args}")


def presses(seed, seconds=8):
    r, args, steps, trace, end = random.Random(f"{seed} {time.time_ns()}"), VIEWS[seed], 0, [], time.time() + seconds
    while time.time() < end:
        copy, window = start(f"RustifyCheck{seed}", args)
        post = lambda message, a=0, b=0: user.PostMessageW(window, message, a, b)
        while time.time() < end and copy.poll() is None:
            q = w.RECT(); user.GetClientRect(window, ctypes.byref(q)); wide, high = max(q.right, 1), max(q.bottom, 1)
            x, y = r.randrange(-5, wide + 5), r.randrange(-5, high + 5)
            if y < 70 and x > wide - 60: continue  # the cross
            at = (y & 0xffff) << 16 | (x & 0xffff); k = r.random(); steps += 1
            if k < .48: post(0x200, 0, at); post(0x201, 1, at); post(0x202, 0, at); done = f"click {x},{y}"
            elif k < .58: post(0x200, 0, at); post(0x204, 2, at); post(0x205, 0, at); done = f"right {x},{y}"
            elif k < .63: post(0x201, 1, at); post(0x202, 0, at); post(0x203, 1, at); post(0x202, 0, at); done = f"double {x},{y}"
            elif k < .73: b = r.randrange(high) << 16 | r.randrange(wide); post(0x200, 0, at); post(0x201, 1, at); post(0x200, 1, at + 9); post(0x200, 1, b); post(0x202, 0, b); done = f"drag {x},{y} {b & 0xffff},{b >> 16}"
            elif k < .80: d = r.choice([-960, -120, 120, 960]); post(0x200, 0, at); post(0x20A, (d & 0xffff) << 16, 0); done = f"wheel {d}"
            elif k < .90: c = r.choice(KEYS); post(0x100, c, 0); post(0x101, c, 0); done = f"key {c}"
            elif k < .96:
                c = r.choice("aЯ1 é😀\u0301ß"); units = c.encode("utf-16-le"); done = f"text {c!r}"
                for i in range(0, len(units), 2): post(0x102, units[i] | units[i + 1] << 8, 0)
            elif k < .985: size = (r.randrange(60, 1500), r.randrange(60, 1300)); user.SetWindowPos(window, 0, 0, 0, *size, 0x16); done = f"size {size}"
            else: post(0x200, 0, at); time.sleep(.15); done = "rest"
            trace.append(done); time.sleep(.012)
            if steps % 40 == 0 and not user.SendMessageTimeoutW(window, 0, 0, 0, 2, 4000, None) and copy.poll() is None:
                copy.kill(); raise SystemExit(f"hangs {args} {trace[-12:]}")
        alive = copy.poll() is None
        if alive: copy.kill()
        words = copy.stderr.read().decode("utf-8", "replace")
        if "drawing:" in words: raise SystemExit(f"cannot draw {args} {words[-300:]} {trace[-12:]}")
        if not alive and copy.returncode: raise SystemExit(f"falls {args} code {copy.returncode} {trace[-12:]} {words[-600:]}")
        copy.wait()
    print(f"presses {' '.join(args)}: {steps} steps")


def light(share, tries=10):
    import shot
    from PIL import ImageChops
    r = random.Random(share); name = f"RustifyLight{share}"
    copy, window = start(name, ["--sing", "--friends", "--no-stars"], RUSTIFY_HOLD="1")
    def move(x, y, *presses):
        at = int(y * ZOOM) << 16 | int(x * ZOOM)
        for message in (0x200, *presses): user.PostMessageW(window, message, 0, at)
    def picture():
        i = shot.shot(name)[0].crop((0, 120, 545, 760)); i.paste((0, 0, 0), (440, 325, 500, 600)); return i  # the minutes go on
    try:
        move(268, 32, 0x201, 0x202); time.sleep(1); move(5, 500); time.sleep(1); clean = picture()
        for n in range(tries):
            right, y = r.random() < .5, 157 + 56 * r.randrange(3)
            if n % 4 == 3: x0, x1, y = r.randrange(60, 400), 466, r.choice([440, 560])  # a friend: the row, then its three dots
            else: x0 = (290 if right else 60) + r.randrange(100); x1 = 488 if right else 232  # a tile, then its button
            move(x0, y); time.sleep(r.choice([.02, .05, .12, .3])); move(x1, y); time.sleep(r.choice([.02, .06, .15, .35])); move(5, 500); time.sleep(.4)
            left = ImageChops.difference(clean, picture()).convert("L").point(lambda v: 255 * (v > 6)).getbbox()
            if left: raise SystemExit(f"stays lit at {left} after {x0},{y} -> {x1},{y}")
        print(f"light {share}: {tries} passes")
    finally: copy.kill(); copy.wait()


def small(_):
    """A maximized window keeps nothing of that as the narrow player: Windows would make it large again when it is moved."""
    copy, window = start("RustifySmall", ["--sing"])
    def size(): q = w.RECT(); user.GetClientRect(window, ctypes.byref(q)); return q.right, q.bottom
    def press(x, y):
        for message in (0x201, 0x202): user.PostMessageW(window, message, 0, int(y * ZOOM) << 16 | int(x * ZOOM))
        time.sleep(.6)
    try:
        user.ShowWindow(window, 3); time.sleep(.6); large = size()
        press(818.4 + large[0] / ZOOM - 960 / ZOOM, 417.9); narrow = size()
        user.ShowWindow(window, 9); time.sleep(.4); moved = size()  # what Windows does with a maximized one that is moved
        press(376, 38); back = size()
        if narrow != (438, 83) or moved != narrow or back != large: raise SystemExit(f"the narrow player: {large} -> {narrow}, moved {moved}, back {back}")
        print("narrow player: fine")
    finally: copy.kill(); copy.wait()


def together(commands):
    running = [subprocess.Popen(c, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace") for c in commands]
    good = True
    for p in running:
        words = p.communicate()[0]; good &= p.returncode == 0
        print(words.strip() if p.returncode or "cargo" not in p.args else [l for l in words.splitlines() if "test result" in l or "Finished" in l][-1].strip())
    return good


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8"); begun = time.time()
    if len(sys.argv) > 1: {"presses": presses, "light": light, "small": small}[sys.argv[1]](int(sys.argv[2])); sys.exit()
    own = [sys.executable, "tools/hidden.py", sys.executable, "tools/check.py"]
    good = together([["cargo", "test"], ["cargo", "build", "--profile", "quick", "--features", "demo"]]) and together([own + ["presses", str(n)] for n in range(8)] + [own + ["light", str(n)] for n in range(4)] + [own + ["small", "0"]])
    print("all good" if good else "SOMETHING IS WRONG", f"in {time.time() - begun:.0f} s"); sys.exit(not good)
