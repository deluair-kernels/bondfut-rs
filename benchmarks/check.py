"""In-process timers and independent financial, statistical and binary checks."""
import gzip
import hashlib
import json
import math
import os
import platform
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

import numpy as np
import pandas as pd
import scipy
import statsmodels.api as sm
from scipy.optimize import brentq

DATA = Path("data/gsw.csv.gz")
CLI = "target/release/bondfut"
LOOKBACK = 256
TOL = 1e-10


def digest(data):
    return hashlib.sha256(data).hexdigest()


def version(*args):
    return subprocess.check_output(args, text=True, stderr=subprocess.STDOUT).splitlines()[0]


def cli(*args):
    return json.loads(subprocess.check_output([CLI, *args]))


def native(*cmd):
    proc = subprocess.run(cmd, capture_output=True, check=True)
    return list(map(int, proc.stderr.split())), proc.stdout


def check_error(label, x, y):
    error = float(np.max(np.abs(np.asarray(x) - y)))
    if not error <= TOL:
        raise ValueError(f"{label} difference {error}")
    return error


def check_inputs(frame, panel, findings):
    """Reconstruct all funding-adjusted invoices independently of Rust."""
    years = np.arange(16, 31)
    sample = frame.dropna(subset=["SVENPY01", *frame.columns[-15:]])
    rates = sample.SVENPY01.to_numpy()/100
    y = sample.iloc[:, -15:].to_numpy().T/100
    disc = (1+y/2)**(-2*years[:, None])
    clean = 100*disc + 4*(1-disc)/y
    cf = np.round(2/3 + 1.03**(-2*years)/3, 4)[:, None]
    fwd = (clean*(1+rates/360)-4/365)/cf
    invoice = np.empty_like(y)
    for name, group in (("ZB", slice(0, 9)), ("UB", slice(9, 15))):
        invoice[group] = cf[group]*np.min(fwd[group], axis=0)
        ctd = years[group][np.argmin(fwd[group], axis=0)][LOOKBACK:]
        vals, counts = np.unique(ctd, return_counts=True)
        assert findings[name]["ctd_counts"] == dict(zip(map(str, vals), counts))
        assert findings[name]["changes"] == np.count_nonzero(np.diff(ctd))
    return check_error("prepared inputs", panel, np.stack([y, np.diff(y, prepend=y[:, :1]), invoice]))


def numpy_run(panel):
    """Vectorized annuity with log1p/expm1 and reusable working buffers."""
    y, changes, invoice = panel
    shocks = np.lib.stride_tricks.sliding_window_view(changes[:, 1:], LOOKBACK, axis=1)
    days = shocks.shape[1]
    out = np.empty((days, 2))
    block = 512
    buffers = [np.empty((block, LOOKBACK)) for _ in range(3)]
    # Check once whether the continuous limit at zero is needed.
    safe = (y.min() + changes.min()) > 0
    times = []
    for run in range(11):
        start = time.perf_counter_ns()
        for i in range(0, days, block):
            n = min(block, days-i)
            date = slice(i+LOOKBACK, i+LOOKBACK+n)
            rate, pnl, best = (a[:n] for a in buffers)
            for g, basket in enumerate((range(9), range(9, 15))):
                best.fill(-np.inf)
                fixed = np.full(n, -np.inf)
                for t in basket:
                    periods = 2*(16+t)
                    np.add(y[t, date, None], shocks[t, i:i+n], out=rate)
                    rate *= 0.5
                    np.log1p(rate, out=pnl)
                    pnl *= -periods
                    np.expm1(pnl, out=pnl)
                    if safe:
                        np.divide(2., rate, out=rate)
                    else:
                        zero = rate == 0
                        np.divide(2., rate, out=rate, where=~zero)
                    rate -= 100
                    pnl *= rate
                    if not safe:
                        pnl[zero] = -2*periods
                    pnl += invoice[t, date, None] - 100
                    np.maximum(best, pnl, out=best)
                    np.maximum(fixed, pnl.mean(axis=1), out=fixed)
                out[i:i+n, g] = np.maximum(best.mean(axis=1)-fixed, 0.)
        elapsed = time.perf_counter_ns()-start
        if run >= 2:
            times.append(elapsed)
    return times, out.tobytes()


