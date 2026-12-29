
#[test]
fn rows_that_come_back_loose() {
    use rayon::prelude::*;
    let mut ways = Vec::new();
    for kind in 0..4 { for mode in 0..4 { for many in [2, 3] { for asleep in [false, true] { for live in 0..2 { for route in 0..2 { for d in 0..3 { for e in 0..3 { if d != e { ways.push((kind, mode, many, asleep, live, route, d, e)); } } } } } } } } }
    let rows: Vec<String> = ways.par_iter().map(|w| {
        let row = std::panic::catch_unwind(|| windows_row(w.0, w.1, w.2, w.3, w.4, w.5, 0, w.6, w.7)).unwrap_or_else(|_| "PANIC".into());
        let verdict = row.split(" | ").next().unwrap_or("").to_owned();
        let lost = if row.contains("PINS [0, 0, 0]") { "PIN GONE EVERYWHERE" } else { "pin there" };
        format!("mode {} route {} | {lost} | {verdict}", w.1, w.5)
    }).collect();
    let mut sum: std::collections::BTreeMap<String, usize> = Default::default();
    for row in rows { *sum.entry(row).or_default() += 1; }
    for (row, n) in sum { println!("ROWS {n:5} {row}"); }
}
