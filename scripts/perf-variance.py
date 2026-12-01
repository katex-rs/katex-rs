"""Compare two existing Windows Criterion executables, without rebuilding them.

Example (from repo root):
    py scripts/perf-variance.py target/maintenance-bench-before.exe target/maintenance-bench-after.exe --out target/variance-rerun
"""
import argparse
import ctypes as C
from ctypes import wintypes as W
import datetime as dt
import json
import os
from pathlib import Path
import platform
import statistics as st
import subprocess
import sys
import tempfile
import time


def api(lib, name, result, *args):
    f = getattr(lib, name)
    f.restype, f.argtypes = result, args
    return f


k = C.WinDLL("kernel32", use_last_error=True)
u64, uptr = C.c_uint64, C.c_size_t
affinity = api(k, "SetProcessAffinityMask", W.BOOL, W.HANDLE, uptr)
proc_times = api(k, "GetProcessTimes", W.BOOL, W.HANDLE, *([C.POINTER(u64)] * 4))
proc_cycles = api(k, "QueryProcessCycleTime", W.BOOL, W.HANDLE, C.POINTER(u64))


class CpuTimes(C.Structure):
    # SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION, single processor group.
    _fields_ = [(s, C.c_int64) for s in ("idle", "kernel", "user", "dpc", "irq")] + [
        ("interrupts", W.ULONG)
    ]


cpu_times = api(C.WinDLL("ntdll"), "NtQuerySystemInformation", C.c_int32,
                W.ULONG, W.LPVOID, W.ULONG, C.POINTER(W.ULONG))


def ok(result):
    if not result:
        raise C.WinError(C.get_last_error())


def reading(proc, cpu):
    stamp = time.perf_counter_ns()
    created, exited, kernel, user, cycles = (u64() for _ in range(5))
    ok(proc_times(proc._handle, *(C.byref(v) for v in (created, exited, kernel, user))))
    ok(proc_cycles(proc._handle, C.byref(cycles)))
    cores = (CpuTimes * os.cpu_count())()
    length = W.ULONG()
    status = cpu_times(8, cores, C.sizeof(cores), C.byref(length))
    if status or length.value < C.sizeof(CpuTimes) * (cpu + 1):
        raise RuntimeError(f"processor accounting unavailable: {status:#x}")
    c = cores[cpu]
    return (stamp, (kernel.value + user.value) * 100, cycles.value,
            (c.kernel + c.user - c.idle) * 100, c.idle * 100)


CASES = {"array": "katex_render/ArrayMode", "nested": "argument_parse/nested"}


def run_one(exe, case, cpu, home):
    # --bench is required for a Criterion executable invoked outside Cargo.
    cmd = [str(exe), "--bench", "--exact", CASES[case], "--noplot", "--warm-up-time", "0.5",
           "--measurement-time", "1.5", "--sample-size", "30", "--nresamples", "2000"]
    with subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
                          env={**os.environ, "CRITERION_HOME": str(home)}) as proc:
        ok(affinity(proc._handle, 1 << cpu))
        begin = end = None
        messages = []
        for line in proc.stderr:
            if ": Collecting " in line:
                begin = reading(proc, cpu)
            elif ": Analyzing" in line:
                end = reading(proc, cpu)
            messages.append(line)
        if proc.wait() or begin is None or end is None:
            raise RuntimeError("".join(messages))
    files = list(home.rglob("new/sample.json"))
    (path,) = files
    sample = json.loads(path.read_text())
    it, ns = (list(map(int, sample[key])) for key in ("iters", "times"))
    wall, cpu_ns, cycles, core_busy, core_idle = [b-a for a,b in zip(begin, end)]
    return {"utc": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
            "case":case, "cpu":cpu, "iterations":it, "sample_ns":ns,
            "bracket_ns":wall, "process_cpu_ns":cpu_ns, "process_cycles":cycles,
            "core_busy_ns":core_busy, "core_idle_ns":core_idle}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("baseline", type=Path)
    p.add_argument("candidate", type=Path)
    p.add_argument("--cpu", type=int, default=4)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--original-criterion", type=Path,
                   help="also export the four archived dec-{before,after}-{a,b} sample sets")
    opt = p.parse_args()
    opt.out.mkdir(parents=True, exist_ok=True)
    if opt.original_criterion is not None:
        with (opt.out / "original.jsonl").open("w") as out:
            for run in ("before-a", "after-a", "after-b", "before-b"):
                for case, name in CASES.items():
                    path = opt.original_criterion / name / ("dec-" + run) / "sample.json"
                    data = json.loads(path.read_text())
                    row = {"run": run, "case": case, "sampling_mode": data["sampling_mode"],
                           "iterations": list(map(int, data["iters"])),
                           "sample_ns": list(map(int, data["times"]))}
                    print(json.dumps(row, separators=(",", ":")), file=out)
    # Four matched pairs per case: twice in each binary order, two cases
    # taking turns at the beginning vs end of their block. One extra pair
    # per case with a known single runnable neighbour on the same core.
    blocks = [("array", "AB", "nested", "BA"), ("array", "BA", "nested", "AB"),
              ("nested", "AB", "array", "BA"), ("nested", "BA", "array", "AB"),
              ("array", "AB", "nested", "BA")]
    binaries = {"A":opt.baseline.resolve(), "B":opt.candidate.resolve()}
    meta = {"platform":platform.platform(), "logical_processors":os.cpu_count(),
            "cpu": opt.cpu, "binaries": {k:v.name for k,v in binaries.items()},
            "warmup_s":0.5, "target_sample_s":1.5, "samples":30, "resamples":2000}
    (opt.out / "conditions.json").write_text(json.dumps(meta, indent=2)+"\n")
    with tempfile.TemporaryDirectory() as temp, (opt.out/"runs.jsonl").open("w") as out:
        for block, (first, one, second, two) in enumerate(blocks, start=1):
            neighbour = None
            try:
                if block == 5:
                    # Normal lifetime is this four-run block. Also stop on
                    # its own if the controller is forcibly terminated.
                    neighbour = subprocess.Popen([sys.executable, "-c",
                        "import os,threading\nthreading.Timer(60,os._exit,(0,)).start()\nwhile True: pass"])
                    ok(affinity(neighbour._handle, 1 << opt.cpu))
                for case, order in [(first, one), (second, two)]:
                    for version in order:
                        home = Path(temp)/str(block)/case/version
                        row = run_one(binaries[version], case, opt.cpu, home)
                        row.update(block=block, version=version, competitor=neighbour is not None)
                        print(json.dumps(row,separators=(",",":")),file=out,flush=True)
                        print(block,case,version,round(st.median(n/i for n,i in
                              zip(row["sample_ns"],row["iterations"]))/1000,2),flush=True)
            finally:
                if neighbour is not None:
                    neighbour.terminate()
                    neighbour.wait()


if __name__ == "__main__":
    main()
