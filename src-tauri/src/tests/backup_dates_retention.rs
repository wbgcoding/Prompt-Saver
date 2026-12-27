// Pure helpers: backup names, dates, retention settings and rotation.
use super::*;
use super::format_helpers_common::*;

#[test]
fn known_days_convert_to_their_calendar_dates() {
    assert_eq!(civil_from_days(0), (1970, 1, 1));
    assert_eq!(civil_from_days(1), (1970, 1, 2));
    assert_eq!(civil_from_days(-1), (1969, 12, 31));
    assert_eq!(civil_from_days(10_957), (2000, 1, 1));
    assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    assert_eq!(civil_from_days(11_017), (2000, 3, 1));
    assert_eq!(civil_from_days(11_574), (2001, 9, 9));
    assert_eq!(civil_from_days(19_782), (2024, 2, 29));
    assert_eq!(civil_from_days(24_855), (2038, 1, 19));
    assert_eq!(civil_from_days(-25_508), (1900, 3, 1));
    assert_eq!(civil_from_days(47_541), (2100, 3, 1));
    assert_eq!(civil_from_days(2_932_896), (9999, 12, 31));
    assert_eq!(civil_from_days(-719_162), (1, 1, 1));
}

#[test]
fn known_dates_convert_to_their_day_counts() {
    assert_eq!(days_from_civil(1970, 1, 1), 0);
    assert_eq!(days_from_civil(1970, 1, 2), 1);
    assert_eq!(days_from_civil(1969, 12, 31), -1);
    assert_eq!(days_from_civil(2000, 1, 1), 10_957);
    assert_eq!(days_from_civil(2000, 2, 29), 11_016);
    assert_eq!(days_from_civil(2000, 3, 1), 11_017);
    assert_eq!(days_from_civil(2001, 9, 9), 11_574);
    assert_eq!(days_from_civil(2024, 2, 29), 19_782);
    assert_eq!(days_from_civil(2038, 1, 19), 24_855);
    assert_eq!(days_from_civil(1900, 3, 1), -25_508);
    assert_eq!(days_from_civil(2100, 3, 1), 47_541);
    assert_eq!(days_from_civil(9999, 12, 31), 2_932_896);
    assert_eq!(days_from_civil(1, 1, 1), -719_162);
}

#[test]
fn the_century_years_follow_the_leap_rule() {
    // 1900 and 2100 are not leap years, 2000 and 2400 are.
    assert_eq!(days_from_civil(1900, 3, 1) - days_from_civil(1900, 2, 28), 1);
    assert_eq!(days_from_civil(2100, 3, 1) - days_from_civil(2100, 2, 28), 1);
    assert_eq!(days_from_civil(2000, 3, 1) - days_from_civil(2000, 2, 28), 2);
    assert_eq!(days_from_civil(2400, 3, 1) - days_from_civil(2400, 2, 28), 2);
    assert_eq!(days_from_civil(2025, 1, 1) - days_from_civil(2024, 1, 1), 366);
    assert_eq!(days_from_civil(2023, 1, 1) - days_from_civil(2022, 1, 1), 365);
    assert_eq!(days_from_civil(2001, 1, 1) - days_from_civil(2000, 1, 1), 366);
    assert_eq!(days_from_civil(1901, 1, 1) - days_from_civil(1900, 1, 1), 365);
}

#[test]
fn a_walk_forward_from_the_epoch_matches_a_hand_counted_calendar() {
    let (mut y, mut m, mut d) = (1970i64, 1u8, 1u8);
    for z in 0..=200_000i64 {
        assert_eq!(civil_from_days(z), (y as i32, m, d), "day {z}");
        d += 1;
        if d > month_length(y, m) {
            d = 1;
            m += 1;
            if m > 12 {
                m = 1;
                y += 1;
            }
        }
    }
}

