use super::*;
use crate::args::Account;
use crate::perf::jvm::Priority;
use serde_json::{json, Value};

/// A result as the companion mod writes it (spec section 13, keys in order).
fn good() -> Value {
    json!({
        "schema": 1, "valid": true, "problems": [], "firstRun": false,
        "world": "hengst-bench", "seed": 20261203, "warmupSeconds": 30, "measureSeconds": 60,
        "degreesPerSecond": 6.0, "pitch": 0.0, "frames": 14400, "durationMs": 60000.5,
        "avgFps": 240.0, "onePercentLowFps": 120.5, "medianFrameMs": 4.1, "p99FrameMs": 8.0,
        "maxFrameMs": 30.0, "focusShare": 1.0, "gameVersion": "1.21.11",
        "javaVersion": "21.0.5", "gc": ["G1 Young Generation", "G1 Old Generation"],
        "maxMemoryMb": 4096, "modCount": 4, "renderer": "Test GPU"
    })
}

fn bytes(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

fn with(key: &str, value: Value) -> Vec<u8> {
    let mut v = good();
    v[key] = value;
    bytes(&v)
}

fn invalid(r: Result<BenchResult>) -> String {
    match r {
        Err(Error::BenchInvalid(why)) => why,
        other => panic!("expected BenchInvalid, got {other:?}"),
    }
}

#[test]
fn bench_refuses_unsupported_versions_and_loaders() {
    check_supported("1.21.11", LoaderKind::Fabric).unwrap();
    check_supported("26.3", LoaderKind::Fabric).unwrap();
    check_supported("1.8.9", LoaderKind::LegacyFabric).unwrap();
    for (game, loader) in [
        ("1.21.11", LoaderKind::Quilt),
        ("1.8.9", LoaderKind::Fabric),
        ("1.21.10", LoaderKind::Fabric),
        ("26.3", LoaderKind::NeoForge),
    ] {
        assert!(
            matches!(
                check_supported(game, loader),
                Err(Error::BenchUnsupported { .. })
            ),
            "{game} {loader:?}"
        );
    }
}

#[test]
fn a_result_as_the_mod_writes_it_is_read() {
    let r = parse_result(&bytes(&good())).unwrap();
    assert!(r.counted());
    assert_eq!(r.avg_fps, 240.0);
    // Java's Double.toString may write an exponent.
    let r = parse_result(&with("durationMs", json!(1.0e10))).unwrap();
    assert_eq!(r.duration_ms, 1.0e10);
    let text = String::from_utf8(bytes(&good()))
        .unwrap()
        .replace("60000.5", "6.00005E4");
    assert_eq!(parse_result(text.as_bytes()).unwrap().duration_ms, 60000.5);
}

#[test]
fn result_outside_limits_is_invalid() {
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("negative fps", with("avgFps", json!(-1.0))),
        ("share above one", with("focusShare", json!(1.5))),
        ("negative frame time", with("p99FrameMs", json!(-0.1))),
        ("pitch", with("pitch", json!(91.0))),
        ("turn rate", with("degreesPerSecond", json!(400.0))),
        ("schema", with("schema", json!(2))),
        (
            "unknown problem",
            with("problems", json!(["unfocused", "x"])),
        ),
        (
            "valid with problems",
            with("problems", json!(["unfocused"])),
        ),
        ("fraction frames", with("frames", json!(1.5))),
        ("string number", with("avgFps", json!("240"))),
        ("long renderer", with("renderer", json!("x".repeat(300)))),
        ("many gc", with("gc", json!(vec!["G1"; 20]))),
        ("truncated", b"{\"schema\":1".to_vec()),
        ("NaN", {
            let t = String::from_utf8(bytes(&good())).unwrap();
            t.replace("240.0", "NaN").into_bytes()
        }),
        ("Infinity", {
            let t = String::from_utf8(bytes(&good())).unwrap();
            t.replace("240.0", "Infinity").into_bytes()
        }),
    ];
    for (what, b) in cases {
        let why = invalid(parse_result(&b));
        assert!(!why.is_empty(), "{what}");
    }
    let mut extra = good();
    extra["token"] = json!("x");
    invalid(parse_result(&bytes(&extra)));
    let mut missing = good();
    missing.as_object_mut().unwrap().remove("renderer");
    invalid(parse_result(&bytes(&missing)));
    // A too large file is not read.
    let dir = tempfile::tempdir().unwrap();
    let big = dir.path().join("r.json");
    std::fs::write(&big, vec![b' '; MAX_RESULT_BYTES as usize + 1]).unwrap();
    invalid(read_result(&big));
    invalid(read_result(&dir.path().join("missing.json")));
}

#[test]
fn unfocused_run_is_not_counted() {
    let mut v = good();
    v["valid"] = json!(false);
    v["problems"] = json!(["unfocused"]);
    v["focusShare"] = json!(0.9);
    let r = parse_result(&bytes(&v)).unwrap();
    assert!(!r.counted());
    let mut first = good();
    first["firstRun"] = json!(true);
    assert!(!parse_result(&bytes(&first)).unwrap().counted());
    let v = (ProfileId::Vanilla, Hud::Off);
    let runs = vec![(v, r), (v, parse_result(&bytes(&good())).unwrap())];
    let s = summarize(&[v], &runs);
    assert_eq!((s[0].counted, s[0].invalid), (1, 1));
    assert_eq!(s[0].avg_fps, 240.0);
}

