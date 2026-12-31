use crate::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date(i32, i32, i32);
fn days(y: i32, m: i32) -> i32 {
    match m {
        2 => 28 + i32::from(y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
impl Date {
    pub fn new(y: i32, m: i32, d: i32) -> Result<Self> {
        if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=days(y, m)).contains(&d) {
            return Err("invalid Gregorian date");
        }
        Ok(Self(y, m, d))
    }
    fn month(self) -> i32 {
        self.0 * 12 + self.1 - 1
    }
    fn shift(self, k: i32) -> Self {
        let t = self.month() + k;
        let (y, m) = (t.div_euclid(12), t.rem_euclid(12) + 1);
        Self(y, m, self.2.min(days(y, m)))
    }
    fn ordinal(self) -> i32 {
        let y = self.0 - 1;
        365 * y + y / 4 - y / 100
            + y / 400
            + (1..self.1).map(|m| days(self.0, m)).sum::<i32>()
            + self.2
    }
    pub fn until(self, end: Self) -> i32 {
        end.ordinal() - self.ordinal()
    }
}
impl std::str::FromStr for Date {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self> {
        let mut fields = s.split('-').map(|v| v.parse::<i32>().ok());
        let [Some(Some(y)), Some(Some(m)), Some(Some(d)), None] =
            [fields.next(), fields.next(), fields.next(), fields.next()]
        else {
            return Err("expected YYYY-MM-DD");
        };
        Self::new(y, m, d)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contract {
    ZT,
    ZF,
    ZN,
    TN,
    ZB,
    UB,
    Schatz,
    Bobl,
    Bund,
    Buxl,
    LongGilt,
    Jgb,
}
use Contract::*;
/// Caller certifies issuer, instrument type, listing and exchange-specific exclusions.
/// Outstanding is nominal local currency at the applicable exchange cutoff.
#[derive(Clone, Copy, Debug)]
pub struct Issue {
    pub issue: Date,
    pub maturity: Date,
    pub original_months: u32,
    pub outstanding: u64,
    pub approved: bool,
}
impl Contract {
    pub fn eligible(self, d: Date, b: Issue) -> bool {
        let m = b.maturity;
        let first = Date(d.0, d.1, 1);
        let term = b.original_months;
        if !b.approved || b.issue > d || m <= d || term == 0 {
            return false;
        }
        let within = |lo, hi| m >= d.shift(lo) && m <= d.shift(hi);
        match self {
            ZT => term <= 63 && m >= first.shift(21) && m <= Date(d.0 + 2, d.1, days(d.0 + 2, d.1)),
            ZF => term <= 63 && m >= first.shift(50),
            ZN => m >= first.shift(78) && m < first.shift(96),
            TN => term == 120 && m >= first.shift(113) && m <= first.shift(120),
            ZB => m >= first.shift(180) && m < first.shift(300),
            UB => m >= first.shift(300),
            Schatz | Bobl | Bund | Buxl => {
                b.outstanding >= 4_000_000_000
                    && (self == Buxl || term <= 132)
                    && match self {
                        Schatz => within(21, 27),
                        Bobl => within(54, 66),
                        Bund => within(102, 126),
                        _ => within(288, 420),
                    }
            }
            LongGilt => {
                b.outstanding >= 1_500_000_000 && m >= first.shift(105) && m <= first.shift(156)
            }
            Jgb => {
                (84..132).contains(&term)
                    && m >= d.shift(84)
                    && m < d.shift(132)
                    && d.month() - b.issue.month() >= 3
            }
        }
    }

    /// Regular, cum-dividend cash flows. Use venue functions for nonstandard coupons.
    pub fn factor(self, d: Date, m: Date, c: f64) -> Result<f64> {
        if m <= d || !c.is_finite() || c < 0. {
            return Err("invalid maturity or coupon");
        }
        let months = m.month() - d.month();
        let first = Date(d.0, d.1, 1);
        let cf = match self {
            ZT | ZF | ZN | TN | ZB | UB => {
                let step = if matches!(self, ZT | ZF) { 1 } else { 3 };
                let t = months / step * step;
                // Compare the unscaled input against the decimal midpoint.
                // For example 0.035625 * 800 rounds just below 28.5.
                let units = (c * 800.).floor();
                let half = (units + f64::from(c >= (units + 0.5) / 800.)) / 1600.;
                let n = (t + 5) / 6;
                let f = f64::from(t - (n - 1) * 6) / 6.;
                let p = 1.03_f64.powi(1 - n);
                round(
                    (half + half / 0.03 * (1. - p) + p) / 1.03_f64.powf(f) - half * (1. - f),
                    1e4,
                )
            }
            Schatz | Bobl | Bund | Buxl => return self.eurex(d, m, c, None),
            LongGilt => {
                let (prev, next, n) = period(first, m, 6);
                let f = f64::from(first.until(next)) / f64::from(prev.until(next));
                return gilt(f, n as u32, c, c / 2., c / 2., c / 2. * (1. - f));
            }
            Jgb => return jgb(c, months, (months + 5) / 6, (months - 1) % 6 + 1, false),
        };
        checked(cf)
    }

    /// Optional interest start for an irregular first coupon, next coupon on regular grid.
    pub fn eurex(self, d: Date, m: Date, c: f64, start: Option<Date>) -> Result<f64> {
        let y: f64 = match self {
            Buxl => 0.04,
            Schatz | Bobl | Bund => 0.06,
            _ => return Err("expected German contract"),
        };
        if m <= d || !c.is_finite() || c < 0. || start.is_some_and(|s| s > d) {
            return Err("invalid German cash flows");
        }
        let (prev, next, n) = period(d, m, 12);
        if start.is_some_and(|s| s < prev.shift(-12)) {
            return Err("interest start outside first coupon window");
        }
        let a = |s: Date| {
            f64::from(s.until(prev))
                / f64::from(if s > prev {
                    prev.until(next)
                } else {
                    next.shift(-24).until(prev)
                })
        };
        let f = 1. + a(d);
        let h = start.map_or(0., a);
        let t = (1. + y).powi(-n);
        checked(round(
            (c / y * (1. + y - t) + t + c * h) / (1. + y).powf(f) - c * (1. + h - f),
            1e6,
        ))
    }
}
fn period(d: Date, m: Date, step: i32) -> (Date, Date, i32) {
    let mut n = (m.month() - d.month()) / step;
    if m.shift(-step * n) <= d {
        n -= 1
    }
    (m.shift(-step * (n + 1)), m.shift(-step * n), n)
}
fn checked(x: f64) -> Result<f64> {
    if x > 0. && x.is_finite() {
        Ok(x)
    } else {
        Err("invalid conversion factor")
    }
}
fn round(x: f64, scale: f64) -> f64 {
    (x * scale).round() / scale
}
/// ICE fully paid gilts. Quasi-coupon fraction remaining, periods after next,
/// annual rate, first two entitlements and accrued interest (all per unit par).
pub fn gilt(f: f64, n: u32, c: f64, d1: f64, d2: f64, ai: f64) -> Result<f64> {
    if !(0.0..=1.).contains(&f) || n == 0 || n > i32::MAX as u32 || c < 0. || d1 < 0. || d2 < 0. {
        return Err("invalid gilt schedule");
    }
    let v = 1. / 1.02_f64;
    let t = v.powi(n as i32);
    checked(round(
        v.powf(f) * (d1 + v * d2 + c / 0.04 * (v - t) + t) - ai,
        1e7,
    ))
}
/// JPX attachment variables before any first-coupon adjustment.
pub fn jgb(rate: f64, months: i32, payments: i32, next: i32, before_first: bool) -> Result<f64> {
    if !(0.0..=1.0).contains(&rate)
        || !(1..=132).contains(&months)
        || !(1..=22).contains(&payments)
        || !(1..=12).contains(&next)
    {
        return Err("invalid JGB schedule");
    }
    let extra = i32::from(before_first && months > 120);
    // Decimal coupon and exchange divisions in scaled integers. Avoid losing
    // the last published digit when a binary float lies just below a boundary.
    const SCALE: i128 = 10_000_000_000;
    let a = (rate * 100. * SCALE as f64).round() as i128;
    let power = |k: i32| {
        let mut x = SCALE * SCALE;
        for _ in 0..k {
            x = x * 103 / 100
        }
        x
    };
    let growth = power(payments + extra) / SCALE - SCALE;
    let numerator = (a * 100 / 6) * growth / SCALE + 100 * SCALE;
    let full = power(months / 6);
    // floor(10^18 * (103/100)^(r/6)), r=0..5. Keep 18 guard-scale
    // digits in both operands before the required ten-place truncation.
    const ROOTS: [i128; 6] = [
        1_000_000_000_000_000_000,
        1_004_938_622_031_196_978,
        1_009_901_634_049_960_980,
        1_014_889_156_509_221_946,
        1_019_901_310_456_781_308,
        1_024_938_217_538_249_838,
    ];
    let df = (full / 100) * ROOTS[(months % 6) as usize] / 10_i128.pow(26);
    let accrued = a * i128::from(6 - next + 6 * extra) / 1200;
    let units = numerator * SCALE / (df * 100) - accrued;
    checked((units / 10000) as f64 / 1e6)
}
