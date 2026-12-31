# Codebase ledger

## Verified 2026-12-30

| Source | Responsibility and invariants |
|---|---|
| `crates/bondfut-core/src/exchange.rs` | Gregorian dates, eligibility and conversion factors. Month-start CME/ICE references, actual Eurex date and JPX monthly schedule. Grade checks are separate from pricing. |
| `basis.rs` | Accumulate dirty balance × actual days across coupon dates. One prepared roll per instrument and delivery date. Allocation-free quotes and block sweep with scalar remainder. In-place CTD sort, central DV01 and yield regression. |
| `options.rs` | Three-factor backward induction in one reusable cube. Earlier layers overwrite only consumed successor cells. Mandatory terminal delivery, conditional notice and nested exercise sets. |
| `crates/bondfut-cli/src/main.rs` | Regular factor and single-trade basis commands. Invalid inputs exit 2. |
| `benchmarks/` | Rust and C timed loops, NumPy reference, independent SciPy root and raw little-endian SHA-256 receipts. |

### Source checks

- Six [CME worked examples](https://www.cmegroup.com/trading/interest-rates/files/Calculating_U.S.Treasury_Futures_Conversion_Factors.pdf) cover ZT through UB. [CME eligibility](https://www.cmegroup.com/articles/2024/calculating-us-treasury-futures-conversion-factors.html) uses a strict eight-year upper bound for ZN.
- [Eurex handbook](https://www.eurex.com/resource/blob/298900/fb9a739a9da7ea294164c90678435c13/data/brochure_fixed_income_trading_strategies_en.pdf) pp. 29–30 and 102 supply the Bund example and formula. The later hypothetical basket is excluded. [Contract specifications](https://www.eurex.com/ex-en/markets/int/long-term-interest-rates/fix/government-bonds/Euro-Bund-Futures-34656) govern German original terms and issue thresholds.
- Three [ICE December 2023 factors](https://www.ice.com/publicdocs/futures/Long_Gilt_Initial_Dec23.pdf) exercise the [fully paid formula](https://www.ice.com/publicdocs/contractregs/116_SECTION_RRRR.pdf).
- Three [JPX March 2018 factors](https://www.jpx.co.jp/english/news/2020/b5b4pj000001o9pf-att/JGBFutures_E.pdf#page=3) exercise whole and fractional periods. [JPX eligibility](https://www.jpx.co.jp/english/derivatives/products/jgb/jgb-futures/03.html) requires issue seasoning.

### Receipts and limits

`scripts/verify.sh` exited 0. Five release integration tests cover 13 published factors, grade boundaries, par identities, calendar arithmetic, coupon financing, IRR inversion, ranking, sweep tails, hedge scaling and an analytically enumerated exercise tree. Both CLI examples passed. Rust, C and NumPy produced identical bytes across 65,536 scenarios. [Raw timings and checksums](../benchmarks/results.json) include all nine measured runs.

Open, model scope. Confirm unusual issuance, ex-dividend entitlements and exchange notices against the final basket. Eurex and ICE exact halfway conventions remain unconfirmed. No exchange or dealer option marks were used for calibration. See [model assumptions](../README.md#delivery-choices).