def check_inference(df):
    cash, hedge = "SVENPY05", "SVENPY10"
    pairs = df[[cash, hedge]].dropna().diff().dropna()
    ols = sm.OLS(pairs[cash], sm.add_constant(pairs[hedge])).fit()
    refs = {f"hc{i}": getattr(ols, f"HC{i}_se").iloc[1] for i in range(4)}
    refs.update({
        "ols": ols.bse.iloc[1],
        "hac:5": ols.get_robustcov_results("HAC", maxlags=5).bse[1],
        "crv1": ols.get_robustcov_results("cluster", groups=pairs.index.year).bse[1],
    })
    errors = {}
    for method, se in refs.items():
        fit = cli("beta", DATA, cash, hedge, method)["fit"]
        assert fit["n"] == len(pairs)
        errors[method] = check_error(method, [fit["slope"], fit["intercept"], fit["r_squared"], fit["se"]],
                                     [ols.params.iloc[1], ols.params.iloc[0], ols.rsquared, se])
    return fit, errors, {k:float(v) for k,v in refs.items()}


def main():
    if sys.byteorder != "little":
        raise SystemExit("requires little endian")
    manifest = Path("data/MANIFEST.md").read_text()
    if any(digest(content) not in manifest for content in [DATA.read_bytes(), gzip.decompress(DATA.read_bytes())]):
        raise ValueError("data digest differs from manifest")
    frame = pd.read_csv(DATA, index_col="Date", parse_dates=True)
    assert frame.shape == (17093, 20)
    findings = cli("history", DATA)
    runs = {"rust": native("target/release/kernel"), "clang": native("target/reference")}
    panel = np.fromfile("target/panel.bin", "<f8").reshape(3, 15, -1)
    input_error = check_inputs(frame, panel, findings)
    runs["numpy"] = numpy_run(panel)
    versions = {"rust": version("rustc", "-V"), "clang": version("clang", "--version"),
                "python": platform.python_version(), "numpy": np.__version__, "pandas": pd.__version__,
                "scipy": scipy.__version__, "statsmodels": sm.__version__}
    if shutil.which("Rscript"):
        versions["R"] = version("Rscript", "--version")
        times, _ = native("Rscript", "--vanilla", "benchmarks/reference.R")
        runs["R"] = times, Path("target/r.bin").read_bytes()
    reference = np.frombuffer(runs["rust"][1], "<f8")
    assert reference.shape == (2*findings["valuations"],) and reference.min() >= 0
    metrics = {}
    for k, (times, raw) in runs.items():
        if len(times) != 9 or min(times) <= 0 or len(raw) != reference.nbytes:
            raise ValueError(f"{k} bad samples or shape")
        values = np.frombuffer(raw, "<f8")
        metrics[k] = {"samples_ns": times, "median_ms": statistics.median(times)/1e6,
                      "speedup_vs": statistics.median(times)/statistics.median(runs["rust"][0]),
                      "sha256_f64le": digest(raw), "sum": math.fsum(values),
                      "sum_abs_diff": check_error(k, math.fsum(values), math.fsum(reference)),
                      "max_abs_diff": check_error(k, values, reference)}
    fit, errors, ses = check_inference(frame)
    book = cli("basket", "examples/book.csv", "Bund", "2004-08-25", "2004-09-10", "360", "113.31", "net")
    assert book["ctd"] == "Bund-2013" and len(book["excluded"]) == 2
    root = brentq(lambda r: 113.31*.849220 + 3.75*68/365 - (96.30+3.75*52/365)*(1+r*16/360), -1, 1)
    cpu = version("sysctl", "-n", "machdep.cpu.brand_string") if sys.platform == "darwin" else platform.processor()
    report = {
        "host": [platform.platform(), cpu, os.cpu_count()], "versions": versions,
        "flags": {"rust": os.environ.get("RUSTFLAGS"), "clang": os.environ["CFLAGS"]},
        "source": {"path":str(DATA), "sha256":digest(DATA.read_bytes()), "rows":len(frame), "columns":frame.shape[1]+1,
                   "panel_sha256":digest(panel.tobytes()), "panel_max_abs_diff":input_error},
        "workload": {"kernel":"nonlinear historical quality, daily ZB then UB f64le", "native_workers":4,
                     "warmups":2, "lookback": LOOKBACK, "tenor_days":panel.shape[-1]*15,
                     "repricings":findings["valuations"]*LOOKBACK*15},
        "engines":metrics, "history":findings, "beta_5_on_10_crv1":fit, "se":ses,
        "statsmodels_max_errors":errors, "scipy_irr_error":check_error("irr",root,book["ranked"][0]["irr"]),
    }
    print({k: (m["median_ms"],m["speedup_vs"],m["max_abs_diff"]) for k,m in metrics.items()})
    Path("target/results.json").write_text(json.dumps(report,indent=2,allow_nan=False)+"\n")


if __name__ == "__main__":
    main()