#[test]
fn runs_alternate_between_profiles() {
    use ProfileId::*;
    let off = |p| (p, Hud::Off);
    assert_eq!(
        run_order(&[Vanilla, Balanced, MaxFps], &[Hud::Off], 2),
        [
            off(Vanilla),
            off(Balanced),
            off(MaxFps),
            off(Vanilla),
            off(Balanced),
            off(MaxFps)
        ]
    );
    assert!(run_order(&[Vanilla], &[Hud::Off], 0).is_empty());
}

#[test]
fn hud_cases_alternate_with_profiles() {
    use ProfileId::*;
    assert_eq!(
        run_order(&[Vanilla, MaxFps], &[Hud::Off, Hud::Default], 2),
        [
            (Vanilla, Hud::Off),
            (Vanilla, Hud::Default),
            (MaxFps, Hud::Off),
            (MaxFps, Hud::Default),
            (Vanilla, Hud::Off),
            (Vanilla, Hud::Default),
            (MaxFps, Hud::Off),
            (MaxFps, Hud::Default),
        ]
    );
    // The names on the command line and in the configuration.
    for (hud, slug) in [
        (Hud::Off, "off"),
        (Hud::Default, "default"),
        (Hud::All, "all"),
    ] {
        assert_eq!(hud.slug(), slug);
        assert_eq!(slug.parse::<Hud>().unwrap(), hud);
    }
    assert!("Default".parse::<Hud>().is_err());
    assert!("none".parse::<Hud>().is_err());
    // The configuration carries the case and the focus wait.
    let config = serde_json::to_value(BenchConfig::new(false, Hud::Default)).unwrap();
    assert_eq!(config["hud"], "default");
    assert_eq!(config["focusWaitSeconds"], 300);
    // The focus wait counts towards the time limit.
    let c = BenchConfig::new(false, Hud::Off);
    assert_eq!(
        c.time_limit(),
        Duration::from_secs(600 + 120 + 300 + 30 + 60)
    );
}

/// A result of a run with the given HUD echo, mean frame time `frame_ms` and measure window.
fn run_with(hud: &str, frame_ms: f64, window: Option<(u64, u64)>) -> BenchResult {
    let mut v = good();
    v["hud"] = json!(hud);
    v["frames"] = json!(10000);
    v["durationMs"] = json!(frame_ms * 10000.0);
    if let Some((start, end)) = window {
        v["measureStartMillis"] = json!(start);
        v["measureEndMillis"] = json!(end);
    }
    parse_result(&bytes(&v)).unwrap()
}

#[test]
fn added_frame_time_is_difference_of_median_mean_frame_times() {
    use ProfileId::*;
    let runs = vec![
        ((Vanilla, Hud::Off), run_with("off", 4.0, None)),
        ((Vanilla, Hud::Default), run_with("default", 4.05, None)),
        ((Vanilla, Hud::Off), run_with("off", 4.2, None)),
        ((Vanilla, Hud::Default), run_with("default", 4.1, None)),
        ((Vanilla, Hud::Off), run_with("off", 3.9, None)),
        ((Vanilla, Hud::Default), run_with("default", 4.3, None)),
        // Not counted: neither in the case nor in the baseline.
        ((Vanilla, Hud::Default), {
            let mut r = run_with("default", 99.0, None);
            r.first_run = true;
            r
        }),
    ];
    let cases = [(Vanilla, Hud::Off), (Vanilla, Hud::Default)];
    let added = added_frame_times(&cases, &runs);
    assert_eq!(added.len(), 1, "one line per case other than off");
    let a = &added[0];
    assert_eq!((a.profile, a.hud), (Vanilla, Hud::Default));
    // Medians: case 4.1 ms, off 4.0 ms: 100 us.
    assert!((a.micros - 100.0).abs() < 1e-6, "{}", a.micros);
    assert_eq!((a.counted, a.counted_off), (3, 3));
    let line = added_line(a);
    assert!(line.contains("vanilla default"), "{line}");
    assert!(line.contains("+100.0 us"), "{line}");
    assert!(line.contains("3 runs, 3 off runs"), "{line}");
    // Without counted runs on either side: no number.
    let none = added_frame_times(&cases, &runs[..1]);
    assert!(none[0].micros.is_nan());
    assert!(added_line(&none[0]).contains("no counted runs"));
    // The table has the HUD column.
    let t = table(&summarize(&cases, &runs));
    assert!(t.starts_with("| Profile | HUD | Runs |"), "{t}");
    assert!(t.contains("| vanilla | default | 3 |"), "{t}");
}

#[test]
fn run_with_foreground_gap_in_measure_window_is_not_counted() {
    let mut r = run_with("off", 4.0, Some((10_000, 70_000)));
    assert!(r.counted());
    mark_foreground(&mut r, &[2_000, 40_000]);
    assert_eq!(r.local_problems, [NOT_FOREGROUND]);
    assert!(!r.counted());
    // At the very edges of the window as well.
    for at in [10_000, 70_000] {
        let mut r = run_with("off", 4.0, Some((10_000, 70_000)));
        mark_foreground(&mut r, &[at]);
        assert!(!r.counted(), "{at}");
    }
    // The run line names it.
    let r2 = {
        let mut r = run_with("off", 4.0, Some((10_000, 70_000)));
        mark_foreground(&mut r, &[40_000]);
        r
    };
    let runs = vec![((ProfileId::Vanilla, Hud::Off), r2)];
    let s = summarize(&[(ProfileId::Vanilla, Hud::Off)], &runs);
    assert_eq!((s[0].counted, s[0].invalid), (0, 1));
}

