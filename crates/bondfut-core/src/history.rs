//! One-day, frozen-invoice historical quality premium on constant-tenor proxies.
use crate::{
    Contract, Trade,
    files::{Output, panel},
};
use serde_json::json;
use std::thread;

pub const LOOKBACK: usize = 256;
pub const TENORS: usize = 15;
pub const FIRST: usize = 16;
const SPLIT: usize = 9; // 25Y belongs to UB
const COUPON: f64 = 0.04;

pub struct History {
    dates: Vec<String>,
    skipped: usize,
    // Tenor-major arrays. Each scenario uses a synchronous full-curve change.
    yields: Vec<f64>,
    changes: Vec<f64>,
    invoices: Vec<f64>,
    winners: Vec<[usize; 2]>,
}

impl History {
    pub fn load(path: &str) -> Output<Self> {
        let names: Vec<_> = std::iter::once(1)
            .chain(FIRST..FIRST + TENORS)
            .map(|t| format!("SVENPY{t:02}"))
            .collect();
        let p = panel(path, &names.iter().map(String::as_str).collect::<Vec<_>>())?;
        let n = p.dates.len();
        if n <= LOOKBACK {
            return Err("insufficient complete curves".into());
        }
        let mut yields = vec![0.; TENORS * n];
        let mut changes = yields.clone();
        // Clean invoice. Common delivery AI cancels against dirty acquisition cost.
        let mut invoices = yields.clone();
        let mut cheapest = vec![[f64::INFINITY; 2]; n];
        let mut winners = vec![[0; 2]; n];
        // A relative calendar anchors the exactly integral delivery tenors.
        let settle = "1999-12-31".parse()?;
        let delivery = "2000-01-01".parse()?;
        let mut factors = [0.; TENORS];
        for t in 0..TENORS {
            let g = usize::from(t >= SPLIT);
            let years = FIRST + t;
            let cf = [Contract::ZB, Contract::UB][g].factor(
                delivery,
                crate::Date::new(2000 + years as i32, 1, 1)?,
                COUPON,
            )?;
            factors[t] = cf;
            for i in 0..n {
                let k = t * n + i;
                let y = p.columns[t + 1][i] / 100.;
                let r = p.columns[0][i] / 100.;
                if !(-0.2..=1.).contains(&y) || !(-0.2..=1.).contains(&r) {
                    return Err("rates outside study range".into());
                }
                yields[k] = y;
                if i > 0 {
                    changes[k] = y - yields[k - 1]
                }
                let clean = price(y, 2 * years);
                let roll = Trade {
                    settle,
                    delivery,
                    day_basis: 360,
                    clean,
                    accrued: 0.,
                    delivery_accrued: 4. / 365.,
                    factor: cf,
                }
                .prepare(&[])?;
                let forward = (clean - roll.quote(0., r).carry) / cf;
                if forward < cheapest[i][g] {
                    cheapest[i][g] = forward;
                    winners[i][g] = years;
                }
            }
        }
        for t in 0..TENORS {
            for i in 0..n {
                invoices[t * n + i] = cheapest[i][usize::from(t >= SPLIT)] * factors[t];
            }
        }
        Ok(Self {
            dates: p.dates,
            skipped: p.skipped,
            yields,
            changes,
            invoices,
            winners,
        })
    }

    pub fn inputs(&self) -> [&[f64]; 3] {
        [&self.yields, &self.changes, &self.invoices]
    }
    pub fn days(&self) -> usize {
        self.dates.len() - LOOKBACK
    }

    /// One pair of quality increments per valuation date, in points per 100.
    pub fn quality(&self, out: &mut [[f64; 2]], workers: usize) {
        assert_eq!(out.len(), self.days());
        assert!(workers > 0);
        let chunk = out.len().div_ceil(workers);
        thread::scope(|s| {
            for (block, part) in out.chunks_mut(chunk).enumerate() {
                s.spawn(move || {
                    for (offset, row) in part.iter_mut().enumerate() {
                        let day = LOOKBACK + block * chunk + offset;
                        *row = [self.basket(day, 0, SPLIT), self.basket(day, SPLIT, TENORS)];
                    }
                });
            }
        });
    }

    fn basket(&self, day: usize, start: usize, end: usize) -> f64 {
        let mut best = [f64::NEG_INFINITY; LOOKBACK];
        let mut fixed = f64::NEG_INFINITY;
        for t in start..end {
            let k = t * self.dates.len() + day;
            let shocks = &self.changes[k + 1 - LOOKBACK..=k];
            let mut sums = [0.; 8];
            for (delta, values) in shocks
                .as_chunks::<8>()
                .0
                .iter()
                .zip(best.as_chunks_mut::<8>().0)
            {
                for j in 0..8 {
                    let pnl = self.invoices[k] - price(self.yields[k] + delta[j], 2 * (FIRST + t));
                    values[j] = if pnl > values[j] { pnl } else { values[j] };
                    sums[j] += pnl;
                }
            }
            fixed = fixed.max(sums.iter().sum());
        }
        ((best.iter().sum::<f64>() - fixed) / LOOKBACK as f64).max(0.)
    }

    pub fn report(&self, values: &[[f64; 2]]) -> serde_json::Value {
        assert_eq!(values.len(), self.days());
        let winners = &self.winners[LOOKBACK..];
        let summary = |g: usize| {
            let mut counts = std::collections::BTreeMap::new();
            for row in winners {
                *counts.entry(row[g]).or_insert(0usize) += 1;
            }
            json!({"ctd_counts":counts,"changes":winners.windows(2).filter(|p|p[0][g]!=p[1][g]).count(),
                "mean_quality":values.iter().map(|p|p[g]).sum::<f64>()/values.len() as f64,
                "last_quality":values.last().unwrap()[g],"last_ctd":winners.last().unwrap()[g]})
        };
        json!({"complete":self.dates.len(),"skipped":self.skipped,"first":self.dates[LOOKBACK],"last":self.dates.last(),
            "valuations":values.len(),"ZB":summary(0),"UB":summary(1)})
    }
}

// Compose the coupon annuity in binary, avoiding division by the yield.
// 32..60 semiannual periods all have the same leading bit.
#[inline(always)]
fn price(y: f64, periods: usize) -> f64 {
    let d = 1. / (1. + 0.5 * y);
    let (mut p, mut a) = (d, d);
    for bit in [16, 8, 4, 2, 1] {
        a *= 1. + p;
        p *= p;
        if periods & bit != 0 {
            p *= d;
            a += p
        }
    }
    100. * p + 2. * a
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn annuity_matches_dated_flows() {
        for n in (32..=60).step_by(2) {
            let mut flows: Vec<_> = (1..=n).map(|i| (i as f64 / 2., 2.)).collect();
            flows[n - 1].1 += 100.;
            for y in [-0.01, 0., 1e-13, 0.04, 0.17] {
                let (pv, dv) = crate::risk(&flows, y, 2).unwrap();
                assert!((price(y, n) - pv).abs() < 1e-10);
                assert!(((price(y - 1e-4, n) - price(y + 1e-4, n)) / 2. - dv).abs() < 1e-10);
            }
        }
    }
}