#[test]
fn a_walk_backward_from_the_epoch_matches_a_hand_counted_calendar() {
    let (mut y, mut m, mut d) = (1969i64, 12u8, 31u8);
    for z in (-200_000..=-1i64).rev() {
        assert_eq!(civil_from_days(z), (y as i32, m, d), "day {z}");
        if d == 1 {
            if m == 1 {
                m = 12;
                y -= 1;
            } else {
                m -= 1;
            }
            d = month_length(y, m);
        } else {
            d -= 1;
        }
    }
}

#[test]
fn days_and_dates_round_trip_over_a_wide_range() {
    for z in -800_000..=3_000_000i64 {
        let (y, m, d) = civil_from_days(z);
        assert!((1..=12).contains(&m), "month of day {z}");
        assert!(d >= 1 && d <= month_length(y as i64, m), "day of day {z}");
        assert_eq!(days_from_civil(y as i64, m as i64, d as i64), z, "round trip of day {z}");
    }
}

#[test]
fn every_date_in_leap_and_common_years_round_trips() {
    for y in [1600i64, 1900, 1999, 2000, 2023, 2024, 2100, 2400] {
        for m in 1..=12u8 {
            for d in 1..=month_length(y, m) {
                let z = days_from_civil(y, m as i64, d as i64);
                assert_eq!(civil_from_days(z), (y as i32, m, d), "{y}-{m}-{d}");
            }
        }
    }
}

#[test]
fn consecutive_dates_differ_by_exactly_one_day() {
    for y in [1999i64, 2000, 2023, 2024, 2100] {
        let mut prev = days_from_civil(y, 1, 1);
        for m in 1..=12u8 {
            for d in 1..=month_length(y, m) {
                let z = days_from_civil(y, m as i64, d as i64);
                if (m, d) != (1, 1) {
                    assert_eq!(z, prev + 1, "{y}-{m}-{d}");
                }
                prev = z;
            }
        }
    }
}

#[test]
fn a_backup_folder_name_holds_only_digits_dash_and_underscore() {
    for n in ["2024-01-02_03-04-05", "20240102", "-", "_", "0", "2024-01-02_03-04-05_2"] {
        assert!(valid_backup_name(n), "{n:?}");
    }
}

#[test]
fn a_backup_folder_name_can_never_leave_the_backups_folder() {
    for n in [
        "",
        "..",
        "1..2",
        "../x",
        "..\\x",
        "1/2",
        "1\\2",
        "C:\\x",
        "2024-01-02 03",
        "2024-01-02_03-04-05.zip",
        "a",
        "\u{663}",
        "2024\n",
        "2024\0",
        ".",
        "~1",
    ] {
        assert!(!valid_backup_name(n), "{n:?}");
    }
}

#[test]
fn tiered_retention_is_off_unless_its_flag_is_true() {
    assert!(gfs_from_settings(&gfs_settings(None, &[])).is_none());
    assert!(gfs_from_settings(&gfs_settings(Some(false), &[])).is_none());
    assert!(gfs_from_settings(&gfs_settings(Some(false), &[("backupDaily", 9.0)])).is_none());
    assert!(gfs_from_settings(&Settings::default()).is_none());
}

#[test]
fn tiered_retention_defaults_to_three_four_six_and_one() {
    assert_eq!(gfs_tuple(gfs_from_settings(&gfs_settings(Some(true), &[])).unwrap()), (3, 4, 6, 1));
}

#[test]
fn tiered_retention_reads_each_count_from_its_own_value() {
    let s = gfs_settings(Some(true), &[("backupDaily", 7.0), ("backupWeekly", 8.0), ("backupMonthly", 9.0), ("backupYearly", 10.0)]);
    assert_eq!(gfs_tuple(gfs_from_settings(&s).unwrap()), (7, 8, 9, 10));
    let s = gfs_settings(Some(true), &[("backupMonthly", 12.0)]);
    assert_eq!(gfs_tuple(gfs_from_settings(&s).unwrap()), (3, 4, 12, 1), "unset tiers keep their defaults");
}

