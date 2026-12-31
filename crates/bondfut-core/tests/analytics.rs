use bondfut_core::{Contract::*, options::*, *};
fn date(d: &str) -> Date {
    d.parse().unwrap()
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-11, "{a} != {b}")
}

#[test]
fn exchange_examples() {
    for (contract, d, m, c, expected) in [
        (ZT, "2023-12-01", "2025-09-30", 0.05, 0.9835),
        (ZF, "2024-03-01", "2028-05-31", 0.03625, 0.9135),
        (ZN, "2023-12-01", "2030-08-31", 0.04125, 0.9003),
        (TN, "2023-12-01", "2033-11-15", 0.045, 0.8904),
        (ZB, "2024-03-01", "2039-08-15", 0.045, 0.8514),
        (UB, "2023-12-01", "2049-11-15", 0.02375, 0.5276),
        (Bund, "2004-09-10", "2013-07-04", 0.0375, 0.849220),
        (LongGilt, "2023-12-01", "2033-01-31", 0.0325, 0.9428852),
        (LongGilt, "2023-12-01", "2033-07-31", 0.00875, 0.7515053),
        (LongGilt, "2023-12-01", "2034-09-07", 0.045, 1.0433384),
        (Jgb, "2018-03-20", "2025-03-20", 0.004, 0.683709),
        (Jgb, "2018-03-20", "2025-06-20", 0.004, 0.674650),
        (Jgb, "2018-03-20", "2027-03-20", 0.001, 0.594271),
    ] {
        assert_eq!(
            contract.factor(date(d), date(m), c).unwrap(),
            expected,
            "{contract:?} {m}"
        );
    }
}

#[test]
fn grade_boundaries_and_par() {
    let d = date("2024-03-10");
    let issue = |m, term| Issue {
        issue: date("2023-03-10"),
        maturity: date(m),
        original_months: term,
        outstanding: 4_000_000_000,
        approved: true,
    };
    for (c, m, term, y) in [
        (Schatz, "2026-03-10", 36, 0.06),
        (Bobl, "2029-03-10", 72, 0.06),
        (Bund, "2034-03-10", 132, 0.06),
        (Buxl, "2054-03-10", 372, 0.04),
    ] {
        let b = issue(m, term);
        assert!(c.eligible(d, b));
        assert!(!c.eligible(
            d,
            Issue {
                outstanding: b.outstanding - 1,
                ..b
            }
        ));
        near(c.factor(d, b.maturity, y).unwrap(), 1.);
    }
    let boundary = issue("2049-03-01", 360);
    assert!(!ZB.eligible(d, boundary) && UB.eligible(d, boundary));
    assert!(ZT.eligible(d, issue("2026-03-31", 36)));
    assert!(!ZT.eligible(d, issue("2026-04-01", 37)));
    assert!(!ZN.eligible(d, issue("2032-03-01", 120)));
    assert!(!Jgb.eligible(
        d,
        Issue {
            issue: date("2024-01-01"),
            ..issue("2034-03-20", 120)
        }
    ));
    assert!(!LongGilt.eligible(
        d,
        Issue {
            approved: false,
            ..issue("2034-03-20", 132)
        }
    ));
    assert!(Date::new(2100, 2, 29).is_err());
    assert_eq!(date("2024-02-28").until(date("2024-03-01")), 2);
}

