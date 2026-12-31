"""Cross-check every scenario, then record in-process timings."""
import hashlib
import json
import platform
import statistics
import subprocess
import sys
import time
from pathlib import Path

import numpy as np
import scipy
from scipy.optimize import brentq


def version(*args):
    return subprocess.check_output(args, text=True).splitlines()[0]


def native(path):
    run = subprocess.run([path], check=True, capture_output=True)
    return list(map(int, run.stderr.split())), run.stdout


def numpy_run():
    i = np.arange(65536)
    futures = 113.31 + (i % 256 - 128) / 100
    rates = 0.021 + (i // 256 - 128) / 10000
    ai = 3.75 * 52 / 365
    income = 3.75 * 68 / 365 - ai
    exposure = (96.30 + ai) * 16 / 360
    inverse = 1 / exposure
    gross, net, irr = (np.empty_like(rates) for _ in range(3))
    times = []
    for run in range(11):
        start = time.perf_counter_ns()
        for _ in range(1024):
            np.multiply(futures, 0.849220, out=gross)
            np.subtract(96.30, gross, out=gross)
            np.multiply(rates, exposure, out=net)
            np.subtract(income, net, out=net)
            np.subtract(gross, net, out=net)
            np.subtract(income, gross, out=irr)
            np.multiply(irr, inverse, out=irr)
        elapsed = time.perf_counter_ns() - start
        if run >= 2:
            times.append(elapsed)
    # Independent dirty-price financing equation for each distinct quote.
    for f, r in zip(futures[:256], irr[:256]):
        def pnl(rate):
            return f * 0.849220 + 3.75 * 68 / 365 - (96.30 + ai) * (1 + rate * 16 / 360)
        if abs(brentq(pnl, -1, 1) - r) > 1e-13:
            raise ValueError("SciPy implied repo mismatch")
    return times, np.concatenate((net, irr)).astype("<f8").tobytes()


if sys.byteorder != "little":
    raise SystemExit("C reference requires little-endian host")
runs = {"rust": native("target/release/kernel"), "clang": native("target/reference"),
        "numpy": numpy_run()}
for name, (times, raw) in runs.items():
    if len(times) != 9 or min(times) <= 0 or raw != runs["numpy"][1]:
        raise ValueError(f"{name} timing or binary parity failed")
medians = {k: statistics.median(t) for k, (t, _) in runs.items()}
cpu = (version("sysctl", "-n", "machdep.cpu.brand_string")
       if sys.platform == "darwin" else platform.processor() or platform.machine())
report = {
    "host": [platform.platform(), cpu],
    "versions": {"rust": version("rustc", "-V"), "clang": version("clang", "--version"),
                 "python": platform.python_version(), "numpy": np.__version__,
                 "scipy": scipy.__version__},
    "workload": "BNOC and IRR, 65536 scenarios x 1024 passes, two warmups",
    "nanoseconds": {k: t for k, (t, _) in runs.items()},
    "median_ns": medians,
    "speedup_vs": {k: v / medians["rust"] for k, v in medians.items() if k != "rust"},
    "sha256_net_then_irr_f64le": {k: hashlib.sha256(raw).hexdigest()
                                  for k, (_, raw) in runs.items()},
}
Path("benchmarks/results.json").write_text(json.dumps(report, indent=2) + "\n")
print(medians, report["speedup_vs"])
