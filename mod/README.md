# Hengst companion mod

Fabric client mod for Minecraft 1.8.9 (Legacy Fabric), 1.21.11 and 26.3. Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.

## Layout

- `common/`: plain Java 8 library, no game dependency, embedded into every mod jar (jar-in-jar).
- `modern/`: Fabric, one source tree for 1.21.11 and 26.3 via Stonecutter (`versions/<mc>/gradle.properties`).
- `legacy/`: Legacy Fabric for 1.8.9.
- This directory is a Gradle composite build that includes all three.

Inside `common/src/main/java/io/github/clemensjl/hengst/mod/common/`:

- `HengstCore`: the one object the adapters talk to (hooks for frame, tick, HUD, mouse, keys, shutdown). `FeatureCatalog` lists every feature in number order and the key bindings per game version. `AdapterGuard` is the fault isolation the adapters share. `I18n` loads the language files.
- `feature/`: `Feature` (id, number, group, supported versions, options, keys, hint), `OptionSpec`, `KeySpec`, `DefaultKey`, `FeatureGate`, `FeatureState` (`FeatureState.on(number)`, what mixins of later features read first), `RestrictionPolicy`.
- `hud/`: `HudRenderer`, `HudModule`, `TextHudModule` (one line of cached text, fitted to the screen width), `HudContext`, the counters, and `hud/modules/` with one class per HUD module.
- `config/`: settings and profile files (JSON, atomic writes, forward-compatible); `json/`: the small JSON reader and writer (no Gson).
- `ui/` and `editor/`: the settings screen and the HUD editor, drawn through `Canvas`; `ui/TextFit` is the one place that cuts text to a pixel width.
- `platform/`: the interfaces an adapter implements (`Platform`, `GameView`, `InputView`, `Canvas`, `WallClock`, `TimeSource`) and `ScrollAccumulator`.
- Language files: `common/src/main/resources/hengst/lang/en_us.json` and `de_de.json` (all UI texts). The names of the key bindings are the exception: the game translates them itself, so they live in the adapters' language files (`modern/src/main/resources/assets/hengst/lang/*.json`, `legacy/src/main/resources/assets/hengst/lang/*.lang`).

The specification is [../docs/begleitmod-spec.md](../docs/begleitmod-spec.md) (German); section 4.3 lists the interfaces, section 7 the features, section 8 the runtime rules.

## Build

Requires JDK 25 as the Gradle JVM (`JAVA_HOME`). From this directory:

```
./gradlew -p common test    # unit tests of the common module, then the interpreted allocation tests
./gradlew buildAll          # unit tests of common, then all three jars into dist/
```

`test` of `common` finishes with `interpretedTest`: the tests tagged `interpreted` (allocation tests, they must count exact bytes) run in a second JVM with `-Xint`. Run a single class while iterating with `./gradlew -p common test --tests '<fully qualified class>'`. Only one Gradle build at a time, never next to a running game (`org.gradle.workers.max=1` is set on purpose); stop the daemon when done with `./gradlew --stop`.

Single targets: `./gradlew :modern:1.21.11:build`, `./gradlew :modern:26.3:build`, `./gradlew :legacy:build`.

In-game test of the modern mod (starts the game in a window, not part of `build` or `buildAll`): `./gradlew -p modern :<node>:clientGameTests` with `<node>` `1.21.11` or `26.3`. It runs `runClientGameTest` (fresh run directory) and then `runClientGameTestRestart` (same directory, checks the saved layout); screenshots land in `modern/versions/<node>/build/run/clientGameTest/screenshots/`.

In-game test of the 1.8.9 mod: `./gradlew -p legacy gameTests` runs `runGameTest` (fresh run directory `legacy/build/run/gameTest`) and then `runGameTestRestart` (same directory, checks the saved layout). 1.8.9 has no client gametest API: a dev-only second mod (`legacy/src/gametest`, never in the jar) creates a flat world, feeds input events into LWJGL's queues and asserts on framebuffer screenshots in `legacy/build/run/gameTest/screenshots/`; a failed check exits the game with code 1. The game window opens on the desktop but never grabs the system cursor.

The three in-game suites are `-p modern :26.3:clientGameTests`, `-p modern :1.21.11:clientGameTests` and `-p legacy gameTests`. Run them one at a time: each starts a game window, and two games or a game next to a Gradle build compete for memory. Each suite runs the M0, M1a and M1b modules and the M2 tweaks one by one in a real world and checks the core's text and the framebuffer pixels (for ping and server address only that nothing is drawn in single player), and it measures the frame cost per module (spec 8.8).