#[test]
fn repo_cash_identity_and_ranking() {
    let trade = Trade {
        settle: date("2004-08-25"),
        delivery: date("2004-09-10"),
        day_basis: 360,
        clean: 96.30,
        accrued: 3.75 * 52. / 365.,
        delivery_accrued: 3.75 * 68. / 365.,
        factor: 0.849220,
    };
    let roll = trade.prepare(&[]).unwrap();
    let q = roll.quote(113.31, 0.021);
    let (mut net, mut irr) = ([0.; 11], [0.; 11]);
    roll.sweep(&[113.31; 11], &[0.021; 11], &mut net, &mut irr);
    assert_eq!(net, [q.net; 11]);
    assert_eq!(irr, [q.irr; 11]);
    near(
        ((trade.clean - q.carry) / trade.factor * 100.).round() / 100.,
        113.31,
    );
    near(roll.quote(113.31, q.irr).net, 0.);
    let earlier = Trade {
        settle: date("2004-06-30"),
        accrued: 3.75 * 362. / 366.,
        ..trade
    };
    let payment = Coupon {
        paid: date("2004-07-04"),
        amount: 3.75,
    };
    let b = earlier.prepare(&[payment]).unwrap().quote(113.31, 0.021);
    near(
        (earlier.clean + earlier.accrued) * (1. + 72. * b.irr / 360.),
        b.invoice + 3.75 * (1. + 68. * b.irr / 360.),
    );
    assert!(earlier.prepare(&[payment, payment]).is_err());
    let mut rows = [("short", q), ("long", b)];
    rank(&mut rows, Rank::Repo).unwrap();
    assert!(rows[0].1.irr >= rows[1].1.irr);
    rank(&mut rows, Rank::Net).unwrap();
    assert!(rows[0].1.net <= rows[1].1.net);
}
#[test]
fn dv01_and_hedge() {
    near(yield_beta(&[(-1., -1.), (1., 0.), (3., 1.)]).unwrap(), 2.);
    assert!(yield_beta(&[(1., 0.), (2., 0.)]).is_err());
    let (p, dv) = risk(&[(1., 100.)], 0., 1).unwrap();
    near(p, 100.);
    near(dv, 0.01 / (1. - 1e-8));
    near(hedge(dv, 100., dv, 100., 0.849220, 1.).unwrap(), 0.849220);
    near(
        hedge(dv, 100., dv, 100., 0.849220, 2.).unwrap(),
        2. * 0.849220,
    );
}

#[test]
fn exercise_by_enumeration() {
    // Exact symmetric payoff identities, in units of one shock.
    let row = |x| Delivery {
        profit: 0.,
        loading: x,
        after_close: [0.; 3],
    };
    let close = [row([1., 1., 1.]), row([-1., -1., -1.])];
    let early = [Delivery {
        after_close: [4., 0., 0.],
        ..row([0.; 3])
    }];
    let late = [row([3., 0., 0.]), row([-3., 0., 0.])];
    let grid = [
        Exercise {
            step: 0,
            window: Window::WildCard,
            bonds: &early,
        },
        Exercise {
            step: 1,
            window: Window::Settlement,
            bonds: &close,
        },
        Exercise {
            step: 2,
            window: Window::MonthEnd,
            bonds: &late,
        },
    ];
    let v = value(&grid).unwrap();
    // E|X+Y+Z| = (2*3 + 6*1)/8. Waiting to step two gives 3 in every step-one state.
    near(v.quality, 1.5);
    near(v.wild_card, (4. - 1.5) / 2.);
    near(v.month_end, (3. - 1.5) / 2.);
    near(v.optimal, 3.5);
    assert!(value(&grid[..1]).is_err());
}

#[test]
fn boundaries_rounding_and_ex_dividend() {
    let d = date("2024-03-01");
    let m = date("2028-05-31");
    assert_eq!(ZF.factor(d, m, 0.035625), ZF.factor(d, m, 0.03625));
    assert_eq!(
        ZF.factor(d, m, 0.035625_f64.next_down()),
        ZF.factor(d, m, 0.035)
    );
    assert_ne!(ZF.factor(d, m, 0.035625), ZF.factor(d, m, 0.035));
    // JPX before-first 10Y+ schedule changes both payment count and next date.
    assert_eq!(jgb(0.015, 123, 20, 9, true), jgb(0.015, 123, 21, 3, false));
    assert!(jgb(0.01, 133, 20, 3, false).is_err());
    let cum = gilt(0.02, 18, 0.04, 0.02, 0.02, 0.0196).unwrap();
    let ex = gilt(0.02, 18, 0.04, 0., 0.02, -0.0004).unwrap();
    assert!((ex - cum - 0.02 * (1. - 1.02_f64.powf(-0.02))).abs() < 1e-7);
    assert!(Bund.eurex(d, m, 0.03, Some(date("2018-01-01"))).is_err());
    assert!(Bund.factor(d, m, f64::NAN).is_err());
    for (c, term, lo, hi) in [
        (ZF, 63, "2028-05-01", "2028-04-30"),
        (TN, 120, "2033-08-01", "2033-07-31"),
        (LongGilt, 132, "2032-12-01", "2032-11-30"),
        (Jgb, 120, "2031-03-01", "2031-02-28"),
    ] {
        let b = Issue {
            issue: date("2023-01-01"),
            original_months: term,
            maturity: date(lo),
            outstanding: 1_500_000_000,
            approved: true,
        };
        assert!(c.eligible(d, b));
        assert!(!c.eligible(
            d,
            Issue {
                maturity: date(hi),
                ..b
            }
        ));
    }
}

