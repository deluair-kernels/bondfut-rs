"""Recreate the unmodified text projection of the staged Board staff file."""
import csv
import gzip
import hashlib
import subprocess
import sys
from pathlib import Path

staged = Path(sys.argv[1])
if hashlib.sha256(staged.read_bytes()).hexdigest() != "7bef895bfc687ab9ac9c801cc6548c934a184d08b7abc4a662ec8e9199eaa0e5":
    raise ValueError("expected the exact snapshot in data/MANIFEST.md")
with gzip.open(staged, "rt", newline="") as source, open("data/gsw.csv", "w", newline="") as dest:
    for line in source:
        if line.startswith("Date,"):
            break
    fields = ["Date"] + [f"SVENPY{i:02}" for i in [1, 2, 5, 7, 10, *range(16, 31)]]
    writer = csv.DictWriter(dest, fields, extrasaction="ignore", lineterminator="\n")
    writer.writeheader()
    writer.writerows(csv.DictReader(source, fieldnames=line.strip().split(",")))
subprocess.run(["gzip", "-nf", "data/gsw.csv"], check=True)
