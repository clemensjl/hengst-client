use super::*;
use crate::instances::{create, NewInstance};
use std::path::Path;

fn causes(text: &str) -> Vec<Cause> {
    analyze_text(text).into_iter().map(|f| f.cause).collect()
}

fn first(text: &str) -> Finding {
    analyze_text(text).into_iter().next().expect("a finding")
}

// Rules, one excerpt in the shape the game, the loaders or the JVM write it.

#[test]
fn wrong_java_names_the_needed_and_running_version() {
    let log = "Exception in thread \"main\" java.lang.UnsupportedClassVersionError: net/minecraft/client/main/Main has been compiled by a more recent version of the Java Runtime (class file version 65.0), this version of the Java Runtime only recognizes class file versions up to 52.0\n\tat java.lang.ClassLoader.defineClass1(Native Method)";
    let f = first(log);
    assert_eq!(
        f.cause,
        Cause::WrongJava {
            needed: Some(21),
            running: Some(8)
        }
    );
    assert!(f.evidence.unwrap().contains("UnsupportedClassVersionError"));
    assert!(Cause::WrongJava {
        needed: Some(21),
        running: Some(8)
    }
    .hint()
    .contains("Java 21"));
}

#[test]
fn a_java_too_new_for_an_old_loader_is_wrong_java_too() {
    let log = "java.lang.IllegalArgumentException: Unsupported class file major version 61\n\tat org.objectweb.asm.ClassReader.<init>(ClassReader.java:189)";
    assert_eq!(
        causes(log),
        [Cause::WrongJava {
            needed: None,
            running: Some(17)
        }]
    );
}

#[test]
fn fabric_missing_dependency_names_the_mods() {
    let log = "[main/ERROR]: Incompatible mods found!\nnet.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible with the game or each other!\nA potential solution has been determined, this may resolve your problem:\n\t - Install fabric-api, any version.\n\t - Install cloth-config, version 15.0.127 or later.\nMore details:\n\t - Mod 'Mod Menu' (modmenu) 15.0.0 requires any version of fabric-api, which is missing!";
    let f = first(log);
    assert_eq!(
        f.cause,
        Cause::MissingDependency {
            mods: vec!["fabric-api".into(), "cloth-config".into()]
        }
    );
}

#[test]
fn forge_missing_mods_names_the_mods() {
    let log = "-- MOD loading issue --\nMissing or unsupported mandatory dependencies:\n\tMod ID: 'geckolib', Requested by: 'alexsmobs', Expected range: '[4.4.2,)', Actual version: '[MISSING]'\n\tMod ID: 'citadel', Requested by: 'alexsmobs', Expected range: '[2.6.0,)', Actual version: '[MISSING]'";
    assert_eq!(
        causes(log),
        [Cause::MissingDependency {
            mods: vec!["geckolib".into(), "citadel".into()]
        }]
    );
}

#[test]
fn old_forge_missing_mods_names_the_mod() {
    let log = "net.minecraftforge.fml.common.MissingModsException: Mod journeymap (JourneyMap) requires [forge@[14.23.5.2847,)]";
    assert_eq!(
        causes(log),
        [Cause::MissingDependency {
            mods: vec!["forge".into()]
        }]
    );
}

#[test]
fn fabric_incompatible_mods_are_named() {
    let log = "A potential solution has been determined:\n\t - Remove mod 'optifabric'.\nMore details:\n\t - Mod 'Sodium' (sodium) 0.5.11 is incompatible with any version of mod 'OptiFabric' (optifabric), but it is present!";
    assert_eq!(
        causes(log),
        [Cause::IncompatibleMods {
            mods: vec!["Sodium".into(), "OptiFabric".into()]
        }]
    );
}

#[test]
fn duplicate_mods_are_named() {
    let forge = "net.minecraftforge.fml.loading.DuplicateModsFoundException: Duplicate mods found\nFound duplicate mods:\n\tMod ID: 'jei' from mod files: jei-1.20.1-15.2.jar, jei-1.20.1-15.3.jar";
    assert_eq!(
        causes(forge),
        [Cause::DuplicateMod {
            mods: vec!["jei".into()]
        }]
    );
    let fabric =
        "net.fabricmc.loader.impl.FormattedException: Mod resolution failed\nDuplicate mods found!";
    assert_eq!(causes(fabric), [Cause::DuplicateMod { mods: vec![] }]);
}