#[test]
fn special_repo_and_signed_zero_ties() {
    let trade = Trade {
        settle: date("2024-02-28"),
        delivery: date("2024-03-01"),
        day_basis: 365,
        clean: 100.,
        factor: 1.,
        accrued: -0.1,
        delivery_accrued: 0.,
    };
    let roll = trade
        .prepare(&[Coupon {
            paid: trade.delivery,
            amount: 1.,
        }])
        .unwrap();
    let q = roll.quote(98., -0.02);
    near(q.carry, 1.1 + 0.02 * 99.9 * 2. / 365.);
    near(roll.quote(98., q.irr).net, 0.);
    let mut tied = [
        ("B", Basis { net: -0., ..q }),
        ("A", Basis { net: 0., ..q }),
    ];
    rank(&mut tied, Rank::Net).unwrap();
    assert_eq!(tied[0].0, "A");
    assert!(risk(&[(30., 100.)], -1.9999, 2).is_err());
    assert!(hedge(1., 1., f64::MAX, f64::MAX, 1., 1.).is_err());
}

#[test]
fn covariance_estimators() {
    use inference::{Se, fit};
    let pairs: Vec<_> = (0..40)
        .map(|i| (((i * 7) % 13) as f64, i as f64 - 10.))
        .collect();
    let groups: Vec<_> = (0..40).collect();
    let se = |s| fit(&pairs, s).unwrap().se;
    near(se(Se::Hac(0)), se(Se::Hc(0)));
    near(se(Se::Cluster(1, &groups)), se(Se::Hc(1)));
    near(se(Se::Cluster(2, &groups)), se(Se::Hc(2)));
    near(
        se(Se::Cluster(3, &groups)),
        (39. / 40_f64).sqrt() * se(Se::Hc(3)),
    );
    let group: Vec<_> = groups.iter().map(|g| g / 5).collect();
    let beta = yield_beta(&pairs).unwrap();
    let jackknife = (0..8)
        .map(|g| {
            let omit: Vec<_> = pairs
                .iter()
                .zip(&group)
                .filter(|(_, j)| **j != g)
                .map(|(p, _)| *p)
                .collect();
            (yield_beta(&omit).unwrap() - beta).powi(2)
        })
        .sum::<f64>();
    near(se(Se::Cluster(3, &group)), (7. * jackknife / 8.).sqrt());
    let boot = Se::Pairs {
        draws: 200,
        seed: 42,
    };
    assert!(se(boot) > 0.);
    near(se(boot), se(boot));
    assert!(fit(&pairs, Se::Cluster(1, &[1; 40])).is_err());
    assert!(fit(&[(1., 1.), (2., 1.), (3., 1.)], Se::Classical).is_err());
    assert!(fit(&[(1., 1.), (2., 1.), (3., 2.)], Se::Hc(3)).is_err());
}

#[test]
fn joint_pca_covariance_and_rank() {
    let fit = calibrate(&[vec![-1., 0., 1.], vec![-2., 0., 2.], vec![1., -2., 1.]]).unwrap();
    assert_eq!(fit.rank, 2);
    near(fit.explained_fraction, 1.);
    let cov = |i: usize, j: usize| {
        (0..3)
            .map(|k| fit.loadings[i][k] * fit.loadings[j][k])
            .sum::<f64>()
    };
    near(cov(0, 1), 2.);
    near(cov(2, 2), 3.);
    near(cov(1, 2), 0.);
    assert!(calibrate(&[vec![1., 1.]]).is_err());
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/exercise.json");
    near(files::options(path).unwrap().optimal, 3.5)
}

#[test]
fn csv_json_missing_and_invalid_dates() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("bondfut-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let read = |file: &str, data: &str| {
        let path = dir.join(file);
        fs::write(&path, data).unwrap();
        files::panel(path.to_str().unwrap(), &["x"])
    };
    let c = read(
        "panel.csv",
        "Date,x,label\n2020-01-01,NA,a\n2020-01-02,2.5,\"test,one\"\n2020-01-03,,b\n",
    )
    .unwrap();
    let j=read("panel.json",r#"[{"Date":"2020-01-01","x":null},{"Date":"2020-01-02","x":2.5},{"Date":"2020-01-03","x":"NaN"}]"#).unwrap();
    assert_eq!(c.columns, j.columns);
    assert_eq!((c.skipped, j.skipped), (2, 2));
    for body in [
        "2020-01-02,1\n2020-01-02,2",
        "2020-02-30,3",
        "2020-02-20,inf",
        "2020-02-20,str",
    ] {
        assert!(read("panel.csv", &format!("Date,x\n{body}")).is_err());
    }
    fs::remove_dir_all(dir).unwrap();
}