#[test]
fn foreground_gap_outside_measure_window_is_ignored() {
    let mut r = run_with("off", 4.0, Some((10_000, 70_000)));
    mark_foreground(&mut r, &[1_000, 9_999, 70_001, 80_000]);
    assert!(r.local_problems.is_empty());
    assert!(r.counted());
    // A result without the window (a jar from before B1): the probe cannot place the gap, the
    // run is judged as before by the mod's own focus check.
    let mut old = run_with("off", 4.0, None);
    mark_foreground(&mut old, &[40_000]);
    assert!(old.counted());
}

#[test]
fn old_result_without_new_fields_parses() {
    // `good()` is a result as the mod wrote it before B1: no hud, no measure times.
    let r = parse_result(&bytes(&good())).unwrap();
    assert_eq!(r.hud, None);
    assert_eq!((r.measure_start_millis, r.measure_end_millis), (None, None));
    assert!(r.counted());
    // An old jar measures without HUD: it fits the case off.
    check_hud(&r, Hud::Off).unwrap();
    // A new result with every field.
    let r = run_with("default", 4.0, Some((1, 2)));
    assert_eq!(r.hud.as_deref(), Some("default"));
    assert_eq!(r.measure_start_millis, Some(1));
    // Checked like every other field.
    let mut v = good();
    v["hud"] = json!("everything");
    invalid(parse_result(&bytes(&v)));
    let mut v = good();
    v["measureStartMillis"] = json!(5);
    v["measureEndMillis"] = json!(4);
    invalid(parse_result(&bytes(&v)));
    let mut v = good();
    v["measureStartMillis"] = json!(5);
    invalid(parse_result(&bytes(&v)));
    let mut v = good();
    v["measureStartMillis"] = json!(-5);
    v["measureEndMillis"] = json!(4);
    invalid(parse_result(&bytes(&v)));
    // A field only the launcher sets is not read from the file.
    let mut v = good();
    v["localProblems"] = json!([]);
    invalid(parse_result(&bytes(&v)));
}

#[test]
fn hud_echo_mismatch_invalidates_the_run() {
    let old = parse_result(&bytes(&good())).unwrap();
    let why = invalid(check_hud(&old, Hud::Default).map(|_| old.clone()));
    assert_eq!(
        why,
        "the companion jar does not support the HUD case; build a newer one"
    );
    let r = run_with("all", 4.0, None);
    invalid(check_hud(&r, Hud::Default).map(|_| r.clone()));
    check_hud(&r, Hud::All).unwrap();
}

#[test]
fn cpu_name_falls_back_to_processor_identifier() {
    assert_eq!(
        cpu_name(
            Some("  AMD Ryzen 7 7800X3D 8-Core Processor   ".into()),
            Some("AMD64 Family 25".into())
        ),
        "AMD Ryzen 7 7800X3D 8-Core Processor"
    );
    assert_eq!(
        cpu_name(None, Some("AMD64 Family 25".into())),
        "AMD64 Family 25"
    );
    assert_eq!(cpu_name(Some("   ".into()), None), "unknown");
    assert_eq!(cpu_name(None, None), "unknown");
}

#[test]
fn summary_uses_medians_of_runs() {
    let run = |fps: f64, low: f64, median: f64, p99: f64| {
        let mut v = good();
        v["avgFps"] = json!(fps);
        v["onePercentLowFps"] = json!(low);
        v["medianFrameMs"] = json!(median);
        v["p99FrameMs"] = json!(p99);
        parse_result(&bytes(&v)).unwrap()
    };
    let (max, van) = (
        (ProfileId::MaxFps, Hud::Off),
        (ProfileId::Vanilla, Hud::Off),
    );
    let runs = vec![
        (max, run(300.0, 100.0, 3.0, 9.0)),
        (van, run(100.0, 50.0, 10.0, 20.0)),
        (max, run(100.0, 300.0, 5.0, 7.0)),
        (max, run(200.0, 200.0, 4.0, 8.0)),
        (van, run(200.0, 70.0, 6.0, 30.0)),
    ];
    let s = summarize(&[van, max], &runs);
    assert_eq!(s[0].profile, ProfileId::Vanilla);
    // Even count: the mean of the two middle values.
    assert_eq!(
        (
            s[0].avg_fps,
            s[0].one_percent_low_fps,
            s[0].median_frame_ms,
            s[0].p99_frame_ms
        ),
        (150.0, 60.0, 8.0, 25.0)
    );
    assert_eq!(
        (
            s[1].avg_fps,
            s[1].one_percent_low_fps,
            s[1].median_frame_ms,
            s[1].p99_frame_ms
        ),
        (200.0, 200.0, 4.0, 8.0)
    );
    assert_eq!(s[1].counted, 3);
    let t = table(&s);
    assert!(
        t.contains("| max-fps | off | 3 | 200.0 | 200.0 | 4.00 | 8.00 |"),
        "{t}"
    );
    // A profile without counted runs.
    let none = summarize(&[(ProfileId::Balanced, Hud::Off)], &runs);
    assert_eq!(none[0].counted, 0);
    assert!(table(&none).contains("| balanced | off | 0 | - | - | - | - |"));
}

fn data() -> (tempfile::TempDir, Paths) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("root"));
    std::fs::create_dir_all(paths.root()).unwrap();
    (dir, paths)
}

/// A normal instance with the same game, loader and name a benchmark instance would get.
fn normal(paths: &Paths) -> Instance {
    instances::create(
        paths,
        &NewInstance {
            name: "Benchmark 1.21.11 max-fps".into(),
            game: "1.21.11".into(),
            loader: Some(InstanceLoader {
                kind: LoaderKind::Fabric,
                version: None,
            }),
        },
        1,
    )
    .unwrap()
}