#[test]
fn tiered_retention_clamps_negative_counts_to_zero_and_truncates_fractions() {
    let s = gfs_settings(Some(true), &[("backupDaily", -5.0), ("backupWeekly", 2.9), ("backupMonthly", 0.0), ("backupYearly", -0.5)]);
    assert_eq!(gfs_tuple(gfs_from_settings(&s).unwrap()), (0, 2, 0, 0));
}

#[test]
fn tiered_retention_survives_a_not_a_number_value() {
    let s = gfs_settings(Some(true), &[("backupDaily", f64::NAN)]);
    assert_eq!(gfs_from_settings(&s).unwrap().daily, 3, "an unusable number falls back to the default");
}

#[test]
fn backup_tier_keys_follow_day_week_month_and_year() {
    assert_eq!(backup_date_keys("2024-03-15_10-00-00"), Some((19_797, 2_828, 24_291, 2_024)));
    assert_eq!(backup_date_keys("1970-01-01_00-00-00"), Some((0, 0, 23_641, 1_970)));
}

#[test]
fn a_backup_week_runs_from_monday_to_sunday() {
    let week = |d: &str| backup_date_keys(&format!("{d}_00-00-00")).unwrap().1;
    assert_eq!(week("2024-03-11"), week("2024-03-17"));
    assert_ne!(week("2024-03-17"), week("2024-03-18"));
    assert_eq!(week("2024-03-18") - week("2024-03-11"), 1);
    // The epoch day is a Thursday, so its week began on Monday 1969-12-29.
    assert_eq!(week("1969-12-29"), week("1970-01-01"));
    assert_eq!(week("1969-12-28") + 1, week("1969-12-29"));
}

#[test]
fn a_month_key_changes_at_the_year_boundary_by_one() {
    let month = |d: &str| backup_date_keys(&format!("{d}_00-00-00")).unwrap().2;
    assert_eq!(month("2023-12-31"), 24_288);
    assert_eq!(month("2024-01-01"), 24_289);
}

#[test]
fn a_name_without_a_readable_date_has_no_tier_keys() {
    for n in ["", "garbage", "2024-03", "2024-03-xx_10-00-00", "xx-03-15_10", "-03-15_1", "2024--15_1"] {
        assert_eq!(backup_date_keys(n), None, "{n:?}");
    }
}

#[test]
fn a_stamp_counts_seconds_on_a_local_timeline() {
    assert_eq!(stamp_secs("1970-01-01_00-00-00"), Some(0));
    assert_eq!(stamp_secs("1970-01-01_00-00-01"), Some(1));
    assert_eq!(stamp_secs("1970-01-01_01-02-03"), Some(3_723));
    assert_eq!(stamp_secs("1970-01-02_00-00-00"), Some(86_400));
    assert_eq!(stamp_secs("1969-12-31_23-59-59"), Some(-1));
    assert_eq!(stamp_secs("2000-01-01_00-00-00"), Some(946_684_800));
}

#[test]
fn a_stamp_without_seconds_counts_them_as_zero() {
    assert_eq!(stamp_secs("1970-01-01_01-02"), Some(3_720));
}

#[test]
fn a_stamp_that_is_not_one_has_no_seconds() {
    for n in ["", "2024-01-02", "2024-01-02_", "2024-01-02_xx-00-00", "a-b-c_1-2-3", "2024-01_00-00-00", "2024-01-02_00-00-zz", "_00-00-00"] {
        assert_eq!(stamp_secs(n), None, "{n:?}");
    }
}

#[test]
fn the_newest_stamp_age_ignores_stamps_more_than_a_day_ahead() {
    let now = 1_000_000i64;
    assert_eq!(newest_stamp_age(now, &[]), None);
    assert_eq!(newest_stamp_age(now, &[now - 50]), Some(50));
    assert_eq!(newest_stamp_age(now, &[now - 50, now - 10, now - 99]), Some(10));
    assert_eq!(newest_stamp_age(now, &[now + 86_400]), Some(0), "exactly a day ahead is still believed");
    assert_eq!(newest_stamp_age(now, &[now + 86_401]), None);
    assert_eq!(newest_stamp_age(now, &[now + 86_401, now - 7]), Some(7));
}