#[test]
fn mixin_conflict_names_the_mod_or_the_config() {
    let log = "org.spongepowered.asm.mixin.transformer.throwables.MixinTransformerError: An unexpected critical error was encountered\nCaused by: org.spongepowered.asm.mixin.throwables.MixinApplyError: Mixin [lithium.mixins.json:ai.pathing.PathContextMixin] from phase [DEFAULT] in config [lithium.mixins.json] FAILED during APPLY";
    assert_eq!(
        causes(log),
        [Cause::MixinConflict {
            mods: vec!["lithium".into()]
        }]
    );
    let other = "org.spongepowered.asm.mixin.injection.throwables.InvalidInjectionException: Critical injection failure\nMixin apply for mod sodium failed sodium.mixins.json:core.MixinWindow from mod sodium";
    assert_eq!(
        causes(other),
        [Cause::MixinConflict {
            mods: vec!["sodium".into()]
        }]
    );
}

#[test]
fn out_of_memory() {
    assert_eq!(
        causes("java.lang.OutOfMemoryError: Java heap space\n\tat java.util.Arrays.copyOf"),
        [Cause::OutOfMemory]
    );
}

#[test]
fn graphics_driver() {
    for log in [
        "org.lwjgl.LWJGLException: Pixel format not accelerated",
        "[Render thread/ERROR]: GLFW error 65542: WGL: The driver does not appear to support OpenGL",
        "java.lang.IllegalStateException: GLFW error before init: [0x10007]Requested OpenGL version 3.2, got version 1.1",
    ] {
        assert_eq!(causes(log), [Cause::GraphicsDriver], "{log}");
    }
}

#[test]
fn jvm_crash_and_a_driver_in_the_problematic_frame() {
    let plain = "#\n# A fatal error has been detected by the Java Runtime Environment:\n#\n#  EXCEPTION_ACCESS_VIOLATION (0xc0000005) at pc=0x00007ff8, pid=4242, tid=17\n# Problematic frame:\n# C  [lwjgl.dll+0x1234]";
    assert_eq!(causes(plain), [Cause::JvmCrash]);
    let driver = "# A fatal error has been detected by the Java Runtime Environment:\n#  EXCEPTION_ACCESS_VIOLATION (0xc0000005)\n# Problematic frame:\n# C  [atio6axx.dll+0x1b0c3d]";
    assert_eq!(causes(driver), [Cause::GraphicsDriver]);
}

#[test]
fn unknown_crash_keeps_the_description_and_the_exception() {
    let report = "---- Minecraft Crash Report ----\n// Uh... Did I do that?\n\nTime: 2026-12-06 19:00:00\nDescription: Ticking entity\n\njava.lang.NullPointerException: Cannot invoke \"x.y()\" because \"z\" is null\n\tat a.b.c(d.java:1)";
    let f = first(report);
    assert_eq!(
        f.cause,
        Cause::Unknown {
            description: Some("Ticking entity".into())
        }
    );
    assert!(f
        .evidence
        .unwrap()
        .starts_with("java.lang.NullPointerException"));
    assert!(analyze_text("all fine\nStopping!").is_empty());
}

#[test]
fn findings_come_in_order_of_weight_once_per_cause() {
    let log = "java.lang.OutOfMemoryError: Java heap space\nMixin apply for mod sodium failed\nMod ID: 'geckolib', Requested by: 'x', Expected range: '[1,)', Actual version: '[MISSING]'\njava.lang.OutOfMemoryError: Metaspace";
    assert_eq!(
        causes(log),
        [
            Cause::MissingDependency {
                mods: vec!["geckolib".into()]
            },
            Cause::MixinConflict {
                mods: vec!["sodium".into()]
            },
            Cause::OutOfMemory,
        ]
    );
}