fn jar(dir: &Path, name: &str) -> PathBuf {
    let file = dir.join(name);
    std::fs::write(&file, b"PK companion").unwrap();
    file
}

use std::path::PathBuf;

#[test]
fn bench_never_writes_into_a_normal_instance() {
    let (dir, paths) = data();
    let plain = normal(&paths);
    let before = std::fs::read(plain.dir.join("instance.json")).unwrap();
    let b = find_or_create(&paths, "1.21.11", LoaderKind::Fabric, ProfileId::MaxFps, 2).unwrap();
    assert_ne!(b.id, plain.id, "a new instance, not the normal one");
    assert!(is_bench(&b) && !is_bench(&plain));
    assert_eq!(b.config.name, "Benchmark 1.21.11 max-fps");
    // Found again, not made twice.
    let again =
        find_or_create(&paths, "1.21.11", LoaderKind::Fabric, ProfileId::MaxFps, 3).unwrap();
    assert_eq!(again.id, b.id);
    let other =
        find_or_create(&paths, "1.21.11", LoaderKind::Fabric, ProfileId::Vanilla, 3).unwrap();
    assert_ne!(other.id, b.id);
    // Every writing step refuses the normal instance.
    let j = jar(dir.path(), "hengst-0.3.0+1.21.11.jar");
    for refused in [
        copy_mod_jar(&paths, &plain.id, &j).map(|_| ()),
        write_options(&paths, &plain.id),
        write_config(&paths, &plain.id, &BenchConfig::new(true, Hud::Off)).map(|_| ()),
    ] {
        assert!(
            matches!(refused, Err(Error::BenchInvalid(_))),
            "{refused:?}"
        );
    }
    assert!(!plain.dir.join("mods").exists());
    assert!(!plain.dir.join("options.txt").exists());
    assert!(!plain.dir.join(BENCH_DIR).exists());
    assert_eq!(
        std::fs::read(plain.dir.join("instance.json")).unwrap(),
        before
    );
}

/// The API mod is asked for by its Modrinth project id: the client drops versions whose
/// `project_id` is not the id asked for, so a slug would find nothing.
#[test]
fn api_mod_is_named_by_its_modrinth_id() {
    let catalog = crate::perf::profiles::Catalog::shipped().unwrap();
    for (loader, key) in [
        (LoaderKind::Fabric, "fabric-api"),
        (LoaderKind::LegacyFabric, "legacy-fabric-api"),
    ] {
        let id = catalog.project(key).unwrap().modrinth.as_deref().unwrap();
        assert_eq!(api_project(loader), id, "{key}");
    }
}

#[test]
fn options_file_is_written_only_in_bench_instances() {
    let (_dir, paths) = data();
    let b = find_or_create(
        &paths,
        "1.8.9",
        LoaderKind::LegacyFabric,
        ProfileId::Vanilla,
        1,
    )
    .unwrap();
    let file = b.dir.join("options.txt");
    std::fs::write(&file, "lang:de_de\nmaxFps:60\nenableVsync:true\n").unwrap();
    write_options(&paths, &b.id).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.contains(&"lang:de_de"), "other lines stay: {text}");
    assert!(lines.contains(&"maxFps:260") && lines.contains(&"enableVsync:false"));
    assert!(lines.contains(&"pauseOnLostFocus:false"));
    // Plan: sound off and render distance 12. The accessibility onboarding of 1.21.11 and 26.3
    // would stand in front of the title screen on a fresh instance (keys as the games write them).
    assert!(lines.contains(&"soundCategory_master:0.0"), "{text}");
    assert!(lines.contains(&"renderDistance:12"), "{text}");
    assert!(lines.contains(&"onboardAccessibility:false"), "{text}");
    // The default "afk" limits the frame rate when nobody touches mouse or keyboard, which is
    // exactly a measuring run.
    assert!(
        lines.contains(&"inactivityFpsLimit:\"minimized\""),
        "{text}"
    );
    assert_eq!(lines.iter().filter(|l| l.starts_with("maxFps:")).count(), 1);
    // Written twice: the same file.
    write_options(&paths, &b.id).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    // A normal instance: refused (see also bench_never_writes_into_a_normal_instance).
    let plain = normal(&paths);
    assert!(write_options(&paths, &plain.id).is_err());
}

