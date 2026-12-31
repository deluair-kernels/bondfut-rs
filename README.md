# bondfut-rs

Rust library and command-line calculator for sovereign bond futures. Compute exchange conversion factors, filter deliverables, rank cash-and-carry trades and value the short's delivery choices. Both crates use only the Rust standard library.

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

`options::value` takes ordered exercise dates expressed in equal shock steps. Each step adds three independent symmetric unit shocks. Use `Delivery::from_basis` to map correlated futures and cash price sensitivities into discounted short profit, −BNOC plus the factor moves, all in present-value units. Calibrate the three loadings per bond and window externally.

At each node the short compares the best eligible delivery with the mean of eight continuations. The last opportunity requires delivery. Wild-card windows integrate eight transitory `after_close` cash moves with a fixed invoice before deciding. Supply zero futures sensitivity for a known frozen settlement price in month-end windows. The model attributes increments in order, from a fixed bond to settlement switching, early notice, then month-end exercise. The increments depend on that order.

This affine lattice supports up to 96 steps. It omits nonlinear repricing, persistent after-close shocks, path-dependent settlement fixings, haircuts and variation-margin funding. Option values depend on the supplied scenario model. No live market data or volatility calibration is bundled.

## Local verification and performance

Run `scripts/verify.sh` with Rust 2024 edition support (Rust 1.88+), rustfmt, Clippy, Clang and uv on a little-endian Unix host. It checks for hosted workflows and tracked runner files, runs release tests and CLI checks, then regenerates [benchmarks/results.json](benchmarks/results.json).

Apple M5 Max, rustc 1.98.1 and Apple Clang 21.0.0. Each timed run computes BNOC and IRR for a 256 × 256 sensitivity grid around the Eurex example, repeated 1,024 times. The shocks are deterministic stress inputs. Nine in-process samples follow two warmups. Setup, process launch, checksums and output are excluded.

| Kernel | Median ms | Time / Rust time |
|---|---:|---:|
| Rust release | 21.379 | 1.00× |
| Clang -O3, contraction off | 21.578 | 1.01× |
| Python 3.12.14 / NumPy 2.6.0 | 55.322 | 2.59× |

Native timings overlap. All three output buffers must match byte for byte. SciPy independently solves the financing equation for every distinct futures price outside the timer. These measurements cover the scenario sweep only.

[MIT license](LICENSE)
