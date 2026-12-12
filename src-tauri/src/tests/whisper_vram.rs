use crate::whisper_vram::{
    adapter_used, model_needs, parse_adapter_instance, parse_instance, reconcile_usage, top_with_other, usage_for_adapter,
    GpuSnapshot, ProcessUse,
};

const GIB: u64 = 1024 * 1024 * 1024;

fn luid(high: u32, low: u32) -> [u8; 8] {
    let mut out = [0u8; 8];
    out[..4].copy_from_slice(&low.to_le_bytes());
    out[4..].copy_from_slice(&high.to_le_bytes());
    out
}

fn sample(pid: u32, high: u32, low: u32, bytes: u64) -> (String, u64) {
    (format!("pid_{pid}_luid_0x{high:08X}_0x{low:08X}_phys_0"), bytes)
}

#[test]
fn vram_instance_names_are_parsed_into_pid_and_luid() {
    assert_eq!(parse_instance("pid_4321_luid_0x00000000_0x00010A90_phys_0"), Some((4321, luid(0, 0x10a90))));
    assert_eq!(parse_instance("pid_7_luid_0x0000000A_0x000B989C_phys_1"), Some((7, luid(0xa, 0xb989c))));
    // Lower case hex digits read the same.
    assert_eq!(parse_instance("pid_7_luid_0x00000000_0x0000ffff_phys_0"), Some((7, luid(0, 0xffff))));
}

#[test]
fn vram_instance_names_that_are_not_understood_are_refused() {
    for bad in [
        "",
        "_Total",
        "pid_x_luid_0x00000000_0x00010A90_phys_0",
        "pid_1_luid_0x0000_phys_0",
        "pid_1_luid_0xZZ_0x00010A90_phys_0",
        "pid_1_luid_0x00000000_0x00010A90_phys_",
        "pid_1_luid_0x00000000_0x00010A90_phys_x",
        "pid_1_luid_0x00000000_0x1FFFFFFFF_phys_0",
        "pid_-1_luid_0x00000000_0x00010A90_phys_0",
        "pid_1_luid_0x00000000_0x00010A90",
        "engtype_3D",
    ] {
        assert_eq!(parse_instance(bad), None, "{bad:?}");
    }
}

#[test]
fn vram_usage_keeps_only_the_chosen_adapter_and_sums_a_pid() {
    let ours = luid(0, 0x10a90);
    let samples = vec![
        sample(10, 0, 0x10a90, GIB),
        sample(20, 0, 0xb989c, 5 * GIB),
        sample(10, 0, 0x10a90, GIB / 2),
        ("garbage".to_string(), 99 * GIB),
        sample(30, 0, 0x10a90, 0),
    ];
    let mut got = usage_for_adapter(&samples, ours);
    got.sort();
    assert_eq!(got, vec![(10, GIB + GIB / 2), (30, 0)]);
    assert!(usage_for_adapter(&samples, luid(1, 1)).is_empty());
    assert!(usage_for_adapter(&[], ours).is_empty());
}

#[test]
fn vram_top_list_groups_by_program_and_sums_the_rest() {
    let entries = vec![
        ("chrome".to_string(), 3 * GIB),
        ("game".to_string(), 6 * GIB),
        ("chrome".to_string(), GIB),
        ("dwm".to_string(), GIB / 2),
        ("a".to_string(), 10),
        ("b".to_string(), 20),
        ("c".to_string(), 30),
        (String::new(), 100),
    ];
    let (top, other) = top_with_other(entries, 3);
    assert_eq!(
        top,
        vec![
            ProcessUse { name: "game".to_string(), bytes: 6 * GIB },
            ProcessUse { name: "chrome".to_string(), bytes: 4 * GIB },
            ProcessUse { name: "dwm".to_string(), bytes: GIB / 2 },
        ]
    );
    // The three small ones and the unnamed one.
    assert_eq!(other, 10 + 20 + 30 + 100);
}