#[test]
fn mod_jar_must_match_the_game_version() {
    let (dir, paths) = data();
    let b = find_or_create(&paths, "1.21.11", LoaderKind::Fabric, ProfileId::Vanilla, 1).unwrap();
    for name in [
        "hengst-0.3.0+26.3.jar",
        "hengst-0.3.0+1.21.11.zip",
        "hengst.jar",
    ] {
        let j = jar(dir.path(), name);
        assert!(
            matches!(copy_mod_jar(&paths, &b.id, &j), Err(Error::BenchInvalid(_))),
            "{name}"
        );
    }
    // A folder is no jar.
    let folder = dir.path().join("x+1.21.11.jar");
    std::fs::create_dir(&folder).unwrap();
    assert!(copy_mod_jar(&paths, &b.id, &folder).is_err());
    // The right one is copied, with its SHA-512.
    let j = jar(dir.path(), "hengst-0.3.0+1.21.11.jar");
    let sha = copy_mod_jar(&paths, &b.id, &j).unwrap();
    assert_eq!(sha.len(), 128);
    let target = b.dir.join("mods").join("hengst-0.3.0+1.21.11.jar");
    assert_eq!(std::fs::read(&target).unwrap(), b"PK companion");
    // Copied again (a new build): replaced, since it is ours.
    std::fs::write(&j, b"PK companion 2").unwrap();
    copy_mod_jar(&paths, &b.id, &j).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"PK companion 2");
    // A newer jar replaces the one put there before.
    let newer = jar(dir.path(), "hengst-0.3.1+1.21.11.jar");
    copy_mod_jar(&paths, &b.id, &newer).unwrap();
    assert!(!target.exists());
    assert!(b.dir.join("mods").join("hengst-0.3.1+1.21.11.jar").exists());
    // A file the user put there under the name is not overwritten.
    let user = b.dir.join("mods").join("hengst-0.4.0+1.21.11.jar");
    std::fs::write(&user, b"user").unwrap();
    let j = jar(dir.path(), "hengst-0.4.0+1.21.11.jar");
    assert!(copy_mod_jar(&paths, &b.id, &j).is_err());
    assert_eq!(std::fs::read(&user).unwrap(), b"user");
}

#[test]
fn mod_jar_on_a_network_path_is_refused() {
    let (_dir, paths) = data();
    let b = find_or_create(&paths, "1.21.11", LoaderKind::Fabric, ProfileId::Vanilla, 1).unwrap();
    for unc in [
        r"\\nonexistent.invalid\share\hengst-0.3.0+1.21.11.jar",
        "//nonexistent.invalid/share/hengst-0.3.0+1.21.11.jar",
        r"/\nonexistent.invalid\share\hengst-0.3.0+1.21.11.jar",
    ] {
        let err = copy_mod_jar(&paths, &b.id, Path::new(unc)).unwrap_err();
        assert!(
            err.to_string().contains("plain file on a local drive"),
            "{unc}: {err}"
        );
    }
}

#[test]
fn mod_jar_copy_never_writes_through_a_placed_temp_name() {
    let (dir, paths) = data();
    let b = find_or_create(&paths, "1.21.11", LoaderKind::Fabric, ProfileId::Vanilla, 1).unwrap();
    let mods = b.dir.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    // A file at the old fixed temp name: neither overwritten nor moved into place.
    let placed = mods.join(".hengst-0.3.0+1.21.11.jar.tmp");
    std::fs::write(&placed, b"placed").unwrap();
    let j = jar(dir.path(), "hengst-0.3.0+1.21.11.jar");
    copy_mod_jar(&paths, &b.id, &j).unwrap();
    assert_eq!(std::fs::read(&placed).unwrap(), b"placed");
    assert_eq!(
        std::fs::read(mods.join("hengst-0.3.0+1.21.11.jar")).unwrap(),
        b"PK companion"
    );
}

fn prepared(game_dir: &Path) -> Prepared {
    Prepared {
        java: PathBuf::from("java"),
        args: vec!["-Xmx2G".into(), "net.minecraft.Main".into()],
        game_dir: game_dir.to_path_buf(),
        version_id: "1.21.11".into(),
        loader: None,
        loader_list_from_cache: false,
        priority: Priority::Normal,
        account: Account::offline("Dev"),
        instance: "x".into(),
        game_log_dir: PathBuf::from("logs/game"),
        run_lock: PathBuf::from("tmp/run-x.lock"),
    }
}

#[test]
fn property_path_stays_inside_the_game_dir() {
    let (_dir, paths) = data();
    let b = find_or_create(&paths, "26.3", LoaderKind::Fabric, ProfileId::Balanced, 1).unwrap();
    let rel = write_config(&paths, &b.id, &BenchConfig::new(true, Hud::Off)).unwrap();
    let config: Value = serde_json::from_slice(&std::fs::read(b.dir.join(&rel)).unwrap()).unwrap();
    assert_eq!(config["resultFile"], RESULT_FILE);
    assert_eq!(config["firstRun"], true);
    assert_eq!(config["warmupSeconds"], 30);
    let mut p = prepared(&b.dir);
    bench_property(&mut p, &rel).unwrap();
    let expected = format!(
        "-Dhengst.bench={}",
        b.dir.join(BENCH_DIR).join(CONFIG_FILE).display()
    );
    assert_eq!(p.args[0], expected, "a JVM option before the main class");
    assert_eq!(
        p.args
            .iter()
            .filter(|a| a.starts_with("-Dhengst.bench="))
            .count(),
        1
    );
    for bad in ["../x.json", "C:/x.json", "a\\b.json", "/x.json", ""] {
        let mut p = prepared(&b.dir);
        assert!(bench_property(&mut p, bad).is_err(), "{bad}");
        assert_eq!(p.args.len(), 2);
    }
}

// L3: the shipped companion jar in benchmark instances. wiremock serves the API mod and the jar
// under the release path (reached through the crate-internal `install_shipped_jar_from`).

use crate::companion::{self, Manifest};
use crate::content::modrinth::Modrinth;
use crate::download::{http_client, sha1_hex, sha512_hex};
use crate::process::CancelFlag;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const RELEASE_PATH: &str = "/clemensjl/hengst-client/releases/download/mod-v";
const SHIPPED_JAR: &str = "hengst-mod-0.9.0+1.21.11.jar";

