use bondfut_core::{Contract::*, Coupon, Trade};
use std::error::Error;
fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let arg: Vec<_> = args.iter().map(String::as_str).collect();
    match arg.as_slice(){
 ["factor",name,d,m,c]=>{
 let contract=[ZT,ZF,ZN,TN,ZB,UB,Schatz,Bobl,Bund,Buxl,LongGilt,Jgb].into_iter().find(|x|format!("{x:?}").eq_ignore_ascii_case(name)).ok_or("unknown contract")?;
 println!("{:.7}",contract.factor(d.parse()?,m.parse()?,c.parse()?)?);
 }
 ["basis",settle,delivery,days,price,ai,end,cf,f,r,payments @ ..]=>{
 let trade=Trade{settle:settle.parse()?,delivery:delivery.parse()?,day_basis:days.parse()?,clean:price.parse()?,accrued:ai.parse()?,delivery_accrued:end.parse()?,factor:cf.parse()?};
 let mut coupons=Vec::new();
 for pair in payments{
 let (d,a)=pair.split_once('=').ok_or("expected date=amount")?;
 coupons.push(Coupon{paid:d.parse()?,amount:a.parse()?});
 }
 let b=trade.prepare(&coupons)?.quote(f.parse()?,r.parse()?);
 if ![b.gross,b.carry,b.net,b.irr,b.invoice].iter().all(|x|x.is_finite()){return Err("nonfinite quote".into())}
 println!("gross,carry,net,irr,invoice\n{:.10},{:.10},{:.10},{:.10},{:.10}",b.gross,b.carry,b.net,b.irr,b.invoice);
 }
 _=>return Err("usage: bondfut factor CONTRACT DELIVERY MATURITY COUPON\n       bondfut basis SETTLE DELIVERY 360|365 CLEAN AI DELIVERY_AI CF FUTURES REPO [DATE=AMOUNT ...]".into())
 }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2)
    }
}
