"""What the client and its Soloist take now: python tools/memory.py [label]"""
import sys, psutil

total = [0, 0]
for p in psutil.process_iter(["name", "exe"]):
    if p.info["name"] != "rustify.exe" and "Rustify" not in (p.info["exe"] or ""): continue
    m = p.memory_full_info(); total[0] += m.private; total[1] += m.uss
    print(f"{' '.join(sys.argv[1:])} {p.info['name']}: private {m.private / 2**20:.0f} MB, private working set {m.uss / 2**20:.0f} MB, working set {m.rss / 2**20:.0f} MB, threads {p.num_threads()}")
print(f"together: private {total[0] / 2**20:.0f} MB, as in Task Manager {total[1] / 2**20:.0f} MB")
