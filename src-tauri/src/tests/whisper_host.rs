use crate::whisper_host::{
    brand_from_words, cpu_load_pct, program_of_instance, programs_from_instances, CpuTimes, HostSnapshot,
};
use crate::whisper_vram::ProcessUse;

const GIB: u64 = 1024 * 1024 * 1024;

fn words(text: &str) -> [u32; 12] {
    let mut bytes = [0u8; 48];
    bytes[..text.len()].copy_from_slice(text.as_bytes());
    let mut out = [0u32; 12];
    for (i, chunk) in bytes.chunks(4).enumerate() {
        out[i] = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    out
}

fn times(idle: u64, kernel: u64, user: u64) -> CpuTimes {
    CpuTimes { idle, kernel, user }
}

#[test]
fn host_brand_string_is_read_from_the_cpuid_words() {
    assert_eq!(brand_from_words(&words("AMD Ryzen 7 5800X 8-Core Processor")).as_deref(), Some("AMD Ryzen 7 5800X 8-Core Processor"));
    // Right-aligned text and doubled spaces read as one clean line.
    assert_eq!(brand_from_words(&words("       Intel(R)  Core(TM) i7")).as_deref(), Some("Intel(R) Core(TM) i7"));
    assert_eq!(brand_from_words(&[0; 12]), None);
    assert_eq!(brand_from_words(&words("   ")), None);
}

#[test]
fn host_cpu_load_is_the_busy_share_between_two_readings() {
    // 1000 ticks passed (kernel + user), 250 of them idle: 75 % busy.
    assert_eq!(cpu_load_pct(times(100, 600, 400), times(350, 1100, 900)), Some(75));
    assert_eq!(cpu_load_pct(times(0, 0, 0), times(1000, 1000, 0)), Some(0));
    assert_eq!(cpu_load_pct(times(0, 0, 0), times(0, 500, 500)), Some(100));
    // Rounds to the nearest whole percent.
    assert_eq!(cpu_load_pct(times(0, 0, 0), times(667, 1000, 0)), Some(33));
}

#[test]
fn host_cpu_load_refuses_readings_that_say_nothing() {
    let t = times(10, 20, 30);
    assert_eq!(cpu_load_pct(t, t), None);
    assert_eq!(cpu_load_pct(times(10, 20, 30), times(5, 10, 10)), None);
    // More idle than total time cannot be: it reads as fully idle, never negative or above 100.
    assert_eq!(cpu_load_pct(times(0, 0, 0), times(900, 100, 100)), Some(0));
}

#[test]
fn host_process_instances_name_programs() {
    assert_eq!(program_of_instance("chrome"), Some("chrome"));
    assert_eq!(program_of_instance("chrome#12"), Some("chrome"));
    assert_eq!(program_of_instance("Memory Compression"), Some("Memory Compression"));
    // A hash that is not a counter suffix stays part of the name.
    assert_eq!(program_of_instance("c#"), Some("c#"));
    assert_eq!(program_of_instance("a#b"), Some("a#b"));
    for none in ["_Total", "Idle", "idle", ""] {
        assert_eq!(program_of_instance(none), None, "{none:?}");
    }
    // A bare counter suffix has no program before it: kept whole rather than dropped silently.
    assert_eq!(program_of_instance("#3"), Some("#3"));
}

#[test]
fn host_programs_are_grouped_and_this_app_carries_the_product_name() {
    let samples = vec![
        ("_Total".to_string(), 99 * GIB),
        ("Idle".to_string(), 1),
        ("chrome".to_string(), GIB),
        ("chrome#1".to_string(), GIB / 2),
        ("Prompt-Saver".to_string(), 3),
        ("prompt-saver#2".to_string(), 4),
    ];
    let programs = programs_from_instances(&samples, "Prompt-Saver");
    assert_eq!(programs.len(), 4);
    let (top, other) = crate::whisper_vram::top_with_other(programs, 5);
    assert_eq!(
        top,
        vec![
            ProcessUse { name: "chrome".to_string(), bytes: GIB + GIB / 2 },
            ProcessUse { name: crate::brand::DISPLAY_NAME.to_string(), bytes: 7 },
        ]
    );
    assert_eq!(other, 0);
}

#[test]
fn host_every_model_has_a_memory_need_matching_the_ram_rule() {
    let snapshot = crate::whisper_host::snapshot_for_tests();
    assert!(snapshot.model_ram_bytes.len() >= crate::whisper::WHISPER_MODELS.len());
    for m in crate::whisper::WHISPER_MODELS.iter() {
        let need = snapshot.model_ram_bytes[m.id];
        assert_eq!(need, crate::whisper::ram_need_bytes(m.asset.bytes), "{}", m.id);
        // The round-up the "needs this much memory" check uses never falls below the exact need.
        assert!(u64::from(m.min_ram_gb) * GIB >= need, "{}", m.id);
        assert!(u64::from(m.min_ram_gb) * GIB < need + GIB, "{}", m.id);
    }
}

#[test]
fn host_snapshot_leaves_out_what_it_could_not_read() {
    let mut snapshot = HostSnapshot::default();
    snapshot.model_ram_bytes.insert("base".to_string(), 1);
    let json = serde_json::to_value(&snapshot).unwrap();
    let object = json.as_object().unwrap();
    for absent in ["cpu_name", "cpu_load_pct", "ram_total_bytes", "ram_used_bytes", "ram_top", "ram_other_bytes"] {
        assert!(!object.contains_key(absent), "{absent}");
    }
    assert_eq!(object["model_ram_bytes"]["base"], 1);
    assert!(object["loaded_model"].is_null());

    snapshot.cpu_name = Some("CPU".to_string());
    snapshot.cpu_load_pct = Some(40);
    snapshot.ram_total_bytes = Some(16 * GIB);
    snapshot.ram_used_bytes = Some(8 * GIB);
    snapshot.ram_top = Some(vec![ProcessUse { name: "x".to_string(), bytes: 3 }]);
    snapshot.ram_other_bytes = Some(4);
    let json = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(json["cpu_name"], "CPU");
    assert_eq!(json["cpu_load_pct"], 40);
    assert_eq!(json["ram_top"][0]["name"], "x");
    assert_eq!(json["ram_other_bytes"], 4);
}

// Host check (run with --ignored --nocapture): the real processor, memory and programs.
#[test]
#[ignore]
fn host_snapshot_prints_plausible_numbers() {
    let snapshot = crate::whisper_host::snapshot_for_tests();
    println!(
        "cpu {:?} load {:?} ram total {:?} used {:?} other {:?}",
        snapshot.cpu_name, snapshot.cpu_load_pct, snapshot.ram_total_bytes, snapshot.ram_used_bytes, snapshot.ram_other_bytes
    );
    for p in snapshot.ram_top.iter().flatten() {
        println!("  {} {}", p.name, p.bytes);
    }
    #[cfg(windows)]
    {
        assert!(snapshot.ram_total_bytes.unwrap_or(0) > GIB);
        assert!(snapshot.cpu_load_pct.unwrap_or(0) <= 100);
        assert!(!snapshot.ram_top.unwrap_or_default().is_empty());
    }
}
