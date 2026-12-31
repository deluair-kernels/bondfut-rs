//! Yield-change regression with intercept. Inference for the slope only.
use crate::Result;
use nalgebra::DMatrix;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy)]
pub enum Se<'a> {
    Classical,
    Hc(u8),
    Cluster(u8, &'a [u32]),
    Hac(usize),
    Pairs { draws: usize, seed: u64 },
}

#[derive(serde::Serialize, Debug)]
pub struct Fit {
    pub n: usize,
    pub intercept: f64,
    pub slope: f64,
    pub se: f64,
    pub r_squared: Option<f64>,
    pub max_leverage: f64,
    pub residual_sd: f64,
}

/// Center and scale before thin SVD. Reject unidentified slopes rather than
/// returning a minimum-norm hedge. Inputs are (cash, futures underlying).
pub fn fit(changes: &[(f64, f64)], method: Se<'_>) -> Result<Fit> {
    let n = changes.len();
    if n < 3
        || changes
            .iter()
            .any(|(y, x)| !y.is_finite() || !x.is_finite())
    {
        return Err("need three finite pairs");
    }
    let nf = n as f64;
    let mx = changes.iter().map(|p| p.1).sum::<f64>() / nf;
    let my = changes.iter().map(|p| p.0).sum::<f64>() / nf;
    let scale = changes.iter().map(|p| p.1.abs()).fold(0., f64::max);
    if scale == 0. || !mx.is_finite() || !my.is_finite() {
        return Err("degenerate yields");
    }
    let design = DMatrix::from_fn(n, 2, |i, j| {
        if j == 0 {
            1.
        } else {
            (changes[i].1 - mx) / scale
        }
    });
    let svd = design.try_svd(true, true, 1e-15, 100).ok_or("SVD failed")?;
    let tol = svd.singular_values[0] * nf * f64::EPSILON;
    if svd.rank(tol) != 2 {
        return Err("rank deficient yields");
    }
    let pinv = svd.pseudo_inverse(tol)?;
    let y: Vec<_> = changes.iter().map(|p| p.0 - my).collect();
    let z: Vec<_> = changes.iter().map(|p| (p.1 - mx) / scale).collect();
    let b = (0..n).map(|i| pinv[(1, i)] * y[i]).sum::<f64>();
    let slope = b / scale;
    let zz = z.iter().map(|v| v * v).sum::<f64>();
    let e: Vec<_> = (0..n).map(|i| y[i] - b * z[i]).collect();
    let scores: Vec<_> = (0..n).map(|i| z[i] * e[i] / zz).collect();
    let h = |i: usize| 1. / nf + z[i] * z[i] / zz;
    let squares = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>();
    let rss = squares(&e);
    let tss = squares(&y);
    let var = match method {
        Se::Classical => rss / (nf - 2.) / zz,
        Se::Hc(k @ 0..=3) => {
            let mut sum = 0.;
            for (i, s) in scores.iter().enumerate() {
                let d = 1. - h(i);
                if k >= 2 && d <= 1e-12 {
                    return Err("unit leverage");
                }
                sum += s * s
                    / match k {
                        2 => d,
                        3 => d * d,
                        _ => 1.,
                    };
            }
            if k == 1 { sum * nf / (nf - 2.) } else { sum }
        }
        Se::Hac(lag) if lag < n => {
            let mut sum = squares(&scores);
            for l in 1..=lag {
                let cov = (l..n).map(|i| scores[i] * scores[i - l]).sum::<f64>();
                sum += 2. * (1. - l as f64 / (lag + 1) as f64) * cov;
            }
            sum
        }
        Se::Cluster(k @ 1..=3, groups) if groups.len() == n => {
            // Use Q=[1/sqrt(n),z/sqrt(zz)]. Non-unit eigenvalues of
            // I-Q_g Q_g' can be handled in the 2x2 column space.
            let mut blocks = BTreeMap::new();
            for (i, g) in groups.iter().enumerate() {
                let (gram, score) = blocks
                    .entry(g)
                    .or_insert((nalgebra::Matrix2::zeros(), nalgebra::Vector2::zeros()));
                let q = nalgebra::Vector2::new(nf.sqrt().recip(), z[i] / zz.sqrt());
                *gram += q * q.transpose();
                *score += q * e[i];
            }
            let count = blocks.len() as f64;
            if count < 2. {
                return Err("need two clusters");
            }
            let mut sum = 0.;
            for (gram, mut score) in blocks.into_values() {
                if k > 1 {
                    let eig = (nalgebra::Matrix2::<f64>::identity() - gram).symmetric_eigen();
                    if eig.eigenvalues.min() <= 1e-12 {
                        return Err("singular cluster leverage");
                    }
                    let power = if k == 2 { -0.5 } else { -1. };
                    score = eig.eigenvectors
                        * nalgebra::Matrix2::from_diagonal(&eig.eigenvalues.map(|v| v.powf(power)))
                        * eig.eigenvectors.transpose()
                        * score;
                }
                sum += score[1].powi(2) / zz;
            }
            sum * match k {
                1 => count / (count - 1.) * (nf - 1.) / (nf - 2.),
                3 => (count - 1.) / count,
                _ => 1.,
            }
        }
        Se::Pairs { draws, mut seed } if draws >= 2 => {
            let (mut mean, mut ss) = (0., 0.);
            let mut pairs = vec![(0., 0.); n];
            for i in 1..=draws {
                for pair in &mut pairs {
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    let idx = ((seed as u128 * n as u128) >> 64) as usize;
                    *pair = (y[idx], z[idx]);
                }
                let beta = crate::yield_beta(&pairs)?;
                let dx = beta - mean;
                mean += dx / i as f64;
                ss += dx * (beta - mean);
            }
            ss / (draws - 1) as f64
        }
        _ => return Err("invalid variance settings"),
    };
    let result = Fit {
        n,
        slope,
        intercept: my - slope * mx,
        se: var.sqrt() / scale,
        r_squared: (tss > 0.).then_some(1. - rss / tss),
        residual_sd: (rss / (nf - 2.)).sqrt(),
        max_leverage: (0..n).map(h).fold(0., f64::max),
    };
    if ![slope, result.intercept, result.se, result.residual_sd, tss]
        .iter()
        .all(|x| x.is_finite())
    {
        return Err("regression overflow");
    }
    Ok(result)
}