/// Serves Fabric API and the 0.9.0 jar for 1.21.11; returns the manifest naming the jar.
async fn release(server: &MockServer) -> Manifest {
    let api = b"PK api".to_vec();
    Mock::given(method("GET"))
        .and(path("/v2/project/P7dR8mSH/version"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
            "id": "APIV0001", "project_id": "P7dR8mSH", "name": "Fabric API 0.1",
            "version_type": "release",
            "game_versions": ["1.21.11"], "loaders": ["fabric"],
            "date_published": "2099-01-01T00:00:00Z", "dependencies": [],
            "files": [{"hashes": {"sha1": sha1_hex(&api), "sha512": sha512_hex(&api)},
                "url": format!("{}/files/fabric-api.jar", server.uri()),
                "filename": "fabric-api.jar", "primary": true, "size": api.len()}]
        }])))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/files/fabric-api.jar"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(api))
        .mount(server)
        .await;
    let jar = b"PK hengst 0.9.0".to_vec();
    Mock::given(method("GET"))
        .and(path(format!("{RELEASE_PATH}0.9.0/{SHIPPED_JAR}")))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jar.clone()))
        .mount(server)
        .await;
    Manifest::from_json(
        &json!({"schema": 1, "modVersion": "0.9.0", "entries": [{
            "game": "1.21.11", "loader": "fabric", "file": SHIPPED_JAR, "size": jar.len(),
            "sha512": sha512_hex(&jar),
            "url": format!("{}0.9.0/{SHIPPED_JAR}", companion::URL_PREFIX), "api": "P7dR8mSH"}]})
        .to_string(),
    )
    .unwrap()
}

/// Only companion jars may be replaced in a benchmark instance: they are deleted.
fn delete_companion(p: &Path) -> Result<()> {
    assert!(p
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("hengst-mod-"));
    std::fs::remove_file(p)?;
    Ok(())
}

async fn shipped(paths: &Paths, id: &str, m: &Manifest, server: &MockServer) -> Result<String> {
    install_shipped_jar_from(
        paths,
        id,
        m,
        &Modrinth::new(http_client(), server.uri()),
        &http_client(),
        &delete_companion,
        std::sync::Arc::new(|_| {}),
        &CancelFlag::new(),
        5,
        &format!("{}{RELEASE_PATH}", server.uri()),
    )
    .await
}

async fn jar_requests(server: &MockServer) -> usize {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.url.path().ends_with(SHIPPED_JAR))
        .count()
}

#[tokio::test]
async fn bench_without_mod_jar_uses_the_manifest() {
    let (dir, paths) = data();
    let server = MockServer::start().await;
    let m = release(&server).await;
    let b = find_or_create(&paths, "1.21.11", LoaderKind::Fabric, ProfileId::Vanilla, 1).unwrap();
    // An earlier run with --mod-jar left a local build: it goes, or two companion mods would load.
    let local = jar(dir.path(), "hengst-mod-0.0.1+1.21.11.jar");
    copy_mod_jar(&paths, &b.id, &local).unwrap();
    let mods = b.dir.join("mods");
    let sha = shipped(&paths, &b.id, &m, &server).await.unwrap();
    assert_eq!(sha, m.entry("1.21.11", LoaderKind::Fabric).unwrap().sha512);
    assert_eq!(
        std::fs::read(mods.join(SHIPPED_JAR)).unwrap(),
        b"PK hengst 0.9.0"
    );
    assert!(mods.join("fabric-api.jar").is_file());
    assert!(!mods.join("hengst-mod-0.0.1+1.21.11.jar").exists());
    let marker = &instances::load(&paths, &b.id).unwrap().config.extra[MARKER];
    assert!(marker["modJar"].is_null(), "{marker}");
    assert_eq!(
        companion::status(&paths, &b.id, &m).unwrap(),
        companion::Status::Installed {
            version: "0.9.0".into(),
            enabled: true
        }
    );
    // Installed already: nothing is downloaded again.
    assert_eq!(jar_requests(&server).await, 1);
    shipped(&paths, &b.id, &m, &server).await.unwrap();
    assert_eq!(jar_requests(&server).await, 1);
    // Never a normal instance.
    let plain = normal(&paths);
    let r = shipped(&paths, &plain.id, &m, &server).await;
    assert!(matches!(r, Err(Error::BenchInvalid(_))), "{r:?}");
    assert!(!plain.dir.join("mods").exists());
    assert_eq!(jar_requests(&server).await, 1);
}

#[tokio::test]
async fn bench_with_mod_jar_switches_the_shipped_jar_off() {
    let (dir, paths) = data();
    let server = MockServer::start().await;
    let m = release(&server).await;
    let b = find_or_create(&paths, "1.21.11", LoaderKind::Fabric, ProfileId::Vanilla, 1).unwrap();
    shipped(&paths, &b.id, &m, &server).await.unwrap();
    let mods = b.dir.join("mods");
    let local = jar(dir.path(), "hengst-0.3.0+1.21.11.jar");
    copy_mod_jar(&paths, &b.id, &local).unwrap();
    // Switched off, not deleted: the file and the book entry stay.
    assert!(!mods.join(SHIPPED_JAR).exists());
    assert!(mods.join(format!("{SHIPPED_JAR}.disabled")).is_file());
    assert!(mods.join("hengst-0.3.0+1.21.11.jar").is_file());
    assert_eq!(
        companion::status(&paths, &b.id, &m).unwrap(),
        companion::Status::Installed {
            version: "0.9.0".into(),
            enabled: false
        }
    );
    // Reversible: a run without --mod-jar switches it on again and drops the local build.
    shipped(&paths, &b.id, &m, &server).await.unwrap();
    assert!(mods.join(SHIPPED_JAR).is_file());
    assert!(!mods.join("hengst-0.3.0+1.21.11.jar").exists());
    assert_eq!(jar_requests(&server).await, 1);
}

