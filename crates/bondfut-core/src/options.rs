//! Three-factor recombining lattice in present-value units. Each step adds
//! independent +/-1 shocks. Loadings map those shocks to correlated bond P&L.
use crate::Result;

#[derive(Clone, Copy, Debug, serde::Deserialize)]
pub struct Delivery {
    /// Discounted short delivery profit at the central state (minus BNOC).
    pub profit: f64,
    /// Discounted invoice minus cash price change for each factor per step.
    pub loading: [f64; 3],
    /// Transitory discounted cash changes after the futures close. Only for wild cards.
    #[serde(default)]
    pub after_close: [f64; 3],
}
impl Delivery {
    pub fn from_basis(
        net: f64,
        discount: f64,
        cf: f64,
        futures: [f64; 3],
        cash: [f64; 3],
    ) -> Result<Self> {
        if !discount.is_finite() || discount <= 0. || !cf.is_finite() || cf <= 0. {
            return Err("invalid discount or factor");
        }
        let row = Self {
            profit: -discount * net,
            loading: std::array::from_fn(|i| discount * (cf * futures[i] - cash[i])),
            after_close: [0.; 3],
        };
        if !row.valid() {
            return Err("invalid delivery");
        }
        Ok(row)
    }
    fn valid(self) -> bool {
        self.profit.is_finite()
            && self
                .loading
                .iter()
                .chain(&self.after_close)
                .all(|x| x.is_finite())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub enum Window {
    WildCard,
    Settlement,
    MonthEnd,
}
#[derive(Clone, Copy, Debug)]
pub struct Exercise<'a> {
    /// Number of independent shock steps elapsed since valuation.
    pub step: usize,
    pub window: Window,
    pub bonds: &'a [Delivery],
}
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Value {
    pub fixed: f64,
    pub quality: f64,
    pub wild_card: f64,
    pub month_end: f64,
    pub optimal: f64,
}

/// Compare fixed delivery at settlement, basket at settlement, early notice
/// plus settlement, then all windows. The last enabled exercise is compulsory.
pub fn value(events: &[Exercise<'_>]) -> Result<Value> {
    use Window::*;
    let final_fix = events
        .iter()
        .position(|e| e.window == Settlement)
        .ok_or("missing settlement")?;
    let basket = events[final_fix].bonds;
    for (i, e) in events.iter().enumerate() {
        if e.step > 96
            || (i > 0 && events[i - 1].step >= e.step)
            || e.bonds.is_empty()
            || e.bonds.iter().any(|b| !b.valid())
            || (e.window != WildCard && e.bonds.iter().any(|b| b.after_close != [0.; 3]))
            || (i < final_fix && e.window != WildCard)
            || (i > final_fix && e.window != MonthEnd)
        {
            return Err("invalid exercise grid or basket");
        }
    }
    let fixed = basket
        .iter()
        .map(|b| b.profit)
        .fold(f64::NEG_INFINITY, f64::max);
    let width = events.last().unwrap().step + 1;
    let mut work = vec![0.; width.pow(3)];
    let switch = solve(&events[final_fix..=final_fix], &mut work);
    let early = if final_fix == 0 {
        switch
    } else {
        solve(&events[..=final_fix], &mut work)
    };
    let optimal = if final_fix + 1 == events.len() {
        early
    } else {
        solve(events, &mut work)
    };
    if ![optimal, switch - fixed, early - switch, optimal - early]
        .iter()
        .all(|v| v.is_finite())
    {
        return Err("option overflow");
    }
    Ok(Value {
        fixed,
        quality: switch - fixed,
        wild_card: early - switch,
        month_end: optimal - early,
        optimal,
    })
}

fn solve(mut events: &[Exercise<'_>], v: &mut [f64]) -> f64 {
    let last = events.last().unwrap().step;
    // Compact each smaller cube in place. Every successor index is >= its parent.
    for t in (0..=last).rev() {
        let exercise = events.last().filter(|e| e.step == t);
        let w = t + 1;
        let s = w + 1;
        let plane = s * s;
        let shock = |i: usize| (2 * i) as f64 - t as f64;
        for i in 0..w {
            for j in 0..w {
                for k in 0..w {
                    let p = (i * s + j) * s + k;
                    let mut best = if t == last {
                        f64::NEG_INFINITY
                    } else {
                        let pair = |a: usize| v[a] + v[a + 1];
                        (pair(p) + pair(p + s) + pair(p + plane) + pair(p + plane + s)) * 0.125
                    };
                    if let Some(e) = exercise {
                        let payoff = |b: &Delivery| {
                            let [a, beta, c] = b.loading;
                            b.profit + a * shock(i) + beta * shock(j) + c * shock(k)
                        };
                        if e.window == Window::WildCard {
                            // The invoice is fixed. Observe the cash move before
                            // choosing whether to give notice and which bond to tender.
                            let mut branches = [best; 8];
                            for b in e.bonds {
                                let base = payoff(b);
                                let [x, y, z] = b.after_close;
                                for (mask, v) in branches.iter_mut().enumerate() {
                                    let sign = |bit: usize| if mask & bit == 0 { -1. } else { 1. };
                                    *v = v.max(base - sign(1) * x - sign(2) * y - sign(4) * z);
                                }
                            }
                            best = branches.iter().sum::<f64>() * 0.125;
                        } else {
                            for b in e.bonds {
                                best = best.max(payoff(b))
                            }
                        }
                    }
                    v[(i * w + j) * w + k] = best;
                }
            }
        }
        if exercise.is_some() {
            events = &events[..events.len() - 1]
        }
    }
    v[0]
}

/// Joint, one-step PCA calibration. Each input column is a synchronous series
/// of *price changes*, including futures if its settlement is still floating.
/// Use a single fit for all instruments so the factor coordinates agree.
#[derive(Debug, serde::Serialize)]
pub struct Calibration {
    pub loadings: Vec<[f64; 3]>,
    pub explained_fraction: f64,
    pub rank: usize,
}

pub fn calibrate(changes: &[Vec<f64>]) -> Result<Calibration> {
    use nalgebra::DMatrix;
    let n = changes.first().ok_or("no price changes")?.len();
    if n < 2
        || changes
            .iter()
            .any(|v| v.len() != n || v.iter().any(|x| !x.is_finite()))
    {
        return Err("expected aligned finite price changes");
    }
    let means: Vec<_> = changes
        .iter()
        .map(|v| v.iter().sum::<f64>() / n as f64)
        .collect();
    let data = DMatrix::from_fn(n, changes.len(), |i, j| changes[j][i] - means[j]);
    let scale = data.amax();
    if scale == 0. || !data.iter().all(|x| x.is_finite()) {
        return Err("degenerate calibration");
    }
    let svd = (data / scale)
        .try_svd(false, true, 1e-15, 1000)
        .ok_or("calibration failed")?;
    let s = &svd.singular_values;
    let rank = svd.rank(s[0] * (n.max(changes.len()) as f64) * f64::EPSILON);
    let vt = svd.v_t.ok_or("missing factor vectors")?;
    let norm = scale / ((n - 1) as f64).sqrt();
    let loadings: Vec<_> = (0..changes.len())
        .map(|j| {
            std::array::from_fn(|i| {
                if i < rank {
                    norm * vt[(i, j)] * s[i]
                } else {
                    0.
                }
            })
        })
        .collect();
    if !loadings.iter().flatten().all(|v| v.is_finite()) {
        return Err("calibration overflow");
    }
    Ok(Calibration {
        loadings,
        rank,
        explained_fraction: s.iter().take(rank.min(3)).map(|x| x * x).sum::<f64>()
            / s.norm_squared(),
    })
}
