use crate::{Date, Result};

#[derive(Clone, Copy, Debug)]
pub struct Coupon {
    pub paid: Date,
    pub amount: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct Trade {
    pub settle: Date,
    pub delivery: Date,
    pub day_basis: u16,
    pub clean: f64,
    pub accrued: f64,
    pub delivery_accrued: f64,
    pub factor: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct Basis {
    pub gross: f64,
    pub carry: f64,
    pub net: f64,
    pub irr: f64,
    pub invoice: f64,
}
/// Sufficient statistics for a roll with coupon proceeds paying down the repo.
#[derive(Clone, Copy, Debug)]
pub struct Roll {
    clean: f64,
    factor: f64,
    delivery_accrued: f64,
    income: f64,
    exposure: f64,
    inverse: f64,
}
impl Trade {
    pub fn prepare(self, coupons: &[Coupon]) -> Result<Roll> {
        let dirty = self.clean + self.accrued;
        if !matches!(self.day_basis, 360 | 365)
            || self.delivery <= self.settle
            || self.clean <= 0.
            || dirty <= 0.
            || self.factor <= 0.
            || ![self.clean, dirty, self.factor, self.delivery_accrued]
                .iter()
                .all(|x| x.is_finite())
        {
            return Err("invalid roll inputs");
        }
        let mut balance = dirty;
        let mut last = self.settle;
        let mut weighted = 0.;
        let mut income = self.delivery_accrued - self.accrued;
        for pay in coupons {
            if pay.paid <= last
                || pay.paid > self.delivery
                || pay.amount < 0.
                || !pay.amount.is_finite()
            {
                return Err("invalid or unordered interim coupon");
            }
            weighted += balance * f64::from(last.until(pay.paid));
            balance -= pay.amount;
            income += pay.amount;
            last = pay.paid;
        }
        weighted += balance * f64::from(last.until(self.delivery));
        if weighted <= 0. || !weighted.is_finite() || !income.is_finite() {
            return Err("invalid repo exposure");
        }
        let exposure = weighted / f64::from(self.day_basis);
        if !exposure.recip().is_finite() {
            return Err("repo exposure underflow");
        }
        Ok(Roll {
            clean: self.clean,
            factor: self.factor,
            delivery_accrued: self.delivery_accrued,
            income,
            exposure,
            inverse: exposure.recip(),
        })
    }
}
impl Roll {
    /// Inputs must be finite. Repo is simple annual interest.
    #[inline]
    pub fn quote(self, futures: f64, repo: f64) -> Basis {
        let converted = futures * self.factor;
        let gross = self.clean - converted;
        let carry = self.income - repo * self.exposure;
        Basis {
            gross,
            carry,
            net: gross - carry,
            irr: (self.income - gross) * self.inverse,
            invoice: converted + self.delivery_accrued,
        }
    }
    /// Contiguous scenario grid. One funding rate per futures quote.
    pub fn sweep(self, futures: &[f64], rates: &[f64], net: &mut [f64], irr: &mut [f64]) {
        let n = futures.len();
        assert!(rates.len() == n && net.len() == n && irr.len() == n);
        let (prices, f_tail) = futures.as_chunks::<8>();
        let (funding, r_tail) = rates.as_chunks::<8>();
        let (costs, n_tail) = net.as_chunks_mut::<8>();
        let (yields, i_tail) = irr.as_chunks_mut::<8>();
        for block in 0..prices.len() {
            for j in 0..8 {
                let b = self.quote(prices[block][j], funding[block][j]);
                costs[block][j] = b.net;
                yields[block][j] = b.irr;
            }
        }
        for i in 0..f_tail.len() {
            let b = self.quote(f_tail[i], r_tail[i]);
            n_tail[i] = b.net;
            i_tail[i] = b.irr;
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub enum Rank {
    Net,
    Repo,
}
/// In-place, best first. Instrument ID resolves ties deterministically.
pub fn rank(rows: &mut [(&str, Basis)], by: Rank) -> Result<()> {
    if rows
        .iter()
        .any(|(_, b)| !b.net.is_finite() || !b.irr.is_finite())
    {
        return Err("nonfinite basis");
    }
    rows.sort_unstable_by(|(i, a), (j, b)| {
        match by {
            Rank::Net => a.net.partial_cmp(&b.net).unwrap(),
            Rank::Repo => b.irr.partial_cmp(&a.irr).unwrap(),
        }
        .then(i.cmp(j))
    });
    Ok(())
}

/// Present value and central one-basis-point price change per 100.
/// Each pair contains years to payment and total cash including redemption.
pub fn risk(flows: &[(f64, f64)], yield_rate: f64, frequency: u8) -> Result<(f64, f64)> {
    let k = f64::from(frequency);
    if flows.is_empty() || k == 0. || yield_rate - 0.0001 <= -k || !yield_rate.is_finite() {
        return Err("invalid yield or frequency");
    }
    let mut pv = 0.;
    let mut dv = 0.;
    for &(years, amount) in flows {
        if years <= 0. || amount < 0. || !years.is_finite() || !amount.is_finite() {
            return Err("invalid cash flow");
        }
        let price = |y: f64| amount * (-k * years * (y / k).ln_1p()).exp();
        pv += price(yield_rate);
        dv += (price(yield_rate - 0.0001) - price(yield_rate + 0.0001)) / 2.;
    }
    if !pv.is_finite() || !dv.is_finite() {
        return Err("risk overflow");
    }
    Ok((pv, dv))
}
/// Contracts short for a long position. Beta is d(yield cash)/d(yield CTD).
pub fn hedge(
    cash_dv01: f64,
    face: f64,
    ctd_dv01: f64,
    lot: f64,
    factor: f64,
    beta: f64,
) -> Result<f64> {
    let n = cash_dv01 * face * factor * beta / (ctd_dv01 * lot);
    if cash_dv01 < 0.
        || !(ctd_dv01 * lot).is_finite()
        || ctd_dv01 <= 0.
        || lot <= 0.
        || factor <= 0.
        || !n.is_finite()
        || !lot.is_finite()
        || !ctd_dv01.is_finite()
    {
        return Err("invalid hedge");
    }
    Ok(n)
}

/// OLS slope with intercept on aligned yield changes (cash, CTD).
pub fn yield_beta(changes: &[(f64, f64)]) -> Result<f64> {
    let (mut mx, mut my, mut xx, mut xy) = (0., 0., 0., 0.);
    for (i, &(y, x)) in changes.iter().enumerate() {
        let n = (i + 1) as f64;
        let dx = x - mx;
        mx += dx / n;
        my += (y - my) / n;
        xx += dx * (x - mx);
        xy += dx * (y - my);
    }
    if xx <= 0. || !xx.is_finite() || !(xy / xx).is_finite() {
        return Err("undefined yield regression");
    }
    Ok(xy / xx)
}
