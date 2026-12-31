# bondfut-rs

Rust library and command-line calculator for sovereign bond futures. Compute exchange conversion factors, filter deliverables, rank cash-and-carry trades and value the short's delivery choices. Version 0.2 also reads CSV, JSON and gzip files and runs a [historical Treasury study](#historical-treasury-study).

## Quick start

Use decimal annual rates, prices and accrued interest per 100 face, and Gregorian dates. The first command reproduces CME's March 2024 five-year example. The second uses the [Eurex September 2004 Bund calculation, pp. 29–30](https://www.eurex.com/resource/blob/298900/fb9a739a9da7ea294164c90678435c13/data/brochure_fixed_income_trading_strategies_en.pdf#page=29) with unrounded accrued interest.

```sh
cargo build --release --bin bondfut
target/release/bondfut factor ZF 2024-03-01 2028-05-31 0.03625
# 0.9135000
# basis SETTLE DELIVERY DAY_BASIS CLEAN AI DELIVERY_AI CF FUTURES REPO [DATE=COUPON ...]
target/release/bondfut basis 2004-08-25 2004-09-10 360 96.30 \
  0.5342465753424658 0.6986301369863014 0.849220 113.31 0.021
# gross,carry,net,irr,invoice
# 0.0748818000,0.0740049315,0.0008768685,0.0207962545,96.9237483370
```

Add `bondfut-core = { git = "https://github.com/deluair/bondfut-rs" }` under Cargo dependencies for basket, hedge and option APIs.

```rust
use bondfut_core::{Contract, Trade};

fn main() -> Result<(), &'static str> {
    let delivery = "2004-09-10".parse()?;
    let factor = Contract::Bund.factor(delivery, "2013-07-04".parse()?, 0.0375)?;
    let roll = Trade {
        settle: "2004-08-25".parse()?, delivery, day_basis: 360, clean: 96.30,
        accrued: 3.75 * 52.0 / 365.0, delivery_accrued: 3.75 * 68.0 / 365.0, factor,
    }.prepare(&[])?;
    let quote = roll.quote(113.31, 0.021);
    assert!(roll.quote(113.31, quote.irr).net.abs() < 1e-12);
    Ok(())
}
```

## Contract conventions

