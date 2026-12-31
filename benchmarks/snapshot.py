"""Keep the measured receipt and the README table together."""
import json
import statistics
import sys
from pathlib import Path

fresh = json.loads(Path("target/results.json").read_text())
snapshot = Path("benchmarks/results.json")
refresh = sys.argv[1:] == ["--refresh"]
report = fresh if refresh else json.loads(snapshot.read_text())
assert fresh["source"]["sha256"] == report["source"]["sha256"]
assert fresh["workload"] == report["workload"]
for group in ["ZB", "UB"]:
    a, b = (r["history"][group] for r in [fresh, report])
    assert a["ctd_counts"] == b["ctd_counts"]
    assert abs(a["mean_quality"]-b["mean_quality"]) <= 1e-10

readme = Path("README.md")
start, end = "<!-- results -->", "<!-- /results -->"
before, tail = readme.read_text().split(start)
current, after = tail.split(end)
table = ["", "| Engine | Median ms | Time / Rust | Max absolute error | Absolute sum error |",
         "|---|---:|---:|---:|---:|"]
for key, engine in report["engines"].items():
    assert len(engine["samples_ns"]) == 9
    ms = statistics.median(engine["samples_ns"])/1e6
    assert ms == engine["median_ms"]
    assert abs(ms/report["engines"]["rust"]["median_ms"]-engine["speedup_vs"]) < 1e-12
    assert max(engine["max_abs_diff"], engine["sum_abs_diff"]) <= 1e-10
    assert abs(engine["sum"]-fresh["engines"]["rust"]["sum"]) <= 1e-10
    name = {"rust":"Rust", "clang":"Clang C", "numpy":"Python / NumPy", "R":"R"}[key]
    table.append(f'| {name} | {ms:.6f} | {engine["speedup_vs"]:.4f}× | '
                 f'{engine["max_abs_diff"]:.6g} | {engine["sum_abs_diff"]:.6g} |')
rendered = "\n".join(table)+"\n"
if refresh:
    snapshot.write_bytes(Path("target/results.json").read_bytes())
    readme.write_text(before+start+rendered+end+after)
elif current != rendered:
    raise ValueError("README benchmark table does not match the committed receipt")