#[test]
fn a_backup_is_due_by_whole_intervals() {
    assert!(backup_is_due(None, 0));
    assert!(backup_is_due(Some(0), 0), "an interval of zero hours is always due");
    assert!(!backup_is_due(Some(3_599), 1));
    assert!(backup_is_due(Some(3_600), 1));
    assert!(!backup_is_due(Some(u64::MAX - 1), u64::MAX), "a huge interval saturates instead of wrapping");
}

#[test]
fn leftover_temp_files_of_an_interrupted_backup_are_recognised() {
    for n in ["data.db.tmp", "data.db.gz.part", "count.tmp", "names.tmp", "purge.tmp", "refs.tmp", "count.tmp-12ab", "refs.tmp-x"] {
        assert!(is_backup_stray(n), "{n:?}");
    }
    for n in ["data.db.gz", "data.db", "count.tmp2", "count.tmp.", "xcount.tmp", "prompts.count", "", "-", "version.txt", "COUNT.TMP"] {
        assert!(!is_backup_stray(n), "{n:?}");
    }
}

#[test]
fn a_restore_scope_is_one_of_all_data_or_settings() {
    assert_eq!(valid_scope("all"), Ok("all"));
    assert_eq!(valid_scope("data"), Ok("data"));
    assert_eq!(valid_scope("settings"), Ok("settings"));
    assert_eq!(valid_scope("x"), Err("unknown scope \"x\", expected all, data or settings".to_string()));
    assert!(valid_scope("").is_err());
    assert!(valid_scope("ALL").is_err());
    assert!(valid_scope(" all").is_err());
}

#[test]
fn retention_without_tiers_keeps_the_newest_and_never_drops_everything() {
    let names: Vec<String> = ["2024-01-01_00-00-00", "2024-01-02_00-00-00", "2024-01-03_00-00-00"].iter().map(|s| s.to_string()).collect();
    assert_eq!(backups_to_drop(&names, 1, None), names[..2].to_vec());
    assert_eq!(backups_to_drop(&names, 3, None), Vec::<String>::new());
    assert_eq!(backups_to_drop(&names, 0, None), names[..2].to_vec(), "zero means one, never all");
    assert_eq!(backups_to_drop(&[], 5, None), Vec::<String>::new());
}

#[test]
fn tiered_retention_keeps_one_backup_per_day_up_to_its_count() {
    let names: Vec<String> = ["2024-01-01_09-00-00", "2024-01-01_18-00-00", "2024-01-02_09-00-00", "2024-01-03_09-00-00"].iter().map(|s| s.to_string()).collect();
    let g = GfsConfig { daily: 2, weekly: 0, monthly: 0, yearly: 0 };
    // keep=1 keeps the newest; two daily slots add the newest of the two latest days.
    let dropped = backups_to_drop(&names, 1, Some(&g));
    assert_eq!(dropped, ["2024-01-01_09-00-00", "2024-01-01_18-00-00"]);
}

#[test]
fn tiered_retention_ignores_names_without_a_date_for_its_tiers() {
    let names: Vec<String> = ["junk", "2024-01-01_00-00-00", "2024-01-02_00-00-00"].iter().map(|s| s.to_string()).collect();
    let g = GfsConfig { daily: 5, weekly: 0, monthly: 0, yearly: 0 };
    assert_eq!(backups_to_drop(&names, 1, Some(&g)), ["junk"]);
}

