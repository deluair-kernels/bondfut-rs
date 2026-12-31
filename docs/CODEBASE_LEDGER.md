# Codebase ledger

## Version 0.2.0 · 2026-12-30

| Source | Responsibility and invariants |
|---|---|
| `crates/bondfut-core/src/exchange.rs` | Gregorian dates, eligibility and conversion factors. Month-start CME/ICE references, actual Eurex date and JPX monthly schedule. Grade checks are separate from pricing. |
| `basis.rs` | Accumulate dirty balance × actual days across coupon dates. One prepared roll per instrument and delivery date. Allocation-free quotes and block sweep with scalar remainder. In-place CTD sort, central DV01 and yield regression. |
| `options.rs` | Three-factor backward induction in one reusable cube. Earlier layers overwrite only consumed successor cells. Mandatory terminal delivery, conditional notice and nested exercise sets. |
| `crates/bondfut-cli/src/main.rs` | Factor, basis, basket, history, beta and options commands. Invalid inputs exit 2. |
| `files.rs` | Streaming CSV projection with a reusable record, JSON array reader and optional gzip. Enforces monotone dates and complete cases. The book loader screens issue dates, eligibility and missing quotes before ranking. |
| `history.rs` | Constant-tenor ZB and UB proxies. Four scoped workers share immutable tenor-major columns. Eight-lane binary annuity composition avoids division by zero at par yields of zero. Each worker reuses stack scenario storage. |
| `inference.rs` | Centered scaled two-column SVD with rank guard. HC leverage, Bartlett HAC, cluster adjustments in the two-dimensional column space and seeded pairs bootstrap. |
| `data/`, `scripts/extract.py` | Fed par curve projection, source identity, exact observation span and [hashes](../data/MANIFEST.md). |
| `benchmarks/` | Native timed loops, NumPy and R annuities, independent panel reconstruction, statsmodels covariance checks and SciPy financing root. Snapshot script checks published medians and README. |

### Source checks

- Six [CME worked examples](https://www.cmegroup.com/trading/interest-rates/files/Calculating_U.S.Treasury_Futures_Conversion_Factors.pdf) cover ZT through UB. [CME eligibility](https://www.cmegroup.com/articles/2024/calculating-us-treasury-futures-conversion-factors.html) uses a strict eight-year upper bound for ZN.
- [Eurex handbook](https://www.eurex.com/resource/blob/298900/fb9a739a9da7ea294164c90678435c13/data/brochure_fixed_income_trading_strategies_en.pdf) pp. 29–30 and 102 supply the Bund example and formula. The later hypothetical basket is excluded. [Contract specifications](https://www.eurex.com/ex-en/markets/int/long-term-interest-rates/fix/government-bonds/Euro-Bund-Futures-34656) govern German original terms and issue thresholds.
- Three [ICE December 2023 factors](https://www.ice.com/publicdocs/futures/Long_Gilt_Initial_Dec23.pdf) exercise the [fully paid formula](https://www.ice.com/publicdocs/contractregs/116_SECTION_RRRR.pdf).
- Three [JPX March 2018 factors](https://www.jpx.co.jp/english/news/2020/b5b4pj000001o9pf-att/JGBFutures_E.pdf#page=3) exercise whole and fractional periods. [JPX eligibility](https://www.jpx.co.jp/english/derivatives/products/jgb/jgb-futures/03.html) requires issue seasoning.

### Migration and verification

The previous benchmark repeated one deterministic Bund sensitivity grid. It did not test history ingestion, nonlinear switches, R, or native CPU flags. The [replacement](../benchmarks/results.json) uses 10,252 complete Fed curve dates, 15 tenor columns and synchronized rolling shocks. Both native timers include thread creation. Interpret results using the [historical study assumptions](../README.md#historical-treasury-study). No timing claim covers the other commands.

The original single-trade API remains available. CME coupon midpoint comparison now occurs before scaling to avoid downward binary rounding. JPX monthly roots use integer guard digits. Signed zero ties use instrument ID. Risk uses log1p discounting. Joint SVD calibration adds empirical loadings for the existing three-factor lattice.

Local gate `./scripts/verify.sh` runs formatting, strict Clippy, 11 release tests, CLI fixtures, empirical reference checks, and a fresh two-warmup nine-sample benchmark. The gate rejects hosted workflows and tracked runner debris. It verifies published checksums numerically against new output without imposing a machine-specific timing threshold. The refresh mode rewrites the snapshot and README table after successful parity checks.

The tests cover 13 published factors, grade boundaries, irregular schedules, ex-dividend interest, leap years, signed-zero ties, coupon financing, repo inversion, central DV01, PCA covariance recovery, rank deficiency, singleton and delete-cluster identities, seeded bootstrap, missing values and exact tree enumeration. The reference program checks all 19,992 daily premiums as well as their sum. Statsmodels checks classical, HC0–3, CRV1 and HAC(5) inference on paired yield changes.

### Remaining boundaries

Exchange approval, calendar adjustments, taps, irregular entitlements and security master quality remain caller responsibilities. German and UK exact half-tie conventions have not been independently confirmed. The historical study uses hypothetical rolling bonds and a funding proxy. The lattice uses transitory after-close shocks and externally specified settlement exposure. Neither model is calibrated to observed option transaction prices.
