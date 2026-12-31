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