Production check (the built jar with Fabric API in Loom's production launch, intermediary names on 1.21.11): `./gradlew -p modern :<node>:runProductionClient -PwithGameTest` runs the same in-game test against the shipped jar; without `-PwithGameTest` it only starts the game.

Result: `dist/hengst-mod-0.2.0+1.8.9.jar`, `dist/hengst-mod-0.2.0+1.21.11.jar`, `dist/hengst-mod-0.2.0+26.3.jar`.

Unit tests of the adapters: `./gradlew -p legacy test`, `./gradlew -p modern :1.21.11:test`, `./gradlew -p modern :26.3:test`.

`buildAll` also scans the three jars in `dist/` (nested jars included) and fails if any entry belongs to a test: a path containing `gametest` or `testutil`, or a class named `Test...` or `...Test`. The in-game test code under `src/gametest` and the test helpers must never ship.

Known Windows nuisance: `buildAll` or a test task can fail with "Unable to delete directory ... test-results ... binary". Delete the empty `binary` directories under the affected `build/test-results` and run the task again; it is not a code error.

The Gradle wrapper must stay on Gradle 9.x: the legacy build's tooling (Legacy Looming) uses features Gradle reports as deprecated and incompatible with Gradle 10. javac's note that `--release 8` is obsolete is silenced on purpose (`-Xlint:-options` in `legacy/build.gradle`); Java 8 bytecode is the point of that build.

## Adding a HUD module

The rules behind this list are in the specification, section 8 (no allocation per frame, nothing disabled costs anything). Use `ClockModule` or `PingModule` as a model.

1. Subclass `TextHudModule` in `common/.../hud/modules/` (id, number from spec section 7, supported versions; the constructor with a `FeatureGroup` for another group than HUD). Persisted names (id, option keys) are fixed once released: a profile file stores them.
2. List it in `FeatureCatalog.create()`, in number order. That one entry registers the feature, its settings row, its default profile entry (off) and its keys.
3. Declare options as `OptionSpec` constants (`toggle`, `intRange`, `floatRange`, `choice`) and return them from `options()`. Read them in `tick` with the typed accessors `cfg.bool`, `cfg.integer`, `cfg.decimal`, `cfg.choice` and keep the values in primitive fields. Never read options in `render`, `width` or `height`.
4. Build the text in `tick`, into a reused `StringBuilder`, and call `setText` only when a shown value changed: one String per change, nothing otherwise. `render` is inherited and draws the cached text.
5. State that must not survive a switch-off, a profile switch or a server change (positions, averages, samples) is reset in `onConfigChanged(ModuleConfig)`: the core calls it for every supported feature at start, after the settings or the HUD editor close, on a profile switch and on a server change; a module is not ticked while it is off. Anything cached from a text measurement is dropped in `onLanguageChanged()` (the core calls it after a language change; `TextHudModule` already drops its own widths). That hook only drops measurements: a module that builds its texts from the language file must also compare `ctx.languageGeneration()` in `tick` and rebuild its texts when it changed, as `DirectionModule` and `ClockModule` do.
6. Set the default place with `defaultAnchor()`, `defaultOffsetX()`, `defaultOffsetY()` (the first start creates the entry there, switched off). Extend `default_places_of_the_eleven_modules_do_not_overlap_at_320_by_240` in `ModulesTest` with the new module and its longest text.
7. Add an allocation test to the `@Tag("interpreted")` classes (`InfoModulesAllocationTest`): exactly 0 bytes in frames and ticks while the text does not change, and for a change a bound that one String of the module's text fits under and a second String would break. Add the usual behaviour tests next to `ModulesTest` and the module tests in `hud/modules/`.
8. Language keys, in both `en_us.json` and `de_de.json` (German with real umlauts; the test `both_language_files_have_the_same_keys` fails if the two files do not have the same keys, it does not check the umlauts): `hengst.feature.<id>` (the row name), `hengst.option.<id>.<option>` for each option (fallback `hengst.option.<option>`), `hengst.choice.<id>.<value>` for each choice value, and any texts the module shows through `I18n`.
9. Add a step for the module to the in-game suites (`modern/src/gametest`, `legacy/src/gametest`) and run all three, one at a time.

Keys and hints: a feature that needs key bindings returns them from `keys()` as `KeySpec(id, DefaultKey, Mode)` (`PRESS` gets only the press, `HOLD` also the release) and handles `onKey(int index, boolean down, long nowNanos)`; the index is the position in that list. Nothing else is registered by hand: `FeatureCatalog.keys(version)` lists the keys per game version and both adapters register that list. Each key needs its name `key.hengst.<id>` in the adapters' language files (modern `.json`, legacy `.lang`, English and German; `ModernKeysTest` and `LegacyKeysTest` check it), and a `DefaultKey` value other than `NONE` or `RIGHT_SHIFT` needs a mapping in `ModernKeys.code` and `LegacyKeys`. The core delivers a press only while the feature is on, in a world and without an open screen. Keys that ship unbound should say where to bind them: return a language key from `hintKey()` (`hengst.hint.<id>`, in both common language files); the settings show it above the options.

A feature that is not a HUD module and wants to switch a mixin on and off reads `FeatureState.on(<number>)` as the first statement of the mixin.

## Install into an instance

Put the jar for the game version into the instance's `mods/` folder together with the API mod it depends on:

| Jar | Loader | API mod |
|---|---|---|
| `hengst-mod-0.2.0+1.8.9.jar` | Legacy Fabric, loader 0.20.1 or newer, Java 8 or newer | Legacy Fabric API 1.13.5 or newer |
| `hengst-mod-0.2.0+1.21.11.jar` | Fabric, loader 0.20.1 or newer, Java 21 or newer | Fabric API 0.141.6+1.21.11 or newer |
| `hengst-mod-0.2.0+26.3.jar` | Fabric, loader 0.20.1 or newer, Java 25 or newer | Fabric API 0.166.2+26.3 or newer |

Use the Legacy Fabric API jar from Modrinth (it bundles the modules), not the `legacy-fabric-api` artifact from the Legacy Fabric Maven, which is an empty aggregator without them.

With the Hengst launcher: `hengst launch <version> --loader fabric` (or `legacy-fabric` for 1.8.9) creates the instance under `<home>/instances/<version>-<loader>/`; put the two jars into its `mods/` folder and start it again. Right Shift opens the settings; the HUD editor opens from the settings' Edit HUD button (its own key is unbound by default). The layout is saved in the instance's `config/hengst/profiles/default.json`.

Both keys open their screen only in a world with no other screen open. The stopwatch has two key bindings, "Stopwatch start/stop" and "Stopwatch reset", both unbound by default: bind them under Options > Controls in the category "Hengst" (the stopwatch's options in the settings say so). Do not put both on the same physical key: on 1.21.11 and 26.3 the stopwatch then toggles and resets in the same tick and ends stopped at zero, and on 1.8.9 only one of the two bindings receives the key.

HUD modules added in M1a, all off at first start (enable them in the settings): Direction, Ping, Clock, Server address, Memory, Speed, Stopwatch (the stopwatch sits in the group Comfort, the others in HUD). Ping and Server address show something only on a multiplayer server. Coordinates, Direction and Speed show nothing while the server asks for reduced debug info (the game rule `reducedDebugInfo`, `reduced_debug_info` from 1.21.11) or the game's own reduced-debug-info option is set: the game's F3 screen hides the absolute position and the facing then (a chunk-relative position stays), and the mod hides Coordinates entirely, as well as Direction and Speed.

HUD modules added in M1b (mod 0.2.0), all off at first start, on all three versions: Armor (equipped armor, optionally the main hand, with durability as a number, percent, number/maximum or not at all; yellow below 50 %, red below 25 %), Potion effects (icon, name with level and remaining time, sorted by time, unlimited last; on 1.21.11 and 26.3 the game's own effect icons at the top right are hidden while the module runs, option "Hide the game's effect icons"), Resource pack (the top active pack, "Pack: <name> (+n)"; read only after the resources were reloaded). Options and default places: specification section 7.4.

Vanilla HUD tweaks added in M2 (also in 0.2.0), all off at first start; switched off, the game draws its own element unchanged: Scoreboard (scale, vertical offset, hide numbers, background opacity), Boss bar (scale, offset, hide), Tab ping (the latency in ms instead of the bars in the player list, coloured by threshold), Saturation (number or bar next to the hunger bar), Crosshair (cross, dot, cross with dot or circle; length, thickness, gap, colour, outline), Overlays (fire lower by 0 to 0.2, default 0.1; fire hidden only with fire resistance; pumpkin overlay hidden; on 1.21.11 and 26.3 the shield lower by 0 to 0.05, default 0.05). Details: specification section 7.5.

Combat and movement features added in M3 (no version bump yet, the jars still say 0.2.0), all off at first start. **They have not run in the game yet**: they are covered by unit tests of the core and the adapters, and the in-game test steps are written and compile on all three versions, but no in-game suite has run them.

| Feature | 1.8.9 | 1.21.11 | 26.3 | What it does |
|---|---|---|---|---|
| Combo (HUD) | yes | yes | yes | "Combo: 3": attacks the client sends on the same entity, at most 3 s apart; reset by own damage, a new world or switching it off. Counts sent attacks, not hits the server confirmed. |
| Item counter (HUD) | arrows, potions | arrows, potions, totems | same as 1.21.11 | One line such as "Arrows: 79  Potions: 3  Totems: 1", read every 10 ticks; kinds with 0 hidden by default. |
| Cooldowns (HUD) | not built (1.8.9 has no item cooldowns) | yes | yes | One row per cooldown group with the item icon and the seconds left, at most 10. |
| Hit colour | yes | yes | yes | Colour (eight choices) and strength (0 to 100 %) of the hurt tint; the defaults are the game's red at 30 %. |
| Old animations | yes | no | no | `block_hit`: the arm swings while blocking with a sword, as in 1.7. No other 1.7 animation is built. |
| Toggle sprint/sneak (HUD, Comfort) | yes | yes | yes | Two own keys, unbound by default, toggle holding the game's sprint or sneak key; `always_sprint` holds sprint all the time. The key is released once when a screen opens or the feature ends. HUD line "Sprinting", "Auto sprint" or "Sneaking". |

Options and default places: specification section 7.6.

Camera features and server locks added in M4 (no version bump, still 0.2.0), all off at first start. **They have not run in the game yet**: unit tests of the core and the adapters cover them, the single-player in-game test steps are written and compile on all three versions, and the locks have not been tried on a server.

| Feature | 1.8.9 | 1.21.11 | 26.3 | What it does |
|---|---|---|---|---|
| Reach (HUD) | yes | yes | yes | "Reach: 3.14": distance from the eyes to the point the crosshair hit, for the client's last attack, shown for 3 s. Display only. |
| Zoom | yes | yes | yes | While its own key (unbound by default) is held, the world's field of view is divided by 2 to 10 (default 4); the mouse turns slower in the same ratio unless `slow_mouse` is off. |
| Freelook | yes | yes | yes | While its own key (unbound by default) is held, the mouse turns only the camera; by default it switches to third person and back. |
| Hitboxes | yes | yes | yes | The game's own hitboxes (F3+B): colour, filter for players, mobs and other entities, eye height box and view line on or off. |
| Static FOV | yes | yes | yes | Sprinting, speed effects, flying and the bow no longer change the field of view (the spyglass keeps its zoom). |

Server locks: a shipped list (`common/src/main/resources/hengst/server-restrictions.json`, every entry with its public rules page and check date) switches features off on servers that forbid them; today Hypixel (reach, freelook, minimap) and MCC Island (freelook). Lockable are reach, freelook, hitboxes, minimap, waypoints, combo, cooldowns, hit colour, old animations, toggle sprint and (since M6) auto text. A lock only switches off, never on, and ends when you leave or change the server. On any server each lockable feature also has an own "Off on this server" switch in the settings, saved per server. Single player and LAN have no locks. Details: specification sections 7.7 and 9.

Chat and name features added in M6 (no version bump, still 0.2.0), all off at first start. **They have not run in the game yet**: unit tests of the core and the adapters cover them, the single-player in-game test steps are written and compile on all three versions, and AutoGG has not been tried on a server.

| Feature | 1.8.9 | 1.21.11 | 26.3 | What it does |
|---|---|---|---|---|
| Chat | yes | yes | yes | Time stamps, a repeated line replaced by one line with " (xN)", up to 1000 lines of history (default 300), and a search bar above the open chat that filters the shown lines (plain text, not a pattern). Nothing of the chat or the search is saved. |
| Auto text | yes | yes | yes | AutoGG sends your own text (default "gg") when a server line starts with a trigger from the shipped list (`common/src/main/resources/hengst/autogg-triggers.json`, today Hypixel only). Three unbound keys send your own texts. Never a command (no leading '/'), at most 100 characters, at most one message per 3 s, AutoGG at most once per 10 s. Lockable per server. |
| Own nametag | yes | yes | yes | Shows your own nametag in third person (not when invisible or with the HUD hidden). |
| Nick hider | yes | yes | yes | Replaces your account name with a nick (default "You") in new chat lines, your tab list entry and your nametag, on your screen only. |

The settings screen also gets a search field (bottom left) that filters the feature list, and text options with a text field. Details: specification section 7.9.

World look features added in M5 (no version bump, still 0.2.0), all off at first start and none of them lockable. **They have not run in the game yet**: unit tests of the core and the adapters cover them, the single-player in-game test steps are written and compile on all three versions, and the mixins have never been applied in a running game.

| Feature | 1.8.9 | 1.21.11 | 26.3 | What it does |
|---|---|---|---|---|
| Fullbright | yes | yes | yes | Lights the world as night vision does, with a strength of 0 to 100 % (default 100). |
| Block outline | yes | yes | yes | Colour and opacity (10 to 100 %, default 40 like the game) of the line around the targeted block. No fill. |
| Item physics | yes | yes | yes | Dropped items stop bobbing and spinning; flat items lie on the ground, blocks stand. |
| Particles | yes | yes | yes | Keeps 0 to 100 % of new particles (default 50); never adds any. The item pickup animation stays. |
| Time | yes | yes | yes | Shows a fixed hour (default 12, noon) on the client only; the server's time is untouched. |
| Weather | yes | yes | yes | Shows clear weather, rain or thunder on the client only. |
| TNT countdown | yes | yes | yes | Seconds left above primed TNT, from the fuse the server already sends; green, yellow, red; never through blocks. |
| Chunk borders | yes | yes | yes | Its own key (unbound by default) toggles the chunk borders: on 1.21.11 and 26.3 the game's own (as F3+G), on 1.8.9, which has none, own lines. Refused when the server asks for reduced debug info. |

Options: specification section 7.8.

Render effects added in M7 (no version bump, still 0.2.0), all off at first start and none of them lockable. **They have not run in the game yet**: unit tests of the core and the adapters cover them, the single-player in-game test steps are written and compile on all three versions, the mixins have never been applied in a running game and the shaders have never been compiled.

| Feature | 1.8.9 | 1.21.11 | 26.3 | What it does |
|---|---|---|---|---|
| Motion blur | yes | yes | yes | Blends each frame with the previous one (strength low, medium or high). The world only; HUD and menus stay sharp. Costs frame time; the trail is longer at high frame rates. |
| Enchantment glint colour | yes | yes | no | Nine colours for the glint of items and armour. 26.3 draws the glint in its shaders without a colour input, so the feature is not offered there. |
| Menu blur and GUI scale | yes | yes | yes | While on, a menu blur of 0 to 10 (default 5) and a GUI scale (the game's, auto or 1 to 6) replace the game's settings; the game's options stay unchanged. 1.8.9 has no menu blur of its own: the mod runs the game's blur shader behind screens while a world is open. |

Resource packs can replace the mod's post effects and shaders (`assets/hengst/`) and, on 1.8.9, the game's `shaders/post/blur.json`; the game's own loader reads them. Options and details: specification section 7.10.

Screenshots, waypoints and minimap added in M8 (no version bump, still 0.2.0), all off at first start. **They have not run in the game yet**: unit tests of the core and the adapters cover them, the single-player in-game test steps are written and compile on all three versions, and the locks have not been tried on a server.

| Feature | 1.8.9 | 1.21.11 | 26.3 | What it does |
|---|---|---|---|---|
| Screenshot manager | yes | yes | yes | An unbound key opens a gallery of the PNG files in the instance's `screenshots` folder: pages of thumbnails, a click shows one larger. Read only: nothing is deleted, renamed, uploaded or copied to the clipboard. |
| Waypoints | yes | yes | yes | An unbound key sets a waypoint where you stand, another opens the list (rename, hide, remove). One list per server and per single-player world, saved under `config/hengst/waypoints/` with hashed file names. Markers with name and distance are drawn for visible points of the current dimension. Lockable per server. |
| Minimap | yes | yes | yes | A north-up map of the 128 x 128 blocks around you, from the surface of the chunks the game has loaded, with your waypoints as dots. No players, mobs or caves. Lockable per server. |

Waypoint files are read with limits (64 KiB, 200 points, names of at most 32 characters); a damaged file is renamed to `.broken-<time>` and the list starts empty. Screenshots are decoded by the mod's own bounded PNG reader on one background thread ("Hengst IO"), the only thread the mod starts. Details: specification section 7.11.

## Known limitations

- The game stores key bindings in its own `options.txt`. After a start with the released M0 build the game drops the lines of bindings it does not know (`key_key.hengst.stopwatch.*`), so the stopwatch keys have to be bound again.
- A released M0 build drops unknown root keys of a profile, unknown keys in the entries of its four modules (fps, cps, keystrokes, coordinates) and unknown keys in `settings.json` when it writes them back, and it normalises those four entries. M1a therefore stores new data only as a module entry or inside a module's `options`, and the stopwatch stores nothing (its state lives for the session). The exact rules are in the specification, section 5.
- Ping and Server address were not checked against a real server in the automated in-game tests (in single player they show nothing by design); their cost per frame on a server is not measured.
- A server-set creative fly speed above 100 m/s reads as a teleport to the Speed module and shows 0. At two decimals a speed on a rounding boundary can flicker between two values (sneaking, about 1.295 m/s).
- After a profile or settings change the speed shows 0 for one tick, and ping and server address are blank for one tick.
- The clock reads the system time zone once, when the mod loads; a time zone change of the operating system during a session is not followed (daylight saving changes are).
- A font change through a resource pack without a language change leaves cached text widths stale until the next text or language change (no platform signal exists).
- Proxy networks that switch the backend server behind one address are not detected as a server change.
- Server locks match the address as you typed it (normalised: lower case, port and trailing dot removed). A server reached through another address (an IP, a different domain, a proxy) is not recognised.
- On the modern versions the game language is read at the first tick, not at mod initialisation (the language manager is not ready yet); English texts until then.
- A text that is wider than the screen is cut in the middle; the box of a module whose text width varies (Direction) changes its width with the text.
- M3: if the mod switches itself off after a failure in a hook, a toggled sprint or sneak key and a changed hit colour stay as they are until the next key event or restart. The toggle keys conflict with the game's own "Toggle" setting for sprint and sneak; the settings hint says so.
- M8: waypoint markers are drawn over the HUD, so blocks do not hide them. In the Nether the minimap shows the level of the player (up to 32 blocks below the head), not the roof; columns without a floor in that range stay dark. Screenshots cannot be deleted from the gallery. Screenshots above 4096 x 4096 pixels show a placeholder instead of a thumbnail.
- M6: only a line identical to the one right before is stacked. A name split across two styled parts of a chat line is not replaced; a name glued to other letters or digits by a formatting code ("X§cSteve") is a different name and stays. The nick hider keeps the last replaced tab list name and nametag and compares the game's new name each frame by content, so a steady frame allocates nothing extra (unit test; not measured in game after the change).

## What was verified (M1b and M2, mod 0.2.0)

Checked on 2026-12-06 with the in-game suites on the development classes, run on a second, invisible Windows desktop of the same machine (no other game or build running):

- 1.21.11 and 1.8.9: both phases green (every M0, M1a, M1b module and every M2 tweak, the saved layout after a restart, zero allocation in steady-state frames and in the key dispatch, the cost per module). Pixel checks cover armor with durability colour and percent style, effect icons, sort order and the unlimited glyph, hiding the game's effect icons (1.21.11), the resource pack name after a reload, the scoreboard's scale, offset and hidden numbers, the hidden boss bar, saturation next to the hunger bar (shown in a boat on 1.21.11, not on a horse with a health bar), the crosshair shape and colour, fire lower and hidden with fire resistance, the pumpkin overlay hidden, the shield lower (1.21.11).
- 26.3: every functional step green; the measuring run at the end of the first phase and the restart phase did not run, because the bench mode on 26.3 waits for the window's input focus, which a window on the invisible desktop never gets. They need the visible desktop.

Cost per frame (one run per version, median, microseconds; 1.8.9 / 1.21.11 / 26.3): four M0 modules 13.8 / 21.3 / 21.9 (budget 50), all fourteen 51.6 / 68.1 / 64.8 (budget 120), marginal Armor 8.0 / 11.9 / 9.8 and Potion effects 11.6 / 16.8 / 14.8 (budget 30), Resource pack 3.6 / 4.0 / 3.8 (budget 10). The judgement over at least three runs and the frame-time budget with the bench mode (spec 8.8) are still to do.

Not verified: the resource pack generation after a language change on 1.21.11 and 26.3 (no test step); a server resource pack; the tab ping number itself and every other multiplayer check (they need a server); the crosshair while the chat is open (no test step); a separate cost measurement of the crosshair, saturation and tab ping hooks.

## What was verified (M1a)

Checked on 2026-11-22, 2026-11-23 and 2026-11-28, one machine (AMD Ryzen 9 5900X, 32 GB, Windows 11 Pro).

In-game suites on the development classes (`clientGameTests` on 1.21.11 and 26.3, `gameTests` on 1.8.9; both phases green on commit 09348d9 on all three versions, 2026-11-23: 26.3 49 + 5 checks, 1.21.11 49 + 5, 1.8.9 54 + 5; functional runs only, the machine was not idle, so their cost numbers are not used; after the merge of the launcher's Phase 4a (d6a165f, no change under `mod/`) the 1.21.11 suite passed again, 49 + 5, on 2026-11-28): every M0 and M1a module in a real world, checked by the core's text and by framebuffer pixels (for ping and server address only that nothing is drawn in single player), the settings with groups, hint and scrolling, the stopwatch keys, the controls screen with the translated binding names in English and German, a language switch in a running world, Coordinates, Direction and Speed empty while the game rule for reduced debug info is on and back when it is off, the saved layout after a restart, zero allocation in steady-state frames and in the key dispatch (asserted window from 90 s after game start), and the cost per module.

Cost per module per frame (spec 8.8; time the core spends per module, submit time on 1.21.11 and 26.3, including the GL calls on 1.8.9; median of the runs' medians on an otherwise idle machine, in microseconds):

| Version | Runs | Four M0 modules (budget 50) | All eleven (budget 120) | Marginal per new module (budget 10) |
|---|---|---|---|---|
| 1.8.9 | 6 | 19.2 (18.2 to 44.5) | 46.5 (30.0 to 69.5) | 1.6 to 6.0 |
| 1.21.11 | 5 (all eleven: 4) | 23.6 (19.5 to 26.8) | 38.3 (30.7 to 39.0) | 2.1 to 3.4 |
| 26.3 | 6 | 24.6 (22.0 to 25.9) | 35.7 (34.0 to 36.4) | 1.9 to 3.7 |

The budget definitions (marginal cost, median of runs) are rulings that the project owner has not confirmed yet. A cross-check with paired alternating windows (no per-module timer) agrees within about 1 microsecond outside the 1.8.9 slow state and outside the runs under load (1.21.11 run 2's paired windows are not counted). The 1.8.9 all-eleven median of 46.5 lies between two clusters of runs (30.0 to 31.1 normal, 61.8 to 69.5 in the slow state).

The shipped jars from `buildAll` (sizes and SHA-256 in the Task 19 report; each contains `LICENSE_hengst`, the jar scan found no test entry), installed into fresh instances started by the Hengst launcher (`hengst launch <version> --loader fabric|legacy-fabric --offline Dev`, a `dev-offline` build of the CLI, loader 0.20.1, Fabric API 0.141.6 / 0.166.2, Legacy Fabric API 1.13.5; Java 8 on 1.8.9, 21 on 1.21.11, 25 on 26.3 as picked by the launcher; sound muted):

- All three: the loader lists `hengst` with its nested common jar; the log has `[hengst] loaded on <version>`; with `-Dmixin.debug.verbose=true` every mod mixin is applied (1.21.11 and 1.8.9 to intermediary classes); no warning or exception from the mod; the game closes cleanly with the window's close command. `options.txt` has the four key lines `key_key.hengst.settings`, `.hud_editor`, `.stopwatch.toggle`, `.stopwatch.reset` (on 1.8.9 after the options were saved once; the game writes the file only then). The mod writes `config/hengst/profiles/default.json` (keys `schema`, `modules`; no paths, no account data) once something changed; a start without any change writes no config file.
- 1.21.11 and 26.3: the in-game suite above was also run inside the launcher-started game against the shipped jar, with the test jar and Fabric's client game-test module added (`JAVA_TOOL_OPTIONS=-Dfabric.client.gametest`): both phases pass (48 + 5 checks). This is the shipped jar plus a separate test driver jar, not the shipped jar alone.
- 1.21.11 and 1.8.9, the shipped jar alone, driven by window messages and checked on the game's F2 screenshots: a profile written by the released M0 build is loaded with its positions (FPS middle right, CPS on the hotbar on 1.8.9, Coordinates off); switching Direction on in the settings draws it and rewrites the file with the four M0 entries unchanged and the seven new entries added; after a restart Direction is still on and the other six new modules, switched on in the file before the start, draw plausible text (direction, `0.0 m/s`, `0:00.0`, the time, `RAM ...`; ping and server address nothing in single player); the controls screen lists the category Hengst with the four translated binding names. 1.8.9 also: the first start draws exactly the four M0 modules.
- 26.3: SDL3 takes no posted keys and the window cannot be captured, so the M0 profile was checked only by a start: no warning, the file is left unchanged (it is rewritten on the first change, which the suite covers with the current format).

Not verified: multiplayer (ping and server address with a value, a server change, the player list over the HUD): it needs a server, and running the server software means accepting Mojang's EULA, which is the owner's decision. Measurements on other hardware. The cause of a state on 1.8.9 in which the measured cases with modules took about 1.5 to 2.6 times as long (the empty hook not; three of six runs: 1, 5, 6) and of a single 1192-byte allocation in the key dispatch about 67 to 80 s after game start (spec 7.3, 8.8). On 26.3 a real key press or screen capture in a launcher-started game outside the in-game suite.

Also not verified yet:
- The failure path of the guarded hook registration at startup (a renamed API member) is covered by unit tests only; no game was started with a broken API jar. That Speed releases the world reference when switched off is covered by a unit test only.
- The Server address module on Realms: it may show the raw host address of the Realms server (the module is off by default; the address is never logged or stored).
- The 1.8.9 suite against the shipped jar: on the shipped 1.8.9 jar the stopwatch (bind, start, stop, reset), the language switch, and the settings groups and scroll bar at 320 x 240 were not exercised (only on the development classes).
- On 26.3 without the test jar: the rewrite of an M0 profile and the seven modules drawn from a pre-seeded profile.

Frame-rate comparison (plan task 19, step 2.7; 2026-11-28, commit d6a165f, the `dist/` jars of that commit). Method as in M0 (Task 14 report, section D): the shipped jar in a fresh instance started by the Hengst launcher (`dev-offline` debug build of the CLI), player standing still in the same copied flat world with the same view (1.8.9: the harness world `hengst-test`, Peaceful), window 854 x 480 unfocused, GUI scale 2, render distance 8, VSync off, frame limit unlimited, sound muted. 30 s after joining, vanilla's own once-per-second FPS field was read 36 times over JDWP (no breakpoints); one run's value is the mean of its 36 samples. Conditions: N = no Hengst jar (API mod only), M = Hengst with the four M0 modules (first start), A = Hengst with all eleven modules on (pre-seeded profile). Three rounds of N, M, A per version, alternating, one game at a time.

| Version | N, FPS: median of runs (range) | M: median (range) | A: median (range) | Runs N / M / A | M vs N | A vs N |
|---|---|---|---|---|---|---|
| 1.8.9 | 986.1 (963.1 to 1096.4) | 927.4 (921.2 to 954.0) | 924.5 (912.5 to 955.6) | 3 / 3 / 3 | -6.0 % | -6.2 % |
| 1.21.11 | 1315.1 (1163.4 to 1347.6) | 1205.2 (1122.2 to 1362.1) | 1211.0 (1162.9 to 1259.0) | 3 / 3 / 2 | not resolved | not resolved |
| 26.3 | 1280.2 (918.8 to 1334.8) | 1109.7 (1022.4 to 1276.8) | 1226.6 (1102.3 to 1261.8) | 3 / 3 / 3 | not resolved | not resolved |

Reading: only on 1.8.9 are all six runs with the mod below all three runs without it; the difference of the medians is about 64 to 68 microseconds per frame at these rates, larger than the 19 to 47 microseconds the in-game cost probe measured for the same module sets. By this method the 2 % limit of spec 8.8 is exceeded on 1.8.9 at about 950 FPS; the same time per frame at 144 FPS would be about 1 %. On 1.21.11 and 26.3 the runs of one condition spread more (up to 45 % on 26.3 N) than the conditions differ, so this method resolves no cost there; the medians are listed but no percentage is claimed. The machine was not fully idle: a development server of another project (node) used about 12 % of the CPU in every run, and the GPU showed about 37 % load before the series without any game running; both were the same across conditions but add noise. Absolute rates are about half of the M0 measurement (2026-11-21) on the same machine and not comparable with it. One 1.21.11 A run was discarded (the rate fell to the 10 FPS of an inactive window after 24 s). Raw data per run (samples, CPU snapshot, log, F2 screenshot): kept locally in the development checkout, not in the repository.

## What was verified (M0, 2026-11-21)

The three `dist/` jars, installed as above into instances started by the Hengst launcher (release build with the `dev-offline` feature, offline account, loader 0.20.1 picked by the launcher; 1.8.9 on the launcher's Java 8 runtime `jre-legacy` 1.8.0_51, 1.21.11 on Java 21.0.7, 26.3 on Java 25.0.1, each the runtime the launcher selected):

- All three: the loader lists `hengst` with the nested common jar and the API mod; the log has `[hengst] loaded on <version>`; with `-Dmixin.debug.verbose=true` the log shows every mod mixin applied (1.8.9 and 1.21.11 to intermediary classes, for example `net.minecraft.class_371` and `net.minecraft.class_312`); no mixin warning or exception names the mod; the game closes cleanly with the window's close command.
- 1.8.9 and 1.21.11, driven by window messages and checked on the game's own F2 screenshots: the four modules in a world; CPS rises with clicks and falls to 0; W lights its key and the coordinates change; F1 hides and shows; F3 hides the mod HUD; Right Shift opens the settings with the legal notice; a module switched off and Done removes it; the HUD editor dims the screen and centres its hint; a dragged module stays where it was put after a restart. 1.8.9 also: a module over a filled hotbar slot stays visible, the German language shows the German key-binding names, closing the window while the HUD editor is open keeps the dragged layout.
- 26.3: SDL3 ignores posted keys without keyboard focus and the window cannot be captured, so the mod's own in-game test (`src/gametest`, pixel checks on framebuffer screenshots) was run inside the launcher-started game with the shipped jar, plus the test jar and Fabric's client test API module (`JAVA_TOOL_OPTIONS=-Dfabric.client.gametest`): all steps of both phases pass. Eight plain starts (seven with the mod, one without) reached the title screen and stopped cleanly; none crashed.
- A damaged profile file is moved aside (`default.json.broken-<time>`) with one warning and the default HUD is drawn (1.21.11 seen, 26.3 from the log).
- FPS cost, measured with vanilla's own counters (method and numbers in the Task 14 report): no cost resolved with all modules off; with the four modules on about 4 % on 26.3 and 7 % on 1.8.9 at 1500 to 2300 FPS, below the method's noise on 1.21.11.

Not verified: multiplayer (player list over the HUD, the server address, disconnecting while a mod screen is open); on 26.3 switching a module off in the settings (the in-game test does not do it, and posted keys, the settings key included, do not reach the game); scrolling the settings list with a real wheel notch in a launcher-started game (four rows do not overflow at this window size; the in-game tests cover it).
