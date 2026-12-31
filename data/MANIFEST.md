# US nominal Treasury par yields

Source is the Board of Governors' [Gürkaynak, Sack and Wright nominal yield curve](https://www.federalreserve.gov/data/nominal-yield-curve.htm), [CSV](https://www.federalreserve.gov/data/yield-curve-tables/feds200628.csv). This is a revisable staff research series. The staged snapshot runs from 1961-06-14 through 2026-12-18 inclusive. These observation dates identify the vintage alongside the hashes below. The staged file contains no retrieval timestamp.

| File | Data rows | Columns | SHA-256 |
|---|---:|---:|---|
| Staged `/tmp/sota-data/feds200628.csv.gz` including nine preamble lines before the header | 17,093 | 100 | `7bef895bfc687ab9ac9c801cc6548c934a184d08b7abc4a662ec8e9199eaa0e5` |
| Committed `data/gsw.csv.gz` | 17,093 | 21 | `2337bf7e8586318333b3425dc7994d1637696d325138ef6c3889ca378f920e7d` |
| Uncompressed UTF-8 CSV, LF line endings | 17,093 | 21 | `dfa2a136fadfe03ea889aeeca8abedd5eece630d834fc46e100de1877ffe173b` |

Run `python3 scripts/extract.py /tmp/sota-data/feds200628.csv.gz` at the repository root. The script projects Date and SVENPY for years 1, 2, 5, 7, 10 and 16 through 30 without numeric conversion or row filtering. It preserves NA and uses gzip -n. Compressor implementations can differ in their output bytes. Compare the decompressed digest when rebuilding.

Each yield is an annual coupon-equivalent percentage on a fitted Treasury par curve. There are 10,252 complete long-end study dates starting 1985-11-25 and 13,806 complete 5Y/10Y pairs. Missing cells reflect both non-observation days and varying curve coverage. The file contains no futures settlements, individual issues, repo quotes or realized option prices.
