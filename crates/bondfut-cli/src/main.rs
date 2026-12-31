use bondfut_core::{
    Contract::{self, *},
    Coupon, Rank, Trade,
    files::{Output, basket, panel},
    history::History,
    inference::{Se, fit},
};
use serde_json::json;

fn contract(name: &str) -> Output<Contract> {
    [
        ZT, ZF, ZN, TN, ZB, UB, Schatz, Bobl, Bund, Buxl, LongGilt, Jgb,
    ]
    .into_iter()
    .find(|x| format!("{x:?}").eq_ignore_ascii_case(name))
    .ok_or("unknown contract".into())
}

fn run() -> Output<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let arg: Vec<_> = args.iter().map(String::as_str).collect();
    match arg.as_slice() {
        ["factor", name, d, m, c] => {
            println!(
                "{:.7}",
                contract(name)?.factor(d.parse()?, m.parse()?, c.parse()?)?
            );
        }
        [
            "basis",
            settle,
            delivery,
            days,
            price,
            ai,
            end,
            cf,
            f,
            r,
            payments @ ..,
        ] => {
            let trade = Trade {
                settle: settle.parse()?,
                delivery: delivery.parse()?,
                day_basis: days.parse()?,
                clean: price.parse()?,
                accrued: ai.parse()?,
                delivery_accrued: end.parse()?,
                factor: cf.parse()?,
            };
            let mut coupons = Vec::new();
            for pair in payments {
                let (d, a) = pair.split_once('=').ok_or("expected date=amount")?;
                coupons.push(Coupon {
                    paid: d.parse()?,
                    amount: a.parse()?,
                });
            }
            let b = trade.prepare(&coupons)?.quote(f.parse()?, r.parse()?);
            if ![b.gross, b.carry, b.net, b.irr, b.invoice]
                .iter()
                .all(|x| x.is_finite())
            {
                return Err("nonfinite quote".into());
            }
            println!(
                "gross,carry,net,irr,invoice\n{:.10},{:.10},{:.10},{:.10},{:.10}",
                b.gross, b.carry, b.net, b.irr, b.invoice
            );
        }
        ["basket", path, name, s, d, days, f, method] => {
            let by = match *method {
                "net" => Rank::Net,
                "repo" => Rank::Repo,
                _ => return Err("expected net or repo".into()),
            };
            println!(
                "{}",
                basket(
                    path,
                    contract(name)?,
                    s.parse()?,
                    d.parse()?,
                    days.parse()?,
                    f.parse()?,
                    by
                )?
            );
        }
        ["options", path] => {
            println!("{}", json!(bondfut_core::files::options(path)?));
        }
        ["history", path] => {
            let book = History::load(path)?;
            let mut values = vec![[0.; 2]; book.days()];
            book.quality(&mut values, 4);
            println!("{}", book.report(&values))
        }
        ["beta", path, cash, underlying, method] => {
            let p = panel(path, &[cash, underlying])?;
            let changes: Vec<_> = p.columns[0]
                .windows(2)
                .zip(p.columns[1].windows(2))
                .map(|(y, x)| (y[1] - y[0], x[1] - x[0]))
                .collect();
            let years = p
                .dates
                .iter()
                .skip(1)
                .map(|d| d.split('-').next().unwrap().parse())
                .collect::<Result<Vec<u32>, _>>()?;
            let se = match *method {
                "ols" => Se::Classical,
                m if m.starts_with("hc") => Se::Hc(m[2..].parse()?),
                m if m.starts_with("crv") => Se::Cluster(m[3..].parse()?, &years),
                m if m.starts_with("hac:") => Se::Hac(m[4..].parse()?),
                m if m.starts_with("pairs:") => Se::Pairs {
                    draws: m[6..].parse()?,
                    seed: 42,
                },
                _ => return Err("unknown SE method".into()),
            };
            println!(
                "{}",
                json!({"fit":fit(&changes,se)?,"skipped":p.skipped,"method":method})
            );
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
const USAGE: &str = "usage: bondfut factor CONTRACT DELIVERY MATURITY COUPON\n  bondfut basis SETTLE DELIVERY 360|365 CLEAN AI DELIVERY_AI CF FUTURES REPO [DATE=AMOUNT ...]\n  bondfut basket FILE CONTRACT SETTLE DELIVERY 360|365 FUTURES net|repo\n  bondfut options JSON\n  bondfut history FILE\n  bondfut beta FILE CASH CTD ols|hc0..hc3|crv1..crv3|hac:L|pairs:B";
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2)
    }
}
