"""Makes assets/icon-marks.txt from assets/spotify/icons.txt: by these marks a copy finds the same drawings in the Spotify of its own computer.
The drawings themselves belong to Spotify and are not given away. Run it again after tools/icons.mjs."""
import pathlib

folder = pathlib.Path(__file__).parent.parent / "assets"
def mark(path):  # FNV-1a, as in setup.rs
    h = 0xcbf29ce484222325
    for b in path.encode(): h = (h ^ b) * 0x100000001b3 % 2**64
    return f"{h:016x}"
rows = [line.split("\t") for line in (folder / "spotify/icons.txt").read_text("utf-8").splitlines()]
lines = ["\t".join([name, box, rule, mark(path)]) for name, box, rule, path in rows if name != "cart24"]
(folder / "icon-marks.txt").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
print(len(lines), "marks")