#[tokio::test]
async fn a_jar_bench_did_not_place_is_never_removed_or_overwritten() {
    let (dir, paths) = data();
    let server = MockServer::start().await;
    let m = release(&server).await;
    let b = find_or_create(&paths, "1.21.11", LoaderKind::Fabric, ProfileId::Vanilla, 1).unwrap();
    shipped(&paths, &b.id, &m, &server).await.unwrap();
    let mods = b.dir.join("mods");
    let off = mods.join(format!("{SHIPPED_JAR}.disabled"));
    // A local build under the shipped jar's name: the shipped one is switched off, the copy takes
    // the name, and a run without --mod-jar takes the copy out and switches the shipped one on.
    let local = jar(dir.path(), SHIPPED_JAR);
    copy_mod_jar(&paths, &b.id, &local).unwrap();
    assert_eq!(
        std::fs::read(mods.join(SHIPPED_JAR)).unwrap(),
        b"PK companion"
    );
    assert_eq!(std::fs::read(&off).unwrap(), b"PK hengst 0.9.0");
    shipped(&paths, &b.id, &m, &server).await.unwrap();
    assert_eq!(
        std::fs::read(mods.join(SHIPPED_JAR)).unwrap(),
        b"PK hengst 0.9.0"
    );
    assert!(!off.exists());

    // The copy is replaced by someone else's file: it is no longer the one bench put there.
    copy_mod_jar(&paths, &b.id, &local).unwrap();
    std::fs::write(mods.join(SHIPPED_JAR), b"PK the user's own").unwrap();
    // Neither deleted nor overwritten: switching the shipped jar on fails loudly.
    let r = shipped(&paths, &b.id, &m, &server).await;
    assert!(
        matches!(&r, Err(Error::ContentFileExists { file }) if file == SHIPPED_JAR),
        "{r:?}"
    );
    assert_eq!(
        std::fs::read(mods.join(SHIPPED_JAR)).unwrap(),
        b"PK the user's own"
    );
    assert_eq!(std::fs::read(&off).unwrap(), b"PK hengst 0.9.0");
    // A --mod-jar run does not overwrite it either.
    assert!(copy_mod_jar(&paths, &b.id, &local).is_err());
    assert_eq!(
        std::fs::read(mods.join(SHIPPED_JAR)).unwrap(),
        b"PK the user's own"
    );
    assert_eq!(jar_requests(&server).await, 1);
}

#[test]
fn a_changed_earlier_local_jar_blocks_the_next_one() {
    let (dir, paths) = data();
    let b = find_or_create(&paths, "1.21.11", LoaderKind::Fabric, ProfileId::Vanilla, 1).unwrap();
    let mods = b.dir.join("mods");
    copy_mod_jar(&paths, &b.id, &jar(dir.path(), "hengst-0.3.0+1.21.11.jar")).unwrap();
    std::fs::write(mods.join("hengst-0.3.0+1.21.11.jar"), b"PK the user's own").unwrap();
    // The earlier jar is not bench's any more: it stays, and the new one is not written.
    let r = copy_mod_jar(&paths, &b.id, &jar(dir.path(), "hengst-0.4.0+1.21.11.jar"));
    assert!(r.is_err(), "{r:?}");
    assert_eq!(
        std::fs::read(mods.join("hengst-0.3.0+1.21.11.jar")).unwrap(),
        b"PK the user's own"
    );
    assert!(!mods.join("hengst-0.4.0+1.21.11.jar").exists());
}

#[tokio::test]
async fn bench_without_manifest_entry_asks_for_mod_jar() {
    let (_dir, paths) = data();
    let server = MockServer::start().await;
    let empty = Manifest::from_json(r#"{"schema":1,"modVersion":"0.1.0","entries":[]}"#).unwrap();
    let err = shipped_jar_entry(&empty, "1.21.11", LoaderKind::Fabric).unwrap_err();
    assert!(err.to_string().contains("--mod-jar"), "{err}");
    let b = find_or_create(&paths, "1.21.11", LoaderKind::Fabric, ProfileId::Vanilla, 1).unwrap();
    let err = shipped(&paths, &b.id, &empty, &server).await.unwrap_err();
    assert!(err.to_string().contains("--mod-jar"), "{err}");
    assert!(server.received_requests().await.unwrap().is_empty());
    assert!(!b.dir.join("mods").exists());
}

/// A starter that starts no process: it reports pid 4242 and writes the next scripted result
/// (`None`: no result file), or cancels the series on call `cancel_at`.
struct Scripted {
    results: std::sync::Mutex<std::collections::VecDeque<Option<Value>>>,
    cancel_at: Option<usize>,
    calls: std::sync::atomic::AtomicUsize,
}

impl Scripted {
    fn new(results: Vec<Option<Value>>, cancel_at: Option<usize>) -> Scripted {
        Scripted {
            results: std::sync::Mutex::new(results.into()),
            cancel_at,
            calls: Default::default(),
        }
    }
}

impl Starter for Scripted {
    fn run<'a>(
        &'a self,
        p: &'a Prepared,
        _limit: Duration,
        cancel: &'a CancelFlag,
        started: &'a (dyn Fn(u32) + Send + Sync),
    ) -> StartFuture<'a> {
        Box::pin(async move {
            let n = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            started(4242);
            if self.cancel_at == Some(n) {
                cancel.cancel();
                return Ok(Some(1));
            }
            if let Some(v) = self.results.lock().unwrap().pop_front().flatten() {
                std::fs::write(p.game_dir.join(BENCH_DIR).join(RESULT_FILE), bytes(&v)).unwrap();
            }
            Ok(Some(0))
        })
    }
}

