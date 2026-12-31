use bondfut_core::{Contract, Trade};
use std::{
    hint::black_box,
    io::{self, Write},
    time::Instant,
};
const N: usize = 256 * 256;
fn main() {
    let d = "2004-09-10".parse().unwrap();
    let factor = Contract::Bund
        .factor(d, "2013-07-04".parse().unwrap(), 0.0375)
        .unwrap();
    let roll = Trade {
        settle: "2004-08-25".parse().unwrap(),
        delivery: d,
        clean: 96.30,
        accrued: 3.75 * 52. / 365.,
        delivery_accrued: 3.75 * 68. / 365.,
        factor,
        day_basis: 360,
    }
    .prepare(&[])
    .unwrap();
    let futures: Vec<_> = (0..N)
        .map(|i| 113.31 + ((i % 256) as f64 - 128.) / 100.)
        .collect();
    let rates: Vec<_> = (0..N)
        .map(|i| 0.021 + ((i / 256) as f64 - 128.) / 10000.)
        .collect();
    let (mut net, mut irr) = (vec![0.; N], vec![0.; N]);
    for run in 0..11 {
        let start = Instant::now();
        for _ in 0..1024 {
            roll.sweep(&futures, &rates, &mut net, &mut irr);
            black_box((&net[..], &irr[..]));
        }
        let elapsed = start.elapsed().as_nanos();
        if run >= 2 {
            eprintln!("{elapsed}")
        }
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    for x in net.iter().chain(&irr) {
        out.write_all(&x.to_le_bytes()).unwrap()
    }
}
