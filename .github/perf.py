"""Measures what the engine costs, on Windows: processor per thread, memory and lost frames.

Usage: perf.py idle|scaled|busy|long ROLLBACK.EXE [LABEL]
  idle  nothing else runs
  scaled  the same, with clips smaller than the screen
  busy  other programs keep every core busy, as a heavy game does
  long  a buffer of 5 minutes for 17 minutes, with three clips saved
"""

import ctypes
import multiprocessing
import os
import re
import subprocess
import sys
import time
from ctypes import wintypes
from pathlib import Path

HERE = Path(__file__).resolve().parent
DATA = Path(os.environ["LOCALAPPDATA"]) / "Rollback"
LOG = DATA / "logs" / "engine.log"
# In percent of a core. Measured at 0.1 on a GitHub machine.
OWN_LOOP_MAX = 1.0
kernel = ctypes.WinDLL("kernel32", use_last_error=True)
kernel.OpenThread.restype = kernel.OpenProcess.restype = kernel.CreateToolhelp32Snapshot.restype = wintypes.HANDLE


class ThreadEntry(ctypes.Structure):
    _fields_ = [(name, wintypes.DWORD) for name in ("size", "usage", "thread", "process", "priority", "delta", "flags")]


class Memory(ctypes.Structure):
    _fields_ = [("size", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
        (name, ctypes.c_size_t) for name in ("peak_set", "working_set", "a", "b", "c", "d", "pagefile", "peak", "private")]


def seconds(read, handle):
    times = [wintypes.FILETIME() for _ in range(4)]
    read(wintypes.HANDLE(handle), *map(ctypes.byref, times))
    return sum((time.dwHighDateTime << 32 | time.dwLowDateTime) / 1e7 for time in times[2:])


def threads(process):
    """Processor time of each thread, by name."""
    snapshot = wintypes.HANDLE(kernel.CreateToolhelp32Snapshot(4, 0))
    entry = ThreadEntry(size=ctypes.sizeof(ThreadEntry))
    found = {}
    more = kernel.Thread32First(snapshot, ctypes.byref(entry))
    while more:
        if entry.process == process:
            handle = kernel.OpenThread(0x800, False, entry.thread)
            if handle:
                name = wintypes.LPWSTR()
                kernel.GetThreadDescription(wintypes.HANDLE(handle), ctypes.byref(name))
                found[entry.thread] = (name.value or "unnamed", seconds(kernel.GetThreadTimes, handle))
                kernel.CloseHandle(wintypes.HANDLE(handle))
        more = kernel.Thread32Next(snapshot, ctypes.byref(entry))
    kernel.CloseHandle(snapshot)
    return found


def private_mb(handle):
    memory = Memory(size=ctypes.sizeof(Memory))
    kernel.K32GetProcessMemoryInfo(wintypes.HANDLE(handle), ctypes.byref(memory), memory.size)
    return memory.private / 2**20


def log_has(text, count=1, timeout=120):
    for _ in range(timeout * 2):
        if LOG.exists() and LOG.read_text("utf-8", "replace").count(text) >= count:
            return
        time.sleep(0.5)
    print(LOG.read_text("utf-8", "replace"))
    sys.exit(f"Never logged: {text}")


def script(name, *args):
    subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", HERE / name, *args], check=True)


class Engine:
    def __init__(self, program, settings):
        DATA.mkdir(parents=True, exist_ok=True)
        LOG.unlink(missing_ok=True)
        (DATA / "config.toml").write_text(settings)
        self.process = subprocess.Popen([program, "--background"], stdin=subprocess.DEVNULL)
        log_has("Press F8")
        # The start itself is not what a game feels.
        time.sleep(8)

    def measure(self, duration):
        handle = self.process._handle
        whole, parts, start = seconds(kernel.GetProcessTimes, handle), threads(self.process.pid), time.monotonic()
        time.sleep(duration)
        elapsed = time.monotonic() - start
        used = {}
        for thread, (name, now) in threads(self.process.pid).items():
            # The first thread has no name.
            before = parts.get(thread, (name, 0))[1]
            used[name] = used.get(name, 0) + (now - before) / elapsed * 100
        total = (seconds(kernel.GetProcessTimes, handle) - whole) / elapsed * 100
        return total, sorted(used.items(), key=lambda item: -item[1])

    def losses(self):
        found = re.findall(r"(\d+) frames late, (\d+) refused by the encoder, of (\d+)", LOG.read_text("utf-8", "replace"))
        return [tuple(map(int, line)) for line in found]

    def quit(self):
        script("window-message.ps1", "0x10")
        self.process.wait(60)


def spin(counter, stop):
    while not stop.value:
        total = 0
        for number in range(20000):
            total += number * number
        counter.value += 1


class Load:
    def __init__(self):
        self.stop = multiprocessing.Value("b", False)
        self.counters = [multiprocessing.Value("q", 0) for _ in range(os.cpu_count())]
        for counter in self.counters:
            multiprocessing.Process(target=spin, args=(counter, self.stop), daemon=True).start()
        time.sleep(3)

    def rate(self, duration, work=None):
        before, start = sum(c.value for c in self.counters), time.monotonic()
        result = work() if work else time.sleep(duration)
        return (sum(c.value for c in self.counters) - before) / (time.monotonic() - start), result


def report(label, total, parts):
    cores = os.cpu_count()
    print(f"{label}: {total:.1f} % of a core, {total / cores:.2f} % of {cores} cores")
    print("   " + ", ".join(f"{name} {used:.2f}" for name, used in parts if used >= 0.02), flush=True)


def main():
    scenario, program = sys.argv[1], str(Path(sys.argv[2]).resolve())
    label = f"{scenario}, {sys.argv[3] if len(sys.argv) > 3 else Path(program).stem}"
    picture = subprocess.Popen(
        ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(HERE / "moving-window.ps1")])
    time.sleep(5)
    try:
        if scenario in ("idle", "scaled"):
            engine = Engine(program, "clip_seconds = 60\n" + ("resolution = 720\n" if scenario == "scaled" else ""))
            total, parts = engine.measure(40)
            report(label, total, parts)
            print(f"   memory {private_mb(engine.process._handle):.0f} MB, lost (late, refused, of): {engine.losses()}")
            engine.quit()
            # Rollback's own loop, the only part that a GPU does not change.
            if dict(parts).get("main", 0) > OWN_LOOP_MAX:
                sys.exit("Rollback's own loop takes too much of the processor")
        elif scenario == "busy":
            load = Load()
            alone, _ = load.rate(15)
            # Small pictures: the encoder of a gaming PC is not on the processor.
            engine = Engine(program, "clip_seconds = 60\nresolution = 240\n")
            shared, (total, parts) = load.rate(40, lambda: engine.measure(40))
            load.stop.value = True
            report(label, total, parts)
            print(f"   other programs slowed by {100 * (1 - shared / alone):.1f} %, "
                  f"lost (late, refused, of): {engine.losses()}")
            engine.quit()
        else:
            engine = Engine(program, "clip_seconds = 300\nresolution = 720\n")
            for minute in range(1, 18):
                time.sleep(60)
                print(f"{label}, minute {minute}: {private_mb(engine.process._handle):.0f} MB, "
                      f"{len(threads(engine.process.pid))} threads", flush=True)
                if minute in (6, 11, 16):
                    script("key.ps1", "0x77")
            log_has("Saved", 3)
            report(label, *engine.measure(30))
            print(f"   lost (late, refused, of): {engine.losses()}")
            print("\n".join(line for line in LOG.read_text("utf-8").splitlines() if "Saved" in line or "Since the" in line))
            engine.quit()
    finally:
        picture.kill()


if __name__ == "__main__":
    main()
