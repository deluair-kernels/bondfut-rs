//! Flat records. CSV has a header. JSON is an array of objects.
use crate::{Contract, Coupon, Date, Issue, Rank, Trade, rank};
use flate2::read::MultiGzDecoder;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashSet, error::Error, fs::File, io::Read};

pub type Output<T> = std::result::Result<T, Box<dyn Error>>;

fn open(path: &str) -> Output<(&str, Box<dyn Read>)> {
    let file = File::open(path)?;
    let (name, stream): (&str, Box<dyn Read>) = match path.strip_suffix(".gz") {
        Some(name) => (name, Box::new(MultiGzDecoder::new(file))),
        None => (path, Box::new(file)),
    };
    Ok((name, stream))
}

fn records<T: serde::de::DeserializeOwned>(path: &str) -> Output<Vec<T>> {
    let (name, stream) = open(path)?;
    if name.ends_with(".json") {
        return Ok(serde_json::from_reader(stream)?);
    }
    Ok(csv_reader(stream)?
        .deserialize()
        .collect::<Result<_, _>>()?)
}

fn csv_reader(stream: Box<dyn Read>) -> Output<csv::Reader<Box<dyn Read>>> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(stream);
    let headers = reader.headers()?;
    if headers.iter().collect::<HashSet<_>>().len() != headers.len() {
        return Err("duplicate CSV columns".into());
    }
    Ok(reader)
}

fn number(x: &Value) -> Output<Option<f64>> {
    let x = match x {
        Value::Null => return Ok(None),
        Value::String(s) => return parse_cell(s),
        x => x.as_f64().ok_or("expected number")?,
    };
    if !x.is_finite() {
        return Err("infinite observation".into());
    }
    Ok(Some(x))
}

fn parse_cell(s: &str) -> Output<Option<f64>> {
    let s = s.trim();
    if ["", "na", "nan", "n/a", "null", "."]
        .iter()
        .any(|k| s.eq_ignore_ascii_case(k))
    {
        return Ok(None);
    }
    let x = s.parse::<f64>()?;
    if !x.is_finite() {
        return Err("nonfinite observation".into());
    }
    Ok(Some(x))
}

pub struct Panel {
    pub dates: Vec<String>,
    /// Column-major, in requested order. Complete cases only, in source units.
    pub columns: Vec<Vec<f64>>,
    pub skipped: usize,
}

pub fn panel(path: &str, names: &[&str]) -> Output<Panel> {
    if names.is_empty() {
        return Err("empty projection".into());
    }
    let mut out = Panel {
        dates: vec![],
        columns: vec![vec![]; names.len()],
        skipped: 0,
    };
    let mut last = None;
    let mut append = |date: &str, values: &[Option<f64>]| -> Output<()> {
        let d = date.parse::<Date>()?;
        if last.is_some_and(|p| p >= d) {
            return Err("dates must be strictly increasing".into());
        }
        last = Some(d);
        if values.iter().any(Option::is_none) {
            out.skipped += 1;
            return Ok(());
        }
        out.dates.push(date.to_owned());
        for (col, value) in out.columns.iter_mut().zip(values) {
            col.push(value.unwrap())
        }
        Ok(())
    };
    let mut cells = vec![None; names.len()];
    let (name, stream) = open(path)?;
    if name.ends_with(".json") {
        for row in
            serde_json::from_reader::<_, Vec<std::collections::HashMap<String, Value>>>(stream)?
        {
            let date = row
                .get("Date")
                .and_then(Value::as_str)
                .ok_or("expected Date column")?;
            for (cell, &key) in cells.iter_mut().zip(names) {
                *cell = number(
                    row.get(key)
                        .ok_or_else(|| format!("missing column {key}"))?,
                )?;
            }
            append(date, &cells)?;
        }
    } else {
        let mut csv = csv_reader(stream)?;
        let headers = csv.headers()?;
        let find = |key: &str| {
            headers
                .iter()
                .position(|h| h == key)
                .ok_or_else(|| format!("missing column {key}"))
        };
        let date = find("Date")?;
        let indices = names
            .iter()
            .map(|k| find(k))
            .collect::<Result<Vec<_>, _>>()?;
        let mut row = csv::StringRecord::new();
        while csv.read_record(&mut row)? {
            for (cell, &idx) in cells.iter_mut().zip(&indices) {
                *cell = parse_cell(&row[idx])?
            }
            append(&row[date], &cells)?;
        }
    }
    if out.dates.is_empty() {
        return Err("no complete dates".into());
    }
    Ok(out)
}

