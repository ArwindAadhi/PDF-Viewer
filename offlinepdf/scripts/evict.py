"""Takes files out of the Windows file cache, so that the next read comes from the disk. Opening a file without buffering
makes Windows drop its cached pages if no other program has it open. With -t the effect is measured."""
import ctypes, sys, time
from ctypes import wintypes as w
k = ctypes.WinDLL("kernel32", use_last_error=True)
k.CreateFileW.restype = w.HANDLE
def evict(p):
    h = k.CreateFileW(p, 0x80000000, 7, None, 3, 0x20000000, None)
    if h in (None, w.HANDLE(-1).value):
        raise OSError(ctypes.get_last_error(), p)
    k.CloseHandle(w.HANDLE(h))
def read(p):
    t = time.perf_counter()
    with open(p, "rb") as f:
        while f.read(1 << 20): pass
    return (time.perf_counter() - t) * 1000
a = [x for x in sys.argv[1:] if x != "-t"]
for p in a:
    if "-t" in sys.argv:
        read(p); warm = read(p); evict(p); cold = read(p); print(f"{p}: cached {warm:.1f} ms, evicted {cold:.1f} ms")
    evict(p)
