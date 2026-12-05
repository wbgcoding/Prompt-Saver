// Timing probes for the store hot paths. Not part of the ordinary run (`#[ignore]`):
//   cargo test --lib perf_store_ -- --ignored --nocapture --test-threads=1
// The corpus matches the perf corpus shape: 10% of the rows carry a ~400 KB image data URL, the
// text is ~120 words, and the rows are sealed with the real DPAPI.
use super::*;

fn bench_rows() -> usize {
    std::env::var("PS_BENCH_ROWS").ok().and_then(|v| v.parse().ok()).unwrap_or(10_000)
}

fn bench_image(seed: u64) -> String {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let bytes: Vec<u8> = (0..300_000)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect();
    format!("data:image/png;base64,{}", base64_encode(&bytes))
}

pub(super) fn bench_corpus(n: usize) -> Vec<Prompt> {
    let words = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma tau";
    let text = std::iter::repeat_n(words, 6).collect::<Vec<_>>().join(" ");
    let images: Vec<String> = (0..4).map(bench_image).collect();
    (0..n)
        .map(|i| Prompt {
            id: format!("id{i:06}"),
            name: format!("Prompt {i}"),
            text: format!("{text} {i}"),
            tags: vec!["bench".into(), format!("t{}", i % 17)],
            image: if i % 10 == 0 { images[(i / 10) % 4].clone() } else { String::new() },
            ..Default::default()
        })
        .collect()
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

#[test]
#[ignore = "timing probe, run by hand"]
fn perf_store_save_and_load() {
    let n = bench_rows();
    let mut prompts = bench_corpus(n);
    let mut conn = row_test_db();
    let mut written = WrittenRows::new();

    let t = Instant::now();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    println!("PERF rows={n} first full write (seal all): {:.0} ms", ms(t));

    // A save that changes nothing: what every save pays for the rows it does not touch.
    let t = Instant::now();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    println!("PERF rows={n} save, nothing changed: {:.1} ms", ms(t));

    prompts[5].name = "Edited".into();
    let t = Instant::now();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    println!("PERF rows={n} save, one text-only row edited: {:.1} ms", ms(t));

    // Load (the startup path): unseal + parse + seed the row map.
    let t = Instant::now();
    let mut loaded = WrittenRows::new();
    let (rows, _settings, _plain, failures, _unreadable) = db_load(&conn, &mut loaded);
    println!("PERF rows={n} db_load: {:.0} ms (rows {}, failures {failures})", ms(t), rows.len());

    // After a load, a save with no change must not rewrite anything.
    let before = stored_rows(&conn, "prompts");
    let t = Instant::now();
    db_write_prompts(&mut conn, &rows, &mut loaded).unwrap();
    println!("PERF rows={n} first save after load, nothing changed: {:.1} ms", ms(t));
    let after = stored_rows(&conn, "prompts");
    let rewritten = before.iter().zip(after.iter()).filter(|(b, a)| b.2 != a.2).count();
    println!("PERF rows={n} rows rewritten by that save: {rewritten}");
}