#[test]
fn vram_top_list_is_stable_for_equal_sizes_and_short_input() {
    let (top, other) = top_with_other(vec![("b".to_string(), 5), ("a".to_string(), 5)], 5);
    assert_eq!(top.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(other, 0);
    let (top, other) = top_with_other(Vec::new(), 5);
    assert!(top.is_empty());
    assert_eq!(other, 0);
    let (top, other) = top_with_other(vec![("a".to_string(), 1)], 0);
    assert!(top.is_empty());
    assert_eq!(other, 1);
}

#[test]
fn vram_every_model_has_a_need_matching_the_engine_rule() {
    let needs = model_needs();
    assert_eq!(needs.len(), crate::whisper::WHISPER_MODELS.len());
    for m in crate::whisper::WHISPER_MODELS.iter() {
        assert_eq!(u128::from(needs[m.id]), crate::whisper::required_bytes(m.asset.bytes), "{}", m.id);
    }
}

#[test]
fn vram_snapshot_leaves_out_what_it_could_not_read() {
    let mut snapshot = GpuSnapshot::default();
    snapshot.model_bytes.insert("base".to_string(), 1);
    let json = serde_json::to_value(&snapshot).unwrap();
    let object = json.as_object().unwrap();
    for absent in ["adapter", "total_bytes", "used_bytes", "top", "other_bytes"] {
        assert!(!object.contains_key(absent), "{absent}");
    }
    assert_eq!(object["model_bytes"]["base"], 1);
    assert!(object["loaded_model"].is_null());

    snapshot.adapter = Some("Card".to_string());
    snapshot.total_bytes = Some(16 * GIB);
    snapshot.used_bytes = Some(2 * GIB);
    snapshot.top = Some(vec![ProcessUse { name: "x".to_string(), bytes: 3 }]);
    snapshot.other_bytes = Some(4);
    let json = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(json["adapter"], "Card");
    assert_eq!(json["top"][0]["name"], "x");
    assert_eq!(json["other_bytes"], 4);
}

// Host check (run with --ignored --nocapture): the real card and the programs using it.
#[cfg(feature = "whisper")]
#[test]
#[ignore]
fn vram_host_snapshot_prints_plausible_numbers() {
    let snapshot = crate::whisper_vram::snapshot_for_tests();
    println!(
        "adapter {:?} total {:?} used {:?} other {:?}",
        snapshot.adapter, snapshot.total_bytes, snapshot.used_bytes, snapshot.other_bytes
    );
    for p in snapshot.top.iter().flatten() {
        println!("  {} {} MiB", p.name, p.bytes / (1024 * 1024));
    }
    let total = snapshot.total_bytes.expect("a hardware adapter");
    assert!(total > GIB);
    if let Some(used) = snapshot.used_bytes {
        assert!(used <= total);
    }
}

#[cfg(windows)]
#[test]
fn counter_items_must_fit_the_buffer_pdh_wrote() {
    use crate::whisper_vram::counters::items_fit;
    // One item is 24 bytes on 64-bit (name pointer, status, padding, value).
    let one = std::mem::size_of::<*const u16>() + 8 + 8;
    assert!(items_fit(0, 0));
    assert!(items_fit(2, one * 2));
    assert!(!items_fit(2, one * 2 - 1));
    assert!(!items_fit(u32::MAX, 1024));
}

// Counter values recorded on a 16 GB card: one program reported 265 GB of dedicated usage while
// the adapter itself reported 5.06 GB taken.
const CARD_TOTAL: u64 = 17_171_480_576;
const RECORDED_ADAPTER: [(&str, u64); 3] = [
    ("luid_0x00000000_0x0001579b_phys_0", 5_061_382_144),
    ("luid_0x00000000_0x00019f42_phys_0", 0),
    ("luid_0x00000000_0x0001579b_phys_1", 1),
];
const RECORDED_PROCESSES: [(u32, u64); 12] = [
    (3648, 265_882_755_072),
    (5872, 2_063_347_712),
    (2780, 1_438_089_216),
    (12956, 482_615_296),
    (25988, 481_882_112),
    (2512, 263_417_856),
    (8396, 195_473_408),
    (2128, 190_005_248),
    (21040, 189_759_488),
    (33020, 180_047_872),
    (27828, 152_547_328),
    (27148, 138_039_296),
];

type Samples = Vec<(String, u64)>;

fn recorded() -> (Samples, Samples) {
    let adapter = RECORDED_ADAPTER.iter().map(|(n, b)| (n.to_string(), *b)).collect();
    let procs = RECORDED_PROCESSES.iter().map(|(p, b)| sample(*p, 0, 0x1579b, *b)).collect();
    (adapter, procs)
}

#[test]
fn vram_adapter_instances_are_parsed_and_summed_for_the_chosen_luid() {
    assert_eq!(parse_adapter_instance("luid_0x00000000_0x0001579b_phys_0"), Some(luid(0, 0x1579b)));
    assert_eq!(parse_adapter_instance("pid_1_luid_0x00000000_0x0001579b_phys_0"), None);
    assert_eq!(parse_adapter_instance("luid_0x0000_0x1_phys_x"), None);
    let (adapter, _) = recorded();
    assert_eq!(adapter_used(&adapter, luid(0, 0x1579b)), Some(5_061_382_145));
    assert_eq!(adapter_used(&adapter, luid(0, 0x19f42)), Some(0));
    assert_eq!(adapter_used(&adapter, luid(0, 7)), None);
}

#[test]
fn vram_a_program_above_the_cards_total_is_dropped_and_used_follows_the_adapter() {
    let (adapter, procs) = recorded();
    let wanted = luid(0, 0x1579b);
    let per_pid = usage_for_adapter(&procs, wanted);
    let (used, kept) = reconcile_usage(per_pid, adapter_used(&adapter, wanted), CARD_TOTAL);
    assert_eq!(used, 5_061_382_145);
    assert!(kept.iter().all(|(pid, _)| *pid != 3648));
    let listed: u64 = kept.iter().map(|(_, b)| *b).sum();
    assert!(listed <= used, "{listed} > {used}");
    assert!(kept.iter().all(|(_, b)| *b <= used));
}

#[test]
fn vram_without_the_adapter_figure_the_plausible_sum_stands_in_capped_at_the_total() {
    let (_, procs) = recorded();
    let per_pid = usage_for_adapter(&procs, luid(0, 0x1579b));
    let (used, kept) = reconcile_usage(per_pid, None, CARD_TOTAL);
    assert_eq!(kept.len(), RECORDED_PROCESSES.len() - 1);
    assert_eq!(used, kept.iter().map(|(_, b)| *b).sum::<u64>());
    assert!(used < 6 * GIB);
    // An adapter figure above the total is capped too.
    let (used, _) = reconcile_usage(vec![(1, GIB)], Some(40 * GIB), CARD_TOTAL);
    assert_eq!(used, CARD_TOTAL);
}

#[test]
fn vram_the_recorded_list_never_names_a_program_above_the_total() {
    let (adapter, procs) = recorded();
    let wanted = luid(0, 0x1579b);
    let (_, kept) = reconcile_usage(usage_for_adapter(&procs, wanted), adapter_used(&adapter, wanted), CARD_TOTAL);
    let named: Vec<(String, u64)> = kept.into_iter().map(|(pid, b)| (format!("p{pid}"), b)).collect();
    let (top, other) = top_with_other(named, 5);
    assert_eq!(top[0].name, "p5872");
    assert!(top.iter().all(|p| p.bytes < 3 * GIB));
    assert!(top.iter().map(|p| p.bytes).sum::<u64>() + other <= 5_061_382_145);
}
