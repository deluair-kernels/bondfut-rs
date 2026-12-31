use bondfut_core::history::History;
use std::{
    hint::black_box,
    io::{self, Write},
    time::Instant,
};
fn main() -> io::Result<()> {
    let book = History::load("data/gsw.csv.gz").unwrap();
    let mut out = vec![[0.; 2]; book.days()];
    let mut file = io::BufWriter::new(std::fs::File::create("target/panel.bin")?);
    for x in book.inputs().into_iter().flatten() {
        file.write_all(&x.to_le_bytes())?
    }
    file.flush()?;
    for run in 0..11 {
        let start = Instant::now();
        book.quality(&mut out, 4);
        black_box(&out);
        let elapsed = start.elapsed().as_nanos();
        if run >= 2 {
            eprintln!("{elapsed}")
        }
    }
    let mut file = io::BufWriter::new(io::stdout().lock());
    for x in out.iter().flatten() {
        file.write_all(&x.to_le_bytes())?
    }
    file.flush()
}