#[test]
fn mod_names_from_a_log_are_cleaned_and_bounded() {
    let mut log = String::from("Missing or unsupported mandatory dependencies:\n");
    log.push_str(
        "\tMod ID: 'evil\u{1b}[31m\u{202e}name', Requested by: 'x', Expected range: '[1,)'\n",
    );
    log.push_str(&format!(
        "\tMod ID: '{}', Requested by: 'x'\n",
        "a".repeat(500)
    ));
    for i in 0..40 {
        log.push_str(&format!("\tMod ID: 'm{i}', Requested by: 'x'\n"));
    }
    let Cause::MissingDependency { mods } = first(&log).cause else {
        panic!("not a missing dependency");
    };
    assert!(mods.len() <= 10, "{}", mods.len());
    for m in &mods {
        assert!(m.chars().count() <= 64, "{m}");
        assert!(
            !m.chars().any(|c| c.is_control() || c == '\u{202e}'),
            "{m:?}"
        );
    }
}

// Redaction of everything shown

#[test]
fn evidence_is_redacted_for_tokens_sessions_jwts_and_user_paths() {
    let token =
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV";
    let line = format!(
        "java.lang.OutOfMemoryError at C:\\Users\\Clemens Jele\\AppData\\Roaming\\x --accessToken {token} --session token:abcdef0123456789:uuid /home/bob/x C:/Users/alice/y"
    );
    let shown = first(&line).evidence.unwrap();
    for leak in ["eyJhbGci", "Clemens", "abcdef0123456789", "bob", "alice"] {
        assert!(!shown.contains(leak), "{leak} leaked: {shown}");
    }
    assert!(shown.contains("<redacted>"), "{shown}");
    // A known secret of the caller, also when it is no JWT.
    let plain = sanitize(
        "OutOfMemoryError with s3cr3t-token-value here",
        &["s3cr3t-token-value"],
    );
    assert!(!plain.contains("s3cr3t"), "{plain}");
}

#[test]
fn evidence_is_cut_and_has_no_control_characters() {
    let line = format!(
        "java.lang.OutOfMemoryError: \u{1b}]0;title\u{7} {}",
        "x".repeat(5000)
    );
    let shown = first(&line).evidence.unwrap();
    assert!(shown.chars().count() <= 300, "{}", shown.chars().count());
    assert!(!shown.chars().any(char::is_control), "{shown:?}");
}

/// The shared filter of `crate::text`: invisible characters (zero width, separators, BOM) go too,
/// in the evidence, the description and mod names.
#[test]
fn invisible_characters_are_removed_like_in_other_foreign_text() {
    let shown = first("java.lang.OutOfMemoryError: Ja\u{200B}va\u{2028} he\u{FEFF}ap\u{2060}")
        .evidence
        .unwrap();
    assert_eq!(shown, "java.lang.OutOfMemoryError: Java heap");
    let findings = analyze_text(
        "---- Minecraft Crash Report ----\nDescription: Ticking\u{200D} entity\u{2029}",
    );
    assert_eq!(
        findings[0].cause,
        Cause::Unknown {
            description: Some("Ticking entity".into())
        }
    );
}

// Files of an instance

fn instance() -> (tempfile::TempDir, Paths, String, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path());
    let inst = create(
        &paths,
        &NewInstance {
            name: "World".into(),
            game: "1.21.11".into(),
            loader: None,
        },
        1,
    )
    .unwrap();
    (dir, paths, inst.id, inst.dir)
}

