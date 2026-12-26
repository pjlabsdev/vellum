use std::time::Instant;
use vellum::cohere_gross::CohereGross;
fn main() -> Result<(), String> {
    let o = std::env::args().nth(1).unwrap();
    vellum::vorrang::nehmen();
    let uhr = Instant::now();
    let mut c = CohereGross::laden(std::path::Path::new(&o), 160_000)?;
    let teil = uhr.elapsed();
    c.bereithalten(160_000)?;
    println!("geladen {:.0} bereit {:.0} ms", teil.as_secs_f64() * 1e3, uhr.elapsed().as_secs_f64() * 1e3);
    Ok(())
}
