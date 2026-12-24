"""A phone that is not there: tries how the client shows and steers another device, without an account.

    cargo build --profile quick --features demo
    python tools/phone.py [folder for the pictures]
"""
import json, os, subprocess, sys, tempfile, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = sys.argv[1] if len(sys.argv) > 1 else tempfile.mkdtemp()
last = (None, False, 0)  # what was told last: its number, whether it plays, and where
asked, gone, volume, there, at, silent = [], False, 40, None, None, False  # silent: takes everything and plays nothing; at: when its song has begun; there: the song that Spotify itself names


def song(n): return {"uri": f"demo:{n}", "name": f"Song {n}", "duration_ms": 200000}


class Spotify(BaseHTTPRequestHandler):
    def answer(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode()
        path, code, out = self.path, 204, b""
        if path == "/api/token": code, out = 200, json.dumps({"access_token": "a", "expires_in": 3600}).encode()
        elif path == "/me/player/devices": code, out = 200, json.dumps({"devices": [{"id": "pc", "name": "Rustify", "type": "Computer", "is_active": False, "supports_volume": True, "volume_percent": 100}, {"id": "ph", "name": "iPhone", "type": "Smartphone", "is_active": not gone, "supports_volume": volume is not None, "volume_percent": volume}]}).encode()
        elif path == "/me/player":
            now = there if there is not None else last[0]
            if now is not None and not silent: code, out = 200, json.dumps({"device": {"id": "ph"}, "is_playing": there is not None or last[1], "progress_ms": (30000 if there is not None else last[2]) if at is None else int((time.time() - at) * 1000), "item": song(now), "context": {"uri": "demo"}}).encode()
        elif path.startswith("/me/player"):
            asked.append(f"{self.command} {path.split('device_id=')[0]}{'HERE' if 'device_id=' in path else ''} {body}".strip())
            if gone and "device_id=" not in path: code = 404
        self.send_response(code); self.send_header("Content-Length", str(len(out))); self.end_headers(); self.wfile.write(out)
    do_GET = do_PUT = do_POST = do_DELETE = answer
    def log_message(self, *a): pass


server = ThreadingHTTPServer(("127.0.0.1", 0), Spotify)
threading.Thread(target=server.serve_forever, daemon=True).start()
data = tempfile.mkdtemp()
env = dict(os.environ, TEMP=data, TMP=data, RUSTIFY_NAME="RustifyTest", RUSTIFY_API=f"http://127.0.0.1:{server.server_port}")
news = os.path.join(tempfile.mkdtemp(), "news.txt")


def tell(kind, **more):
    with open(news, "a", encoding="utf-8") as f: f.write(json.dumps({"type": kind, **more}) + "\n")
    time.sleep(0.4)


def plays(n, ms, playing=True, active=False):
    global last
    last = (n, playing, ms)
    tell("playback_state", status="playing" if playing else "paused", item={"uri": f"demo:{n}", "decorations": {"identity": {"name": f"Song {n}"}, "playback": {"duration_ms": 200000}}}, context={"uri": "demo"},
         position={"position_ms": ms, "timestamp_ms": time.time() * 1000, "speed": 1.0 if playing else 0.0}, volume=100, is_active=active, options={"shuffle": False, "repeat": "off"})


def press(*steps): subprocess.run([sys.executable, os.path.join(ROOT, "tools/press.py"), *steps], env=env, check=True); time.sleep(0.5)


failed = 0
def expect(what, wanted):
    global failed
    good = asked == wanted
    failed += not good
    print("ok  " if good else "BAD ", what, "" if good else f"\n     wanted {wanted}\n     got    {asked}")
    asked.clear()


app = subprocess.Popen([os.path.join(ROOT, "target/quick/rustify.exe"), "--sing", "--hear", news], env=env)
try:
    time.sleep(1.5)
    plays(3, 60000, playing=False); expect("a phone that is still changes nothing", [])
    press(f"shot:{OUT}/1.png")
    plays(5, 60000); time.sleep(0.6)
    press(f"shot:{OUT}/2.png"); expect("the phone plays", [])
    press("click:690,370"); expect("pause", ["PUT /me/player/pause"])
    plays(5, 61000, playing=False); press("click:690,370"); expect("play", ["PUT /me/player/play"])
    plays(5, 61000); press("click:738,370"); expect("next", ["POST /me/player/next"])
    plays(6, 1000); press("click:643,370"); expect("back", ["POST /me/player/previous"])
    plays(5, 50000); press("click:643,370"); expect("to the beginning", ["PUT /me/player/seek?position_ms=0"])
    press("click:602,370"); expect("shuffle", ["PUT /me/player/shuffle?state=true"])
    press("drag:680,417,700,417"); press("wait:0.5"); expect("volume, once", ["PUT /me/player/volume?volume_percent=53"])
    press("double:200,726"); expect("a song of the list starts on the phone", ['PUT /me/player/play {"context_uri":"demo","offset":{"uri":"demo:2"},"position_ms":0}'])
    plays(2, 0); press("click:690,441", "wait:0.6", f"shot:{OUT}/3.png"); press("click:530,418"); press("click:530,418", "wait:1", f"shot:{OUT}/4.png"); press("click:32,32", "wait:0.6")
    tell("queue_changed", upcoming=[{"source": "context", "item": {"uri": f"demo:{n}", "decorations": {"identity": {"name": f"Song {n}"}, "playback": {"duration_ms": 200000}}}} for n in (4, 5)])
    press("click:738,370", f"shot:{OUT}/6.png"); expect("next, and Soloist stays silent: 6.png shows Снег в наушниках", ["POST /me/player/next"])
    plays(2, 90000); press("wait:0.6", f"shot:{OUT}/7.png"); there = 7; press("click:738,370"); asked.clear(); time.sleep(2.5); press(f"shot:{OUT}/8.png")  # 7: an old message changes nothing; 8: Spotify names another song than the queue, Neon Garden
    there = None; plays(2, 0); tell("track_changed", item={"uri": "demo:2"}); plays(2, 0)
    cuts = os.path.join(data, "rustify-demo", "cuts"); os.makedirs(cuts, exist_ok=True)
    with open(os.path.join(cuts, "demo_7"), "w") as f: f.write("[[10000,20000]]")
    there, at = 7, time.time() - 6; plays(7, 6000); time.sleep(5.5); expect("a cut part is jumped over there", ["PUT /me/player/seek?position_ms=20000"])
    there, at = None, None; plays(2, 0); there = 5; plays(7, 6000); time.sleep(5.5); expect("no jump in another song", [])
    there = None; plays(2, 0)
    volume = None; tell("device_changed", is_active=False); time.sleep(0.5); asked.clear()
    press("drag:680,417,660,417", "wait:0.5"); expect("the iPhone keeps its volume", [])
    gone = True; plays(7, 61000, playing=False); press("click:690,370"); time.sleep(0.6)
    expect("the phone is gone: it plays here", ["PUT /me/player/play", 'PUT /me/player/play?HERE {"context_uri":"demo","offset":{"uri":"demo:7"},"position_ms":61000}'])
    plays(7, 61000, active=True); time.sleep(0.6); press(f"shot:{OUT}/5.png")
    gone = False; plays(5, 0); time.sleep(0.6); asked.clear(); silent = True; press("double:200,726"); time.sleep(4); silent = False
    begin = '{"context_uri":"demo","offset":{"uri":"demo:2"},"position_ms":0}'; expect("the other one stays silent: it plays here", [f"PUT /me/player/play {begin}", f"PUT /me/player/play?HERE {begin}"])
finally:
    app.kill(); app.wait()
print("failed:", failed); sys.exit(failed > 0)