#[derive(Deserialize)]
struct Security {
    id: String,
    issue: String,
    maturity: String,
    original_months: u32,
    outstanding: u64,
    approved: bool,
    coupon: f64,
    clean: Value,
    accrued: Value,
    delivery_accrued: Value,
    repo: Value,
    #[serde(default)]
    payments: String,
}

/// One futures quote and settlement pair for the whole file. Missing quotes
/// are disclosed, malformed inputs fail the book.
pub fn basket(
    path: &str,
    contract: Contract,
    settle: Date,
    delivery: Date,
    days: u16,
    futures: f64,
    by: Rank,
) -> Output<Value> {
    if !futures.is_finite() || futures <= 0. {
        return Err("invalid futures".into());
    }
    let records = records::<Security>(path)?;
    let mut seen = HashSet::new();
    let mut excluded = vec![];
    let mut factors = std::collections::HashMap::new();
    let mut rows = vec![];
    for r in &records {
        let id = r.id.as_str();
        if id.trim().is_empty() || !seen.insert(id) {
            return Err("empty or duplicate id".into());
        }
        let issue = Issue {
            issue: r.issue.parse()?,
            maturity: r.maturity.parse()?,
            original_months: r.original_months,
            outstanding: r.outstanding,
            approved: r.approved,
        };
        if issue.issue > settle || !contract.eligible(delivery, issue) {
            excluded.push(json!({"id":id,"reason":"ineligible or unissued"}));
            continue;
        }
        let (Some(clean), Some(accrued), Some(delivery_accrued), Some(repo)) = (
            number(&r.clean)?,
            number(&r.accrued)?,
            number(&r.delivery_accrued)?,
            number(&r.repo)?,
        ) else {
            excluded.push(json!({"id":id,"reason":"missing quote"}));
            continue;
        };
        let factor = contract.factor(delivery, issue.maturity, r.coupon)?;
        let mut payments = vec![];
        for item in r.payments.split_whitespace() {
            let (date, amount) = item.split_once('=').ok_or("expected DATE=AMOUNT")?;
            payments.push(Coupon {
                paid: date.parse()?,
                amount: amount.parse()?,
            })
        }
        let roll = Trade {
            settle,
            delivery,
            day_basis: days,
            clean,
            accrued,
            delivery_accrued,
            factor,
        }
        .prepare(&payments)?;
        let b = roll.quote(futures, repo);
        if !b.invoice.is_finite() {
            return Err("invoice overflow".into());
        }
        factors.insert(id, factor);
        rows.push((id, b))
    }
    rank(&mut rows, by)?;
    let ctd = rows.first().ok_or("no eligible priced issues")?.0;
    let ranked:Vec<_>=rows.iter().map(|(id,b)|json!({"id":id,"factor":factors[id],"gross":b.gross,"carry":b.carry,"net":b.net,"irr":b.irr,"invoice":b.invoice})).collect();
    Ok(json!({"ctd":ctd,"ranked":ranked,"excluded":excluded}))
}

/// Load a JSON array of dated delivery opportunities.
pub fn options(path: &str) -> Output<crate::options::Value> {
    use crate::options::{Delivery, Exercise, Window, value};
    #[derive(Deserialize)]
    struct Event {
        step: usize,
        window: Window,
        bonds: Vec<Delivery>,
    }
    let owned = records::<Event>(path)?;
    let events: Vec<_> = owned
        .iter()
        .map(|e| Exercise {
            step: e.step,
            window: e.window,
            bonds: &e.bonds,
        })
        .collect();
    Ok(value(&events)?)
}