fn put(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn age(path: &Path, secs_ago: u64) {
    let t = std::time::SystemTime::now() - std::time::Duration::from_secs(secs_ago);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(t)
        .unwrap();
}

#[test]
fn an_instance_without_logs_has_no_findings() {
    let (_d, paths, id, _) = instance();
    let report = analyze(&paths, &id, &[]).unwrap();
    assert!(report.sources.is_empty());
    assert!(report.findings.is_empty());
}

#[test]
fn the_newest_crash_report_wins_and_sources_are_named_by_file_name_only() {
    let (_d, paths, id, dir) = instance();
    put(
        &dir,
        "crash-reports/crash-2026-01-01_10.00.00-client.txt",
        "java.lang.OutOfMemoryError: old",
    );
    age(
        &dir.join("crash-reports/crash-2026-01-01_10.00.00-client.txt"),
        3600,
    );
    put(
        &dir,
        "crash-reports/crash-2026-12-06_19.00.00-client.txt",
        "Pixel format not accelerated",
    );
    put(
        &dir,
        "crash-reports/notes.txt",
        "java.lang.OutOfMemoryError",
    );
    let report = analyze(&paths, &id, &[]).unwrap();
    assert_eq!(
        report
            .findings
            .iter()
            .map(|f| f.cause.clone())
            .collect::<Vec<_>>(),
        [Cause::GraphicsDriver]
    );
    assert_eq!(report.sources.len(), 1);
    assert_eq!(report.sources[0].kind, SourceKind::CrashReport);
    assert_eq!(
        report.sources[0].name,
        "crash-2026-12-06_19.00.00-client.txt"
    );
}

#[test]
fn log_report_and_jvm_file_are_read_together() {
    let (_d, paths, id, dir) = instance();
    put(
        &dir,
        "logs/latest.log",
        "[main/INFO]: x\nMixin apply for mod sodium failed\n",
    );
    put(&dir, "hs_err_pid4242.log", "# A fatal error has been detected by the Java Runtime Environment:\n#  EXCEPTION_ACCESS_VIOLATION");
    let report = analyze(&paths, &id, &[]).unwrap();
    let kinds: Vec<SourceKind> = report.sources.iter().map(|s| s.kind).collect();
    assert!(kinds.contains(&SourceKind::GameLog));
    assert!(kinds.contains(&SourceKind::JvmCrash));
    let found: Vec<Cause> = report.findings.into_iter().map(|f| f.cause).collect();
    assert_eq!(
        found,
        [
            Cause::MixinConflict {
                mods: vec!["sodium".into()]
            },
            Cause::JvmCrash
        ]
    );
}

#[test]
fn a_large_log_is_read_from_its_end_only() {
    let (_d, paths, id, dir) = instance();
    let mut log = String::from("java.lang.OutOfMemoryError: at the very start\n");
    log.push_str(&"[main/INFO]: filler line of the log\n".repeat(200_000));
    log.push_str("Pixel format not accelerated\n");
    assert!(log.len() > 5 * 1024 * 1024);
    put(&dir, "logs/latest.log", &log);
    let found: Vec<Cause> = analyze(&paths, &id, &[])
        .unwrap()
        .findings
        .into_iter()
        .map(|f| f.cause)
        .collect();
    assert_eq!(found, [Cause::GraphicsDriver], "the start was read");
}

#[test]
fn the_callers_secrets_are_redacted_in_file_evidence() {
    let (_d, paths, id, dir) = instance();
    put(
        &dir,
        "logs/latest.log",
        "java.lang.OutOfMemoryError while using plain-secret-123456\n",
    );
    let report = analyze(&paths, &id, &["plain-secret-123456"]).unwrap();
    let shown = report.findings[0].evidence.clone().unwrap();
    assert!(!shown.contains("plain-secret"), "{shown}");
}

#[cfg(windows)]
#[test]
fn links_are_not_read() {
    let (d, paths, id, dir) = instance();
    let outside = d.path().join("outside");
    put(&outside, "crash-x.txt", "java.lang.OutOfMemoryError");
    put(&outside, "latest.log", "java.lang.OutOfMemoryError");
    let out = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(dir.join("crash-reports"))
        .arg(&outside)
        .output()
        .unwrap();
    assert!(out.status.success());
    let out = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(dir.join("logs"))
        .arg(&outside)
        .output()
        .unwrap();
    assert!(out.status.success());
    let report = analyze(&paths, &id, &[]).unwrap();
    assert!(report.sources.is_empty(), "{:?}", report.sources);
}

#[test]
fn mod_names_are_redacted_too() {
    let (_d, paths, id, dir) = instance();
    put(
        &dir,
        "logs/latest.log",
        "\tMod ID: 'plainsecret123', Requested by: 'x', Expected range: '[1,)'\n",
    );
    let report = analyze(&paths, &id, &["plainsecret123"]).unwrap();
    let Cause::MissingDependency { mods } = &report.findings[0].cause else {
        panic!("{:?}", report.findings);
    };
    assert!(!mods.iter().any(|m| m.contains("plainsecret")), "{mods:?}");
    assert!(!mods[0].is_empty());
}

#[test]
fn the_data_folder_and_the_account_name_are_redacted_outside_users() {
    let hide = Hide {
        secrets: &[],
        data_root: Some(Path::new("D:\\Games\\Hengst Data")),
        account: Some("alice"),
    };
    let shown = sanitize_with(
        "java.lang.OutOfMemoryError in D:\\Games\\Hengst Data\\instances\\x\\mods and d:/games/hengst data/tmp and E:\\Backup\\alice\\saves and E:/alice/x",
        &hide,
    );
    assert!(!shown.to_lowercase().contains("hengst data"), "{shown}");
    assert!(!shown.contains("alice"), "{shown}");
    assert!(shown.contains("<data>"), "{shown}");
    assert!(shown.contains("instances"), "{shown}");
    // The name as a word of the text, not a path part, stays.
    let word = sanitize_with("OutOfMemoryError: alice in wonderland", &hide);
    assert!(word.contains("alice in"), "{word}");

    // In an analysis the instance's own data folder is the one hidden.
    let (_d, paths, id, dir) = instance();
    let root = paths.root().display().to_string();
    put(
        &dir,
        "logs/latest.log",
        &format!("java.lang.OutOfMemoryError at {root}\\instances\\{id}\\mods\\a.jar\n"),
    );
    let shown = analyze(&paths, &id, &[]).unwrap().findings[0]
        .evidence
        .clone()
        .unwrap();
    assert!(!shown.contains(&root), "{shown}");
    assert!(shown.contains("<data>"), "{shown}");
}

#[test]
fn the_newest_report_wins_among_more_than_the_listed_limit() {
    let (_d, paths, id, dir) = instance();
    std::fs::create_dir_all(dir.join("crash-reports")).unwrap();
    for i in 0..MAX_LISTED + 5 {
        put(
            &dir,
            &format!("crash-reports/crash-2026-01-01_00.{:04}-client.txt", i),
            "all fine",
        );
    }
    put(
        &dir,
        &format!(
            "crash-reports/crash-2026-01-01_00.{:04}-client.txt",
            MAX_LISTED + 5
        ),
        "Pixel format not accelerated",
    );
    let report = analyze(&paths, &id, &[]).unwrap();
    assert_eq!(
        report.sources[0].name,
        format!("crash-2026-01-01_00.{:04}-client.txt", MAX_LISTED + 5)
    );
    assert_eq!(report.findings[0].cause, Cause::GraphicsDriver);
}

#[test]
fn source_names_are_printable_and_short() {
    let (_d, paths, id, dir) = instance();
    put(
        &dir,
        "crash-reports/crash-old-client.txt",
        "java.lang.OutOfMemoryError",
    );
    age(&dir.join("crash-reports/crash-old-client.txt"), 3600);
    // Newer, but with names no view should show as they are.
    put(
        &dir,
        "crash-reports/crash-\u{202e}txt.exe-client.txt",
        "Pixel format not accelerated",
    );
    put(
        &dir,
        &format!("crash-reports/crash-{}.txt", "a".repeat(200)),
        "Pixel format not accelerated",
    );
    let report = analyze(&paths, &id, &[]).unwrap();
    assert_eq!(report.sources[0].name, "crash-old-client.txt");
    for s in &report.sources {
        assert!(s.name.chars().count() <= 128, "{}", s.name);
        assert!(!s.name.chars().any(|c| c.is_control() || c == '\u{202e}'));
    }
}

#[test]
fn an_unknown_instance_is_refused() {
    let (_d, paths, _, _) = instance();
    assert!(analyze(&paths, "nothing", &[]).is_err());
    assert!(analyze(&paths, "../x", &[]).is_err());
}