#[test]
fn rotation_keeps_the_newest_snapshots_by_name() {
    let dir = rotation_dir("rot-plain", &["2026-01-01_10-00-00", "2026-01-02_10-00-00", "2026-01-03_10-00-00"]);
    rotate_backups_at(&dir, 2, None, &[]);
    assert_eq!(rotation_left(&dir), ["2026-01-02_10-00-00", "2026-01-03_10-00-00"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rotation_orders_snapshots_of_one_second_by_their_number() {
    let names = ["2026-01-01_10-00-00", "2026-01-01_10-00-00-2", "2026-01-01_10-00-00-10", "2026-01-01_10-00-00-9"];
    let dir = rotation_dir("rot-suffix", &names);
    rotate_backups_at(&dir, 2, None, &[]);
    assert_eq!(rotation_left(&dir), ["2026-01-01_10-00-00-10", "2026-01-01_10-00-00-9"]);
    let _ = fs::remove_dir_all(&dir);
    assert!(backup_order_key("2026-01-01_10-00-00-2") < backup_order_key("2026-01-01_10-00-00-10"));
    assert!(backup_order_key("2026-01-01_10-00-00") < backup_order_key("2026-01-01_10-00-00-2"));
    assert!(backup_order_key("2026-01-01_10-00-00-10") < backup_order_key("2026-01-01_10-00-01"));
}

#[test]
fn rotation_with_a_keep_of_zero_still_leaves_the_newest_snapshot() {
    let dir = rotation_dir("rot-zero", &["2026-01-01_10-00-00", "2026-01-02_10-00-00"]);
    rotate_backups_at(&dir, 0, None, &[]);
    assert_eq!(rotation_left(&dir), ["2026-01-02_10-00-00"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_protected_snapshot_survives_tiered_rotation_too() {
    let names = ["2026-01-01_10-00-00", "2026-01-02_10-00-00", "2026-01-03_10-00-00", "2026-01-04_10-00-00"];
    let dir = rotation_dir("rot-protect-gfs", &names);
    let g = GfsConfig { daily: 1, weekly: 0, monthly: 0, yearly: 0 };
    rotate_backups_at(&dir, 1, Some(g), &["2026-01-01_10-00-00"]);
    assert_eq!(rotation_left(&dir), ["2026-01-01_10-00-00", "2026-01-04_10-00-00"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_foreign_folder_holding_a_database_is_neither_listed_nor_rotated() {
    // The backup folder is user-chosen: a folder of the user's own that holds a data.db
    // ("2025 Archiv" sorts before every stamp, "1999" passes the character check) must survive.
    let names = ["2025 Archiv", "1999", "2026-01-01_10-00-00", "2026-01-02_10-00-00"];
    let dir = rotation_dir("rot-foreign", &names);
    rotate_backups_at(&dir, 1, None, &[]);
    assert_eq!(rotation_left(&dir), ["1999", "2025 Archiv", "2026-01-02_10-00-00"]);
    let listed: Vec<String> = list_backups_impl_at(&dir).into_iter().map(|b| b.name).collect();
    assert_eq!(listed, ["2026-01-02_10-00-00"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_protected_name_that_is_not_on_disk_changes_nothing() {
    let dir = rotation_dir("rot-protect-none", &["2026-01-01_10-00-00", "2026-01-02_10-00-00"]);
    rotate_backups_at(&dir, 1, None, &["2030-01-01_00-00-00"]);
    assert_eq!(rotation_left(&dir), ["2026-01-02_10-00-00"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rotation_of_a_missing_folder_does_nothing() {
    let dir = scratch_dir("fmt2", "rot-missing");
    let gone = dir.join("nope");
    rotate_backups_at(&gone, 1, None, &[]);
    assert!(!gone.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_with_a_plain_database_counts_as_a_snapshot() {
    let dir = scratch_dir("fmt2", "rot-plain-db");
    for n in ["2026-01-01_10-00-00", "2026-01-02_10-00-00"] {
        fs::create_dir_all(dir.join(n)).unwrap();
        fs::write(dir.join(n).join("data.db"), b"x").unwrap();
    }
    assert!(backup_db_file(&dir.join("2026-01-01_10-00-00")).is_some_and(|p| p.ends_with("data.db")));
    rotate_backups_at(&dir, 1, None, &[]);
    assert_eq!(rotation_left(&dir), ["2026-01-02_10-00-00"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_compressed_snapshot_is_found_before_a_plain_one() {
    let dir = scratch_dir("fmt2", "rot-gz-first");
    fs::write(dir.join("data.db"), b"x").unwrap();
    fs::write(dir.join(BACKUP_DB_GZ), b"x").unwrap();
    assert!(backup_db_file(&dir).is_some_and(|p| p.ends_with(BACKUP_DB_GZ)));
    let empty = scratch_dir("fmt2", "rot-no-db");
    assert!(backup_db_file(&empty).is_none());
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&empty);
}

// A stamp a year ahead of the clock: what is left behind when the clock is set back.
fn stamp_ahead(day: u8) -> String {
    let year: i32 = local_stamp()[..4].parse().unwrap();
    format!("{}-01-{day:02}_10-00-00", year + 1)
}

// A data folder with an empty store, and the folder its snapshots go to.
fn small_store(tag: &str) -> (PathBuf, PathBuf) {
    let data = scratch_dir("fmt2", tag);
    Connection::open(data.join("data.db"))
        .unwrap()
        .execute_batch("CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);")
        .unwrap();
    let root = data.join("backups");
    (data, root)
}

#[test]
fn the_backup_just_made_survives_snapshots_stamped_ahead() {
    let (data, root) = small_store("rot-ahead-made");
    for day in [1, 2] {
        super::diff_writes_common::fake_snapshot(&root, &stamp_ahead(day));
    }
    let made = do_backup_at(&data, &root, 2, None, true).unwrap();
    assert!(root.join(&made).exists(), "the returned snapshot must be on disk");
    let _ = fs::remove_dir_all(&data);
}

#[test]
fn snapshots_stamped_ahead_take_no_keep_place() {
    let (data, root) = small_store("rot-ahead-places");
    for name in [stamp_ahead(1), stamp_ahead(2), "2026-01-01_10-00-00".to_string()] {
        super::diff_writes_common::fake_snapshot(&root, &name);
    }
    // Back to back, so usually within one second.
    let first = do_backup_at(&data, &root, 2, None, true).unwrap();
    let second = do_backup_at(&data, &root, 2, None, true).unwrap();
    assert!(root.join(&first).exists(), "the previous real snapshot must not make way for later dated ones");
    assert!(root.join(&second).exists());
    assert!(!root.join("2026-01-01_10-00-00").exists(), "real snapshots still rotate");
    assert!(root.join(stamp_ahead(1)).exists() && root.join(stamp_ahead(2)).exists());
    let _ = fs::remove_dir_all(&data);
}

#[test]
fn tiered_rotation_passes_over_snapshots_stamped_ahead() {
    let (one, two) = (stamp_ahead(1), stamp_ahead(2));
    let names = ["2026-01-01_10-00-00", "2026-01-02_10-00-00", "2026-01-03_10-00-00", one.as_str(), two.as_str()];
    let dir = rotation_dir("rot-ahead-gfs", &names);
    let g = GfsConfig { daily: 2, weekly: 0, monthly: 0, yearly: 0 };
    rotate_backups_at(&dir, 1, Some(g), &[]);
    assert_eq!(rotation_left(&dir), names[1..]);
    let _ = fs::remove_dir_all(&dir);
}

// Two snapshots in one second: once the plain name is free again the next one takes it, and it
// sorts before its "-2" neighbour.
#[test]
fn a_new_backup_whose_name_sorts_oldest_survives_with_its_attachment() {
    let (data, root) = small_store("rot-reused-name");
    let files = data.join("files");
    fs::create_dir_all(&files).unwrap();
    let attached = files.join("p1760000000000000000_0_x.png");
    fs::write(&attached, b"x").unwrap();
    let p = Prompt { id: "p".into(), file_path: attached.to_string_lossy().to_string(), ..Default::default() };
    Connection::open(data.join("data.db"))
        .unwrap()
        .execute("INSERT INTO prompts VALUES (?1, 0, ?2)", rusqlite::params![p.id, serde_json::to_string(&p).unwrap()])
        .unwrap();
    let pending = backup_snapshot(&data, &root).unwrap();
    let base = fs::read_dir(&root).unwrap().flatten().next().unwrap().file_name().to_string_lossy().to_string();
    let neighbour = root.join(format!("{base}-2"));
    super::diff_writes_common::fake_snapshot(&root, &format!("{base}-2"));
    let made = backup_pack(pending, &root, 1, None, true).unwrap();
    assert!(root.join(&made).exists(), "the returned snapshot must be on disk");
    // The stand-in neighbour holds no database and would shelter every older file by itself.
    fs::remove_dir_all(&neighbour).unwrap();
    let empty = std::collections::HashSet::new();
    sweep_orphan_files_in(&files, &empty, || Some(std::collections::HashSet::new()), || snapshot_file_refs(&root, &data));
    assert!(attached.exists(), "the new snapshot names this file");
    let _ = fs::remove_dir_all(&data);
}

#[test]
fn deleting_a_backup_removes_only_a_snapshot_folder() {
    let dir = scratch_dir("backups", "delete-snapshot-only");
    touch(&dir.join("2026-01-01_10-00-00/data.db"));
    // Stamp-like names a user's own folders can have in a backup folder they picked.
    for own in ["2024/photo.jpg", "12/data.db", "2026-02-02_10-00-00/notes.txt"] {
        touch(&dir.join(own));
        let folder = own.split('/').next().unwrap();
        assert!(delete_backup_in(&dir, folder).is_err(), "{folder} is not a snapshot");
        assert!(dir.join(own).is_file(), "{own} stays");
    }
    assert_eq!(delete_backup_in(&dir, "2026-01-01_10-00-00"), Ok(()));
    assert!(!dir.join("2026-01-01_10-00-00").exists());
    assert_eq!(delete_backup_in(&dir, "2026-01-01_10-00-00"), Ok(()), "already gone");
    assert!(delete_backup_in(&dir, "../x").is_err());
    let _ = fs::remove_dir_all(&dir);
}

// The move takes backups and attachments along, but the rows inside a backup keep the old paths.
#[test]
fn a_backup_from_before_a_folder_move_keeps_and_finds_its_attachment() {
    let (data, root) = small_store("moved-refs");
    let name = "p1760000000000000000_3_x.png";
    let old = data.join("before").join("files").join(name);
    let here = data.join("files").join(name);
    let unused = data.join("files").join("p1760000000000000000_4_y.png");
    for f in [&old, &here, &unused] {
        touch(f);
    }
    let p = Prompt { id: "p".into(), file_path: old.to_string_lossy().to_string(), icon_path: old.to_string_lossy().to_string(), ..Default::default() };
    Connection::open(data.join("data.db"))
        .unwrap()
        .execute("INSERT INTO prompts VALUES (?1, 0, ?2)", rusqlite::params![p.id, serde_json::to_string(&p).unwrap()])
        .unwrap();
    backup_pack(backup_snapshot(&data, &root).unwrap(), &root, 5, None, true).unwrap();
    let empty = std::collections::HashSet::new();
    sweep_orphan_files_in(&data.join("files"), &empty, || Some(std::collections::HashSet::new()), || snapshot_file_refs(&root, &data));
    assert!(here.exists(), "the backup needs it");
    assert!(!unused.exists(), "nothing names this one");

    // While the old file is there the row keeps it, afterwards it finds the moved one.
    let mut rows = vec![p];
    resolve_relative_file_paths(&data, &mut rows);
    assert_eq!(Path::new(&rows[0].file_path), old);
    fs::remove_file(&old).unwrap();
    resolve_relative_file_paths(&data, &mut rows);
    assert_eq!((Path::new(&rows[0].file_path), Path::new(&rows[0].icon_path)), (here.as_path(), here.as_path()));
    // A file of the user's own keeps its path, there or not.
    let theirs = data.join("before").join("files").join("photo.png").to_string_lossy().to_string();
    touch(&data.join("files").join("photo.png"));
    rows[0].file_path = theirs.clone();
    resolve_relative_file_paths(&data, &mut rows);
    assert_eq!(rows[0].file_path, theirs);
    let _ = fs::remove_dir_all(&data);
}
