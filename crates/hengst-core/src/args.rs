use crate::assets::AssetsLayout;
use crate::rules::{rules_allow, Env};
use crate::secret::Secret;
use crate::version::{ArgValue, Argument, VersionJson};
use crate::{Error, Result};
use md5::{Digest, Md5};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountKind {
    Microsoft,
    Offline,
}

#[derive(Clone, Debug)]
pub struct Account {
    name: String,
    uuid: String,
    access_token: Secret,
    kind: AccountKind,
    xuid: String,
}

impl Account {
    /// Offline account for local development. UUID matches Java's
    /// `UUID.nameUUIDFromBytes("OfflinePlayer:" + name)` like vanilla servers use.
    pub fn offline(name: &str) -> Self {
        let mut d: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}").as_bytes()).into();
        d[6] = (d[6] & 0x0f) | 0x30;
        d[8] = (d[8] & 0x3f) | 0x80;
        Self {
            name: name.to_string(),
            uuid: hex::encode(d),
            access_token: Secret::new("0"),
            kind: AccountKind::Offline,
            xuid: "0".into(),
        }
    }

    /// Crate-private: Microsoft accounts are built only from a login session or
    /// from the saved store, never by callers of the public API.
    pub(crate) fn microsoft(
        name: String,
        uuid: String,
        access_token: Secret,
        xuid: String,
    ) -> Self {
        Self {
            name,
            uuid,
            access_token,
            kind: AccountKind::Microsoft,
            xuid,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn uuid(&self) -> &str {
        &self.uuid
    }

    pub(crate) fn access_token(&self) -> &Secret {
        &self.access_token
    }

    pub fn kind(&self) -> AccountKind {
        self.kind
    }

    #[cfg(test)]
    pub(crate) fn xuid(&self) -> &str {
        &self.xuid
    }

    pub fn user_type(&self) -> &'static str {
        match self.kind {
            AccountKind::Microsoft => "msa",
            AccountKind::Offline => "legacy",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct LaunchContext {
    pub account: Account,
    pub game_dir: PathBuf,
    pub natives_dir: PathBuf,
    pub libraries_dir: PathBuf,
    /// Libraries first, client jar last.
    pub classpath: Vec<PathBuf>,
    pub assets: AssetsLayout,
    pub log_config: Option<PathBuf>,
    pub env: Env,
    pub memory_mb: u32,
    /// Fixed flags of the launcher (`perf::jvm`), after `-Xmx`/`-Xms` and before the version's
    /// own JVM arguments.
    pub jvm_flags: Vec<String>,
}

const WINDOWS_HEAPDUMP: &str =
    "-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump";
pub(crate) const LEGACY_JVM: &[&str] = &[
    "-Djava.library.path=${natives_directory}",
    "-cp",
    "${classpath}",
];

/// Everything after the java executable: JVM args, main class, game args. A `${key}` placeholder
/// the launcher does not know, in an argument that applies, is `Error::UnknownPlaceholder`.
pub(crate) fn build_args(v: &VersionJson, ctx: &LaunchContext) -> Result<Vec<String>> {
    let vars = variables(v, ctx);
    let mut out = vec![
        format!("-Xmx{}M", ctx.memory_mb),
        format!("-Xms{}M", ctx.memory_mb.min(512)),
    ];
    out.extend(ctx.jvm_flags.iter().cloned());
    out.extend(version_jvm_args(v, &ctx.env));
    let log_arg = v
        .logging
        .as_ref()
        .and_then(|l| l.client.as_ref())
        .map(|c| &c.argument);
    if let (Some(path), Some(arg)) = (&ctx.log_config, log_arg) {
        out.push(arg.replace("${path}", &path.to_string_lossy()));
    }
    out.push(v.main_class.clone());
    match (&v.arguments, &v.minecraft_arguments) {
        (Some(a), _) if !a.game.is_empty() => out.extend(expand(&a.game, &ctx.env)),
        (_, Some(legacy)) => out.extend(legacy.split_whitespace().map(String::from)),
        _ => {}
    }
    out.into_iter()
        .map(|s| {
            substitute(&s, &vars).map_err(|key| Error::UnknownPlaceholder {
                version: v.id.clone(),
                key,
            })
        })
        .collect()
}

/// The JVM arguments the version itself puts on the command line (before substitution): its
/// `arguments.jvm` that apply on `env`, or for old versions the defaults the launcher adds.
pub(crate) fn version_jvm_args(v: &VersionJson, env: &Env) -> Vec<String> {
    match v.arguments.as_ref().filter(|a| !a.jvm.is_empty()) {
        Some(a) => expand(&a.jvm, env),
        None => {
            let mut out = Vec::new();
            if env.os_name == "windows" {
                out.push(WINDOWS_HEAPDUMP.to_string());
            }
            out.extend(LEGACY_JVM.iter().map(|s| s.to_string()));
            out
        }
    }
}

fn expand(args: &[Argument], env: &Env) -> Vec<String> {
    let mut out = Vec::new();
    for arg in args {
        match arg {
            Argument::Plain(s) => out.push(s.clone()),
            Argument::Conditional { rules, value } if rules_allow(rules, env) => match value {
                ArgValue::One(s) => out.push(s.clone()),
                ArgValue::Many(list) => out.extend(list.iter().cloned()),
            },
            Argument::Conditional { .. } => {}
        }
    }
    out
}

fn variables(v: &VersionJson, ctx: &LaunchContext) -> HashMap<&'static str, String> {
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let sep = ctx.env.classpath_separator();
    let classpath = ctx
        .classpath
        .iter()
        .map(|p| s(p))
        .collect::<Vec<_>>()
        .join(sep);
    let a = &ctx.account;
    HashMap::from([
        ("auth_player_name", a.name.clone()),
        ("auth_uuid", a.uuid.clone()),
        ("auth_access_token", a.access_token().expose().to_string()),
        (
            "auth_session",
            format!("token:{}:{}", a.access_token().expose(), a.uuid),
        ),
        ("auth_xuid", a.xuid.clone()),
        ("clientid", "0".to_string()),
        ("user_type", a.user_type().to_string()),
        ("user_properties", "{}".to_string()),
        ("version_name", v.id.clone()),
        (
            "version_type",
            v.kind.clone().unwrap_or_else(|| "release".into()),
        ),
        ("game_directory", s(&ctx.game_dir)),
        ("assets_root", s(&ctx.assets.assets_root)),
        ("game_assets", s(&ctx.assets.game_assets)),
        ("assets_index_name", ctx.assets.index_id.clone()),
        ("natives_directory", s(&ctx.natives_dir)),
        ("library_directory", s(&ctx.libraries_dir)),
        ("classpath", classpath),
        ("classpath_separator", sep.to_string()),
        ("launcher_name", "hengst-client".to_string()),
        ("launcher_version", env!("CARGO_PKG_VERSION").to_string()),
        ("resolution_width", "854".to_string()),
        ("resolution_height", "480".to_string()),
    ])
}

/// Replaces every `${key}` with its value in one pass (values are not expanded again). An unknown
/// key is returned as the error, shortened to a printable excerpt; a `${` without a closing brace
/// stays as it is.
pub(crate) fn substitute(
    s: &str,
    vars: &HashMap<&str, String>,
) -> std::result::Result<String, String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find('}') {
            Some(end) => {
                let key = &after[..end];
                match vars.get(key) {
                    Some(value) => out.push_str(value),
                    None => {
                        let mut shown: String = key
                            .chars()
                            .take(40)
                            .map(|c| if c.is_control() { '?' } else { c })
                            .collect();
                        if key.chars().count() > 40 {
                            shown.push_str("...");
                        }
                        return Err(shown);
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn account_debug_hides_token() {
        let a = Account::microsoft(
            "Steve".into(),
            "a".repeat(32),
            Secret::new("tok-123"),
            "1".into(),
        );
        assert!(!format!("{a:?}").contains("tok-123"));
    }

    fn ctx() -> LaunchContext {
        LaunchContext {
            account: Account::offline("Dev"),
            game_dir: PathBuf::from("C:/g"),
            natives_dir: PathBuf::from("C:/g/.natives/v"),
            libraries_dir: PathBuf::from("C:/h/libraries"),
            classpath: vec![PathBuf::from("C:/a.jar"), PathBuf::from("C:/client.jar")],
            assets: AssetsLayout {
                index_id: "29".into(),
                assets_root: PathBuf::from("C:/h/assets"),
                game_assets: PathBuf::from("C:/h/assets"),
            },
            log_config: Some(PathBuf::from("C:/h/assets/log_configs/client.xml")),
            env: Env::windows_x64(),
            memory_mb: 2048,
            jvm_flags: Vec::new(),
        }
    }

    #[test]
    fn offline_uuid_is_version_3_and_stable() {
        let a = Account::offline("Dev");
        assert_eq!(a.uuid().len(), 32);
        assert_eq!(&a.uuid()[12..13], "3");
        assert!(matches!(&a.uuid()[16..17], "8" | "9" | "a" | "b"));
        assert_eq!(a.uuid(), Account::offline("Dev").uuid());
        assert_ne!(a.uuid(), Account::offline("Other").uuid());
    }

    #[test]
    fn offline_uuid_matches_java_name_uuid_vector() {
        assert_eq!(
            Account::offline("Notch").uuid(),
            "b50ad385829d3141a2167e7d7539ba7f"
        );
        assert_eq!(
            Account::offline("Dev").uuid(),
            "380df991f603344ca090369bad2a924a"
        );
    }

    #[test]
    fn user_type_follows_account_kind() {
        let ms = Account::microsoft(
            "Steve".into(),
            "a".repeat(32),
            Secret::new("tok"),
            "123".into(),
        );
        assert_eq!(ms.kind(), AccountKind::Microsoft);
        assert_eq!(ms.user_type(), "msa");
        assert_eq!(Account::offline("Dev").user_type(), "legacy");
    }

    #[test]
    fn microsoft_account_fills_user_type_and_xuid_args() {
        let v: VersionJson = serde_json::from_value(json!({
            "id": "1.21.11", "type": "release", "mainClass": "net.minecraft.client.main.Main",
            "arguments": {
                "game": ["--userType", "${user_type}", "--xuid", "${auth_xuid}",
                    "--accessToken", "${auth_access_token}", "--session", "${auth_session}"],
                "jvm": ["-cp", "${classpath}"]
            }
        }))
        .unwrap();
        let mut c = ctx();
        c.account = Account::microsoft(
            "Steve".into(),
            "a".repeat(32),
            Secret::new("tok"),
            "123".into(),
        );
        let args = build_args(&v, &c).unwrap();
        let main = args
            .iter()
            .position(|a| a == "net.minecraft.client.main.Main")
            .unwrap();
        let session = format!("token:tok:{}", "a".repeat(32));
        assert_eq!(
            &args[main + 1..],
            &[
                "--userType",
                "msa",
                "--xuid",
                "123",
                "--accessToken",
                "tok",
                "--session",
                session.as_str()
            ]
        );
    }

    #[test]
    fn substitute_refuses_unknown_placeholders() {
        let vars = HashMap::from([("a", "1".to_string()), ("b", "${a}".to_string())]);
        assert_eq!(substitute("x${a}y${b}z${", &vars).unwrap(), "x1y${a}z${");
        assert_eq!(substitute("x${a}y${c}", &vars).unwrap_err(), "c");
    }

    #[test]
    fn unknown_placeholder_in_an_applying_argument_is_an_error() {
        let v: VersionJson = serde_json::from_value(json!({
            "id": "1.20.1-forge-47.4.28", "mainClass": "m",
            "arguments": {
                "game": [{"rules": [{"action": "allow", "features": {"is_demo_user": true}}], "value": "${not_applying}"}],
                "jvm": ["-DlibraryDirectory=${library_directory}", "-Dx=${launcher_secret}"]
            }
        }))
        .unwrap();
        let err = build_args(&v, &ctx()).unwrap_err();
        assert_eq!(
            err.to_string(),
            "1.20.1-forge-47.4.28 uses the launch argument placeholder ${launcher_secret}, which the launcher does not know"
        );
    }

    /// The JVM arguments of the real Forge 1.20.1 (47.4.28) version.json.
    #[test]
    fn forge_jvm_placeholders_are_substituted() {
        let v: VersionJson = serde_json::from_value(json!({
            "id": "1.20.1-forge-47.4.28", "mainClass": "cpw.mods.bootstraplauncher.BootstrapLauncher",
            "arguments": {
                "game": ["--launchTarget", "forgeclient"],
                "jvm": [
                    "-Djava.net.preferIPv6Addresses=system",
                    "-DignoreList=bootstraplauncher,securejarhandler,asm-commons,asm-util,asm-analysis,asm-tree,asm,JarJarFileSystems,client-extra,fmlcore,javafmllanguage,lowcodelanguage,mclanguage,forge-,${version_name}.jar",
                    "-DmergeModules=jna-5.10.0.jar,jna-platform-5.10.0.jar",
                    "-DlibraryDirectory=${library_directory}",
                    "-p", "${library_directory}/cpw/mods/bootstraplauncher/1.1.2/bootstraplauncher-1.1.2.jar${classpath_separator}${library_directory}/cpw/mods/securejarhandler/2.1.10/securejarhandler-2.1.10.jar",
                    "--add-modules", "ALL-MODULE-PATH",
                    "--add-opens", "java.base/java.util.jar=cpw.mods.securejarhandler"
                ]
            }
        }))
        .unwrap();
        let args = build_args(&v, &ctx()).unwrap();
        assert!(args.contains(&"-DlibraryDirectory=C:/h/libraries".to_string()));
        assert!(args
            .iter()
            .any(|a| a.ends_with(",forge-,1.20.1-forge-47.4.28.jar")));
        let p = args.iter().position(|a| a == "-p").unwrap();
        assert_eq!(
            args[p + 1],
            "C:/h/libraries/cpw/mods/bootstraplauncher/1.1.2/bootstraplauncher-1.1.2.jar;C:/h/libraries/cpw/mods/securejarhandler/2.1.10/securejarhandler-2.1.10.jar"
        );
        assert!(!args.iter().any(|a| a.contains("${")));
    }

    #[test]
    fn modern_arguments() {
        let v: VersionJson = serde_json::from_value(json!({
            "id": "1.21.11", "type": "release", "mainClass": "net.minecraft.client.main.Main",
            "arguments": {
                "game": ["--username", "${auth_player_name}", "--assetIndex", "${assets_index_name}",
                    {"rules": [{"action": "allow", "features": {"is_quick_play_singleplayer": true}}], "value": ["--quickPlaySingleplayer", "${quickPlaySingleplayer}"]}],
                "jvm": [
                    {"rules": [{"action": "allow", "os": {"name": "windows"}}], "value": "-XX:HeapDumpPath=dump"},
                    {"rules": [{"action": "allow", "os": {"arch": "x86"}}], "value": "-Xss1M"},
                    "-Djava.library.path=${natives_directory}", "-cp", "${classpath}"]
            },
            "logging": {"client": {"argument": "-Dlog4j.configurationFile=${path}", "file": {"id": "client.xml", "sha1": "s", "size": 1, "url": "u"}}}
        })).unwrap();
        let args = build_args(&v, &ctx()).unwrap();
        let cp = args.iter().position(|a| a == "-cp").unwrap();
        assert_eq!(args[cp + 1], "C:/a.jar;C:/client.jar");
        assert!(args.contains(&"-Xmx2048M".to_string()));
        assert!(args.contains(&"-XX:HeapDumpPath=dump".to_string()));
        assert!(!args.contains(&"-Xss1M".to_string()));
        assert!(args.contains(&"-Djava.library.path=C:/g/.natives/v".to_string()));
        assert!(args
            .contains(&"-Dlog4j.configurationFile=C:/h/assets/log_configs/client.xml".to_string()));
        let main = args
            .iter()
            .position(|a| a == "net.minecraft.client.main.Main")
            .unwrap();
        assert!(main > cp);
        assert_eq!(
            &args[main + 1..],
            &["--username", "Dev", "--assetIndex", "29"]
        );
    }

    #[test]
    fn jvm_flags_come_after_memory_and_before_version_args() {
        let v: VersionJson = serde_json::from_value(json!({
            "id": "1.21.11", "mainClass": "net.minecraft.client.main.Main",
            "arguments": { "game": [], "jvm": ["-Dversion.own=1", "-cp", "${classpath}"] }
        }))
        .unwrap();
        let mut c = ctx();
        c.jvm_flags = vec!["-XX:+UseG1GC".into(), "-XX:MaxGCPauseMillis=50".into()];
        let args = build_args(&v, &c).unwrap();
        assert_eq!(
            &args[..5],
            [
                "-Xmx2048M",
                "-Xms512M",
                "-XX:+UseG1GC",
                "-XX:MaxGCPauseMillis=50",
                "-Dversion.own=1"
            ]
        );
        // Old versions without JVM arguments: the same place.
        let legacy: VersionJson = serde_json::from_value(json!({
            "id": "1.8.9", "mainClass": "net.minecraft.client.main.Main",
            "minecraftArguments": "--version ${version_name}"
        }))
        .unwrap();
        let args = build_args(&legacy, &c).unwrap();
        assert_eq!(args[2..4], ["-XX:+UseG1GC", "-XX:MaxGCPauseMillis=50"]);
        assert!(args[4].starts_with("-XX:HeapDumpPath="));
        // What the version brings, for the collector check, with only the arguments that apply.
        assert_eq!(
            version_jvm_args(&v, &c.env),
            ["-Dversion.own=1", "-cp", "${classpath}"]
        );
        assert_eq!(version_jvm_args(&legacy, &c.env)[0], WINDOWS_HEAPDUMP);
    }

    #[test]
    fn legacy_arguments_get_default_jvm_args() {
        let v: VersionJson = serde_json::from_value(json!({
            "id": "b1.7.3", "type": "old_beta", "mainClass": "net.minecraft.launchwrapper.Launch",
            "minecraftArguments": "${auth_player_name} ${auth_session} --gameDir ${game_directory} --assetsDir ${game_assets}"
        })).unwrap();
        let args = build_args(&v, &ctx()).unwrap();
        let a = Account::offline("Dev");
        assert!(args.contains(&"-Djava.library.path=C:/g/.natives/v".to_string()));
        assert!(args
            .iter()
            .any(|x| x.starts_with("-XX:HeapDumpPath=MojangTricksIntelDrivers")));
        let main = args
            .iter()
            .position(|x| x == "net.minecraft.launchwrapper.Launch")
            .unwrap();
        assert_eq!(
            &args[main + 1..],
            &[
                "Dev".to_string(),
                format!("token:0:{}", a.uuid()),
                "--gameDir".into(),
                "C:/g".into(),
                "--assetsDir".into(),
                "C:/h/assets".into()
            ]
        );
    }
}
