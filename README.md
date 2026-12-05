# Hengst Client

An open-source Minecraft: Java Edition launcher focused on a clean interface and maximum FPS on every game version, with mods and modpacks from Modrinth and CurseForge.

**Status:** pre-alpha. The CLI has Microsoft sign-in (`hengst login`), multiple accounts, vanilla launching and mod loader launching (Fabric, Quilt, Legacy Fabric, Forge, NeoForge) implemented; sign-in is not usable until Mojang approves the app id (see below). A desktop app (version 0.3.0) has instances, the start page, the live log, settings, mod and modpack management and performance profiles (see Desktop app and Performance below); the roadmap is in [docs/PLAN.md](docs/PLAN.md) (German). Windows x64 only.

Microsoft sign-in is implemented, tested against mocked service responses; no real sign-in has been verified yet. It becomes usable once Mojang approves the launcher's Azure app id; until then the Minecraft services answer with HTTP 403 and the CLI reports that the app is not approved. In the meantime, set `HENGST_MS_CLIENT_ID` to your own approved app id.

## Install

    cargo install --git https://github.com/clemensjl/hengst-client hengst-cli --locked
    hengst versions

Requires Rust 1.89 or newer. No prebuilt binaries yet.

## Build

Windows x64 only. The CLI requires Rust 1.89 or newer.

    cargo build --release -p hengst-cli
    target/release/hengst versions
    target/release/hengst launch 1.21.11 --offline Dev --dry-run
    target/release/hengst loaders fabric 1.21.11
    target/release/hengst launch 1.21.11 --loader fabric --offline Dev --dry-run
    target/release/hengst launch 1.20.1 --loader forge --offline Dev --dry-run

A plain `cargo build --release` of the whole workspace fails on purpose: it includes the desktop app, whose release build needs the `custom-protocol` feature that `tauri build` turns on.

### Desktop app

The desktop app in `apps/desktop` needs Rust 1.90 or newer with the MSVC toolchain (Visual Studio Build Tools with the C++ workload), Node.js 22.12 or newer and pnpm (the version is pinned in the `packageManager` field of `apps/desktop/package.json`), and the WebView2 runtime, which Windows 11 ships.

    pnpm -C apps/desktop install
    pnpm -C apps/desktop tauri build

This builds the front end and then `target/release/hengst-desktop.exe` (or the same name below your `target-dir` if a cargo config moves it). No installer is produced yet. Start the exe directly; it keeps its data in `%APPDATA%\HengstClient`, like the CLI.

What the app does today, Windows x64 only:

- **Accounts:** Microsoft sign-in in the browser or with a code, several accounts, switching and signing out. Like the CLI it waits for Mojang's approval of the app id (see Status); until then sign-in ends with an explanation.
- **Instances:** create one for a game version with or without a mod loader (Fabric, Quilt, Legacy Fabric, Forge, NeoForge), list them, delete one (its folder goes to the Recycle Bin).
- **Start page:** Play with the progress of the preparation, Cancel, Stop and Force stop, a notice when the game closed unexpectedly. While a game runs the app sits in the notification area; closing the window hides it there, and quitting asks first. Play, Stop, hiding on close and the run lock were checked in a development build with real games (Vanilla 1.21.11, Fabric 1.21.11, Forge 1.20.1, offline development account); the notification area icon and the quit dialog are not yet verified with a real game (the quit dialog and the tray menu's actions are covered by the end-to-end tests with a stand-in game).
- **Log:** the game's output live, with search, level filter, the last two runs and Copy; the known encodings of the access token are replaced by `<redacted>` before any line reaches the app (limits in `docs/PLAN.md`).
- **Content:** search for mods on Modrinth and CurseForge, install them with their dependencies, enable, disable and remove them, check for updates and apply them, and import a modpack from a local `.mrpack` file. CurseForge needs an API key at build time; without it only Modrinth is searched and the view says so. Mods only (no resource or shader packs); modpacks only from a local `.mrpack` file. Dependencies installed from 0.3.0 on are listed under their project title (older entries keep their version name), and updates are offered only for later-published versions of mods installed from 0.3.0 on.
  - Verified in a development build against live Modrinth with an offline development account (Fabric 1.21.11): search, the install plan with dependencies, installing, enabling and disabling, the update check, a game start with the installed mods, importing the `.mrpack` of Fabulously Optimized 12.3.0 and starting it (149 mods loaded, no crash report), and cancelling an import.
  - Not verified against live data: removing a mod in the app (covered by the end-to-end tests with a mock server), a Forge or NeoForge modpack, the import warning for files without a platform source, CurseForge with an API key, applying an update end to end, keyboard focus order, screen reader announcements and scrolling a long list by hand.
- **Performance profiles:** when you create an instance with a mod loader, pick Vanilla, Balanced or Max FPS (Max FPS is preselected); the app shows the plan with every file and note before it installs anything. In Content, an instance shows its profile and can apply another one. A profile only adds mods; mods of an earlier profile stay until you remove them.
- **Settings:** language (German, English), theme, memory (automatic by default, from the installed RAM and the number of enabled mods), garbage collector (Automatic = tuned G1, G1, ZGC from Java 21, none), above-normal process priority, the Windows high-performance graphics preference for the game's Java (off by default), your own Java (optional), minimizing on launch, the data folder; About with the third-party licenses.

Builds are not signed: Windows SmartScreen warns when you start a downloaded build ("Windows protected your PC", then "More info" and "Run anyway"). Development builds (`tauri build --debug`) are marked "Development build" in the title bar.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.

### Performance

Profiles come from the catalogue in `data/fps-profiles.json` and are resolved on Modrinth for the instance's game version and loader, with their dependencies. A slot without a fitting version is skipped and named; on Legacy Fabric 1.8.9 and 1.12.2 no profile mod exists on Modrinth, so all three profiles install the same files there. Profiles were installed and started for real only with Fabric (1.21.11 and 26.3).

Measured with `hengst bench` on one PC (854 x 480 window, render distance 12, 60 s measured after 30 s warm-up, creative, fixed seed; median of the counted runs, average FPS):

| Game version | Vanilla | Balanced | Max FPS |
|---|---|---|---|
| Fabric 1.21.11 | 914 | 1048 | 1061 |
| Fabric 26.3 | 1032 | 1100 | no counted run |
| Legacy Fabric 1.8.9 | 551 | same files as Vanilla | same files as Vanilla |

These are very high frame rates in a tiny window and a light scene on a single machine: they show that the profiles cost no FPS there and gain some, not what a player gains in a heavy scene. The run-to-run spread on 1.21.11 is as large as the gap between Balanced and Max FPS, so the numbers do not rank those two. On 26.3, and on 1.8.9, it is not proven that the game window stayed in front for the whole of each counted run; the details, all runs, the G1 and ZGC comparison (G1 stays the default) and what was not checked are in `docs/PLAN.md`, section 11, Stand Phase 6.

### Microsoft client id

Sign-in uses the application (client) id of an Azure app registration. It is not a secret. A local build runs with the project's built-in id, the constant `CLIENT_ID` in `crates/hengst-core/src/auth/mod.rs`. Sign-in with it works only once Mojang has approved that id (see Status above).

Setting the environment variable `HENGST_MS_CLIENT_ID` before you start the app or the CLI overrides the built-in id at run time (the build does not read it). Whoever distributes their own build registers their own Azure app, which must allow personal Microsoft accounts and public client flows, uses its id (variable or `CLIENT_ID`) and needs Mojang's approval for it.

## Usage

    hengst login                              # device code sign-in, saves the account
    hengst accounts                           # list saved accounts
    hengst accounts use <name>                # change the default account
    hengst logout <name>                      # remove an account and its stored tokens
    hengst launch <version> [--account <name>]
    hengst launch <version> --offline Dev --dry-run  # download and print the command line only

    hengst loaders <loader> <game>            # list loader builds for a game version, newest first
    hengst launch <version> --loader <fabric|quilt|legacy-fabric|forge|neoforge> [--loader-version <build>]
    hengst launch <version> [--loader <loader>] --resolve-only  # print what would start, download nothing
    hengst launch <version> --memory <auto|MB> --gc <auto|g1|zgc|none> --priority <normal|above-normal>

    hengst profile list <instance>            # the mods of each profile for an instance, and the last one applied
    hengst profile apply <instance> <vanilla|balanced|max-fps> [--yes]  # show the plan, ask, install
    hengst bench --game <1.21.11|26.3|1.8.9> --loader <fabric|legacy-fabric> --mod-jar <companion mod jar> [--profiles vanilla,balanced,max-fps] [--runs 3] [--gc auto|g1|zgc|none]

`hengst bench` creates benchmark instances of its own, one per profile, and needs a locally built companion mod (`mod/`, `./gradlew buildAll`). A run counts only if the game window had the focus for the whole measurement (on 1.8.9 the focus check cannot tell a window in the back); the command cannot bring the window to the front itself, so keep the game window in front and do not touch it during the runs.

`--resolve-only` prints one JSON line on stdout and exits with 0 (1 and a message on stderr on errors, 2 on invalid arguments), for example `{"game":"1.21.11","loader":{"kind":"fabric","version":"0.17.3","stable":true}}`, or `{"game":"1.21.11","loader":null}` without `--loader`. It fetches only the version manifest and the loader's version list; it downloads no libraries, assets or installers and needs no account and no Java. A named `--loader-version` must be on the loader's list.

`<name>` is an account name or UUID. Without `--account`, `launch` uses the default account. Tokens are stored in the Windows Credential Manager, not in files.

`--offline <name>` starts an offline development account. It works only in builds with the cargo feature `dev-offline`; with `--dry-run` it works in every build.

## Mod loaders

`--loader` prepares and starts a game version with a loader. Without `--loader-version` the newest stable build is used (for Forge the recommended build); if only an unstable build exists, the CLI says so. `hengst loaders <loader> <game>` lists the available builds. The default instance folder is `<game>-<loader>`, for example `1.20.1-forge`.

- Fabric, Quilt and Legacy Fabric come from their meta services.
- Forge is supported from game version 1.7.10 upward, in both installer formats; Forge for older versions is refused. NeoForge is supported from 1.20.1.
- For Forge and NeoForge the installer is downloaded from the official Forge or NeoForge maven, verified by hash, and its install steps are run locally with the game's Java runtime. This runs third-party installer code on your machine. A `--dry-run` with Forge or NeoForge performs this real install before it prints the command line.
- The first start of a Forge or NeoForge build takes one to two minutes. The CLI prints one line to stderr for each phase (resolving the build, downloading files, "Step 3 of 6: jarsplitter", "Install finished in 26 s") so the terminal does not look frozen. The output of the installer steps goes to `<data directory>\logs\loader-install-<loader>-<build id>.log`, and the CLI prints its path as "Install log: ..." when the steps start; a failed install names the same log in its error.
- An install is reused on later launches. An installed Fabric, Quilt, Forge or NeoForge version also starts offline.
- Every library, jar and installer download is hash-verified; a file without a published hash is refused.

A real launch needs a signed-in Microsoft account (see above) or a development build with the `dev-offline` feature.

### What was verified

These combinations were started on Windows 11 with an offline development account, sound muted, and passed. "Started" means: the loader reported itself in the game log, the game finished loading its textures, stayed alive for 15 seconds and wrote no crash report.

| Loader | Game version | Loader build |
|---|---|---|
| Fabric | 1.21.11 | Fabric Loader 0.20.1 |
| Fabric | 26.3 (latest at test time) | Fabric Loader 0.20.1 |
| Quilt | 1.21.11 | Quilt Loader 0.30.2 |
| Legacy Fabric | 1.8.9 | Fabric Loader 0.20.1 |
| Legacy Fabric | 1.12.2 | Fabric Loader 0.20.1 |
| Forge | 1.7.10 | 10.13.4.1614 |
| Forge | 1.8.9 | 11.15.1.2318 |
| Forge | 1.12.2 | 14.23.5.2859 and 14.23.5.2847 (older installer format) |
| Forge | 1.16.5 | 36.2.34 |
| Forge | 1.20.1 | 47.4.28 |
| Forge | 26.3 | 66.1.9 |
| NeoForge | 1.20.1 | 47.1.106 |
| NeoForge | 1.21.1 | 21.1.267 |
| NeoForge | 26.3 | 26.3.0.115 |

No gameplay, no mods and no server join were tested. Other game versions are expected to work but were not started.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

GPL-3.0-or-later, see [LICENSE](LICENSE).

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