| Contract names | Factor calculation | Published precision |
|---|---|---|
| [CME](https://www.cmegroup.com/articles/2024/calculating-us-treasury-futures-conversion-factors.html) ZT, ZF, ZN, TN, ZB, UB | 6% semiannual, coupon to nearest ⅛ percentage point, ties up. Floor months from delivery month start to one month for ZT/ZF and three months otherwise | 4 decimals |
| [Eurex](https://www.eurex.com/resource/blob/5161678/f3adab3e23bc3a57a9a70daa3a8e7d48/data/factsheet-fixed-income-futures.pdf) Schatz, Bobl, Bund, Buxl | Annual actual coupon periods at delivery, 6% except 4% Buxl | 6 decimals |
| [ICE](https://www.ice.com/publicdocs/contractregs/116_SECTION_RRRR.pdf) LongGilt | Fully paid gilts, 4% semiannual, actual quasi-coupon fraction at month start | 7 decimals |
| [OSE](https://www.jpx.co.jp/english/derivatives/rules/outline/dreu250000001ove-att/dreu250000001oy9.pdf#page=8) Jgb | Ten-year JGB, 6% semiannual, calendar months, ten-place intermediate truncation | Truncate to 6 decimals |

Filter the security master with `contract.eligible(delivery, issue)` before calling `factor`. Supply the exchange's original tenor, nominal outstanding at its cutoff and `approved` for issuer, security class, listing and special restrictions. The exchange delivery list governs. Supply business-day adjustments externally. The CLI assumes regular cum-dividend coupons. For exceptions use `Contract::eurex` with interest start, `gilt` with explicit entitlements and signed accrued per unit par, or `jgb` with the actual first coupon schedule. Fractional discounting uses binary64. Eurex and ICE halfway cases use half-up rounding, with exact tie treatment unconfirmed.

## Basis and risk

Let P be clean price, A and B accrued at purchase and delivery, F futures, K conversion factor, D holding days and Y either 360 or 365. Each interim coupon Cᵢ has dᵢ days left until delivery. Enter entitled payments once, in date order, including delivery-day payments only if retained.

- Invoice = FK + B. Gross basis G = P − FK.
- Income I = B − A + ΣCᵢ. Financed exposure E = ((P + A)D − ΣCᵢdᵢ)/Y.
- Carry = I − rE. BNOC = G − carry. IRR = (I − G)/E.

Simple repo funds the dirty price and coupon proceeds reduce borrowing. Use finite quotes and equal-length output buffers in `Roll::sweep`. Rank eligible (ID, basis) pairs with `rank` by lowest net cost or highest IRR. Different financing exposures can change the winner.

`risk` discounts dated amounts at the supplied nominal yield and returns dirty PV and half the difference between prices at −1 and +1 bp. `hedge` returns contracts short = cash DV01 × cash face × K × β / (CTD DV01 × contract face), with both DV01s per 100. Use β = 1 for parallel shifts or `yield_beta` for the OLS slope of aligned cash yield changes on CTD yield changes.

## Delivery choices

`options::value` takes ordered exercise dates expressed in equal shock steps. Each step adds three independent symmetric unit shocks. Use `Delivery::from_basis` to map correlated futures and cash price sensitivities into discounted short profit, −BNOC plus the factor moves, all in present-value units. Supply three loadings per bond and window, optionally using the joint calibration below.

At each node the short compares the best eligible delivery with the mean of eight continuations. The last opportunity requires delivery. Wild-card windows integrate eight transitory `after_close` cash moves with a fixed invoice before deciding. Supply zero futures sensitivity for a known frozen settlement price in month-end windows. The model attributes increments in order, from a fixed bond to settlement switching, early notice, then month-end exercise. The increments depend on that order.

This affine lattice supports up to 96 steps. It omits nonlinear repricing, persistent after-close shocks, path-dependent settlement fixings, haircuts and variation-margin funding. Option values depend on the supplied scenario model. No live market feed or precomputed volatility calibration is bundled.

## Historical Treasury study

The [Fed staff nominal curve](https://www.federalreserve.gov/data/nominal-yield-curve.htm) provides fitted par yields. [Data and provenance](data/MANIFEST.md) cover 17,093 dates from 1961-06-14 through 2026-12-18. These are percentages, with statistics over each tenor's available observations. Longer series start later, so the means span different rate regimes.

| Par tenor | Observations | Mean % | Minimum % | Maximum % | 2026-12-18 % |
|---|---:|---:|---:|---:|---:|
| 5Y | 16,342 | 5.4747 | 0.2216 | 15.8834 | 4.8436 |
| 10Y | 13,806 | 5.9848 | 0.5159 | 15.6572 | 5.0447 |
| 16Y | 11,347 | 5.7814 | 0.8083 | 15.6420 | 5.2647 |
| 25Y | 10,252 | 5.2198 | 1.0834 | 10.3959 | 5.4307 |
| 30Y | 10,252 | 5.2268 | 1.1989 | 10.4089 | 5.4514 |

For 13,805 paired changes in 5Y and 10Y yields, the slope of 5Y on 10Y was **0.999739** with R² **0.887993**. The standard error rose from 0.003022 under homoskedasticity to 0.006447 with HC3, 0.007116 with five-lag Bartlett HAC and 0.017308 with calendar-year CRV1. This estimates a curve hedge. An actual trade requires the CTD yield series, conversion factor and both DV01s.

### Modeled delivery choices

The study uses 10,252 complete 1Y and 16–30Y curves. The first 256 changes initialize the scenario window. The 9,996 valuation dates run from 1986-12-04 through 2026-12-18. A switch counts a change in the winning tenor between consecutive valuations.

| Basket | Modeled CTD most often | Switches | Mean quality | Last CTD | Last quality |
|---|---|---:|---:|---|---:|
| ZB, 16–24Y | 16Y on 5,609 dates | 611 | 0.00043002 | 22Y | 0.00860567 |
| UB, 25–30Y | 25Y on 7,236 dates | 174 | 0.00029310 | 25Y | 0.00668699 |

1. Treat each annual par yield as a flat nominal YTM for a hypothetical 4% semiannual bond of that tenor. Use an integral number of periods, with no roll-down over the shock. Apply CME factors at integral years. This constant-tenor grid samples the grades and omits the 15Y boundary.
2. Set one-day repo to the 1Y par yield as a proxy. Use purchase AI zero, delivery AI 4/365 and ACT/360 funding. Take the lowest (clean − carry) / factor in each basket as its model futures price. The minimizing tenor has zero BNOC at that quote.
3. Freeze the invoice. Apply each of the last 256 simultaneous close-to-close changes through the valuation date to the current yields. Reprice every remaining cash flow. The short's scenario payoff is converted futures less shocked clean price, since the common delivery accrual cancels.
4. Quality in points per 100 equals mean best payoff across shocks minus the highest mean payoff of any single tenor. Negative floating-point residue is floored at zero. This is an undiscounted historical scenario estimate. It excludes early notice and month-end exercise.

**Limits.** There are no observed futures quotes, security-level prices, specials, intraday shocks or historical exchange baskets in this dataset. Missing dates are skipped before differencing, so a change can span multiple calendar days. These proxies cannot establish realized trading profits or a risk-neutral option price.

## Files and commands

```sh
b=target/release/bondfut
$b basket examples/book.csv Bund 2004-08-25 2004-09-10 360 113.31 net
$b beta data/gsw.csv.gz SVENPY05 SVENPY10 hac:5
$b history data/gsw.csv.gz
$b options examples/exercise.json
```

- `basket FILE CONTRACT SETTLE DELIVERY DAY_BASIS FUTURES net|repo` takes the [example header](examples/book.csv) or a JSON array of equivalent objects. This fixture uses illustrative issue metadata and two rejection cases. Each ID must be unique. Enter interim payments as space-separated DATE=AMOUNT pairs. The JSON result includes ranked quotes, CTD and exclusions. Missing eligible quotes are excluded. Malformed fields and an empty priced basket fail.
- `history` uses the columns above in percentage points. `beta FILE CASH CTD METHOD` accepts two named yield columns in matching units. Both accept increasing, unique Date records in CSV or a JSON array. Optional gzip compression uses the .gz suffix. Null, empty, NA, N/A, NaN and dot markers are missing. Quote NaN in JSON. No interpolation is performed.
- `beta` reports an intercept, slope, residual SD, R², peak leverage and slope SE. Choose `ols`, `hc0`–`hc3`, `crv1`–`crv3`, `hac:L` or `pairs:B`. Clusters use the ending year of each change. CRV2 uses inverse square-root leverage adjustment and CRV3 uses the full-estimate-centered delete-cluster jackknife. HAC uses L Bartlett lags without a degrees-of-freedom multiplier. Pairs resampling uses B IID draws of the sample, seed 42. A singular fit or resample returns an error. Library callers can supply custom cluster IDs and bootstrap seed via `inference::fit`.
- `options` consumes an ordered [JSON exercise grid](examples/exercise.json). The example is an analytic test with an optimal value of 3.5. Library function `options::calibrate` estimates up to three common factor loadings by thin SVD of synchronized price changes, with effective rank and explained variance. Calibrate the futures and bonds jointly.

## Verification and performance

Run `./scripts/verify.sh` with Rust 2024, rustfmt, Clippy, Clang and Python with NumPy, pandas, SciPy and statsmodels. It uses /tmp/sota-venv/bin/python when available, then python3. Rscript runs when installed. Verification is local. Fresh samples go to target/results.json. Use `./scripts/verify.sh --refresh` to replace the [published receipt](benchmarks/results.json) and timing table together.

Apple M4, 10 logical CPUs, macOS 27.3.1. Rust 1.101.0 release with native CPU, fat LTO and one codegen unit. Apple Clang 21.0.0 with `-O3 -mcpu=native -ffp-contract=off`. Python 3.12.13 with NumPy 2.6.0 and R 4.6.2. Both native engines launch four workers inside each timed call. NumPy and R use vectorized array operations in one process each.

Each sample computes 19,992 daily quality values from 153,780 tenor-date inputs and 38,384,640 nonlinear repricings. Nine in-process wall times follow two warmups. Parsing, preparing yields, changes and invoices, process startup, checksums and output are excluded. Python reconstructs inputs and CTD counts independently. The parity gate compares every daily value and the accurately summed checksum to Rust within 1e−10.

<!-- results -->
| Engine | Median ms | Time / Rust | Max absolute error | Absolute sum error |
|---|---:|---:|---:|---:|
| Rust | 16.948792 | 1.0000× | 0 | 0 |
| Clang C | 17.008000 | 1.0035× | 0 | 0 |
| Python / NumPy | 227.050042 | 13.3962× | 3.28487e-14 | 3.41061e-13 |
| R | 703.000000 | 41.4779× | 2.76446e-14 | 3.12639e-13 |
<!-- /results -->

The native outputs match byte for byte. The sub-percent timing difference is effectively a tie. These measurements cover historical switch valuation only. The exercise lattice, CSV reader and regression have separate correctness tests.

[MIT license](LICENSE)