/// The scripted game is always in front.
struct Front;

impl ForegroundProbe for Front {
    fn owner_pid(&self) -> Option<u32> {
        Some(4242)
    }
}

/// Benchmark instances for Vanilla and Max FPS with a start prepared into each.
fn slots(paths: &Paths) -> Vec<Slot> {
    [ProfileId::Vanilla, ProfileId::MaxFps]
        .into_iter()
        .map(|profile| {
            let i = find_or_create(paths, "1.21.11", LoaderKind::Fabric, profile, 1).unwrap();
            Slot {
                profile,
                instance: i.id.clone(),
                prepared: prepared(&i.dir),
            }
        })
        .collect()
}

type Events = std::sync::Mutex<Vec<String>>;

/// Each event as one line, the outcome as "counted", "invalid <problems>" or "failed <why>".
fn record_event(seen: &Events) -> impl Fn(SeriesEvent) + Sync + '_ {
    move |e| {
        let line = match e {
            SeriesEvent::RunStarted {
                index,
                total,
                profile,
                first,
                ..
            } => format!("start {index}/{total} {} first={first}", profile.slug()),
            SeriesEvent::RunEnded { index, outcome, .. } => match outcome {
                Ok(r) if r.counted() => format!("end {index} counted"),
                Ok(r) if r.first_run => format!("end {index} first"),
                Ok(r) => format!("end {index} invalid {}", r.problems.join(",")),
                Err(e) => format!("end {index} failed {e}"),
            },
        };
        seen.lock().unwrap().push(line);
    }
}

fn first_run() -> Option<Value> {
    let mut v = good();
    v["firstRun"] = json!(true);
    Some(v)
}

#[tokio::test]
async fn run_series_is_shared_by_cli_and_app() {
    let (_dir, paths) = data();
    let slots = slots(&paths);
    let mut unfocused = good();
    unfocused["valid"] = json!(false);
    unfocused["problems"] = json!(["unfocused"]);
    // Two first runs, then two rounds of Vanilla and Max FPS; the 4th is invalid, the 5th wrote
    // nothing.
    let starter = Scripted::new(
        vec![
            first_run(),
            first_run(),
            Some(good()),
            Some(unfocused),
            None,
            Some(good()),
        ],
        None,
    );
    let seen = Events::default();
    let series = run_series(
        &paths,
        &slots,
        &[Hud::Off],
        2,
        &Front,
        &starter,
        &record_event(&seen),
        &CancelFlag::new(),
    )
    .await
    .unwrap();
    let seen = seen.into_inner().unwrap();
    assert_eq!(
        seen[..4],
        [
            "start 1/6 vanilla first=true",
            "end 1 first",
            "start 2/6 max-fps first=true",
            "end 2 first",
        ]
    );
    assert_eq!(seen[5], "end 3 counted");
    assert_eq!(seen[7], "end 4 invalid unfocused");
    assert!(
        seen[9].starts_with("end 5 failed ") && seen[9].contains("no result file"),
        "{}",
        seen[9]
    );
    assert_eq!(seen.len(), 12);
    // The failed run brings no figures; the invalid one counts as invalid.
    assert_eq!(series.results.len(), 5);
    let summaries = series.summaries();
    assert_eq!(
        (
            summaries[0].counted,
            summaries[1].counted,
            summaries[1].invalid
        ),
        (1, 1, 1)
    );
    // One text for the command line and the app: table, added frame times, environment.
    let expected = format!(
        "{}\nCPU: Test CPU, RAM: 16384 MB, renderer: Test GPU, Java 21.0.5, GC: G1 Young \
         Generation, G1 Old Generation, max memory 4096 MB\n",
        table(&summarize(&series.cases, &series.results))
    );
    assert_eq!(series.summary_text("Test CPU", Some(16384)), expected);
    let env = series.environment("Test CPU", None).unwrap();
    assert!(env.line().contains("RAM: unknown MB"), "{}", env.line());
}

#[tokio::test]
async fn run_series_stops_when_cancelled() {
    let (_dir, paths) = data();
    let slots = slots(&paths);
    let starter = Scripted::new(vec![first_run(), first_run(), Some(good())], Some(2));
    let seen = Events::default();
    let cancel = CancelFlag::new();
    let r = run_series(
        &paths,
        &slots,
        &[Hud::Off],
        1,
        &Front,
        &starter,
        &record_event(&seen),
        &cancel,
    )
    .await;
    assert!(matches!(r, Err(Error::Cancelled)), "{r:?}");
    // The cancelled run reports nothing and no further run starts.
    assert_eq!(
        seen.into_inner().unwrap(),
        [
            "start 1/4 vanilla first=true",
            "end 1 first",
            "start 2/4 max-fps first=true",
            "end 2 first",
            "start 3/4 vanilla first=false",
        ]
    );
    // Cancelled before it starts: nothing runs.
    let starter = Scripted::new(vec![], None);
    let r = run_series(
        &paths,
        &slots,
        &[Hud::Off],
        1,
        &Front,
        &starter,
        &|_| {},
        &cancel,
    )
    .await;
    assert!(matches!(r, Err(Error::Cancelled)), "{r:?}");
    assert_eq!(starter.calls.load(std::sync::atomic::Ordering::SeqCst), 0);
}
