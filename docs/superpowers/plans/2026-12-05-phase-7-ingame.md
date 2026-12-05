# Hengst Client Phase 7 (In-Game: Begleitmod M1b bis M8, Auslieferung über den Launcher) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** v0.4 „In-Game“. Die Begleitmod bekommt die übrigen 39 Funktionen ihrer Spezifikation (Meilensteine M1b bis M8, `docs/begleitmod-spec.md` 7 und 12) auf 1.8.9, 1.21.11 und 26.3, jede im Bildzeitbudget von 100 µs (Spec 8.8, Regel vom 05.12.2026). Der Launcher liefert die Mod aus: CI baut die drei Jars und hängt sie an ein GitHub-Release `mod-v<version>`, ein im Launcher eingebettetes Manifest nennt je Spielversion und Loader Adresse, Größe und SHA-512, und die Jar kommt über den vorhandenen Installationsweg (`content::install`) in die Instanz, sichtbar und entfernbar wie jede Mod. `hengst bench` holt die ausgelieferte Jar selbst, und die App bekommt einen Messknopf. Grundlage: `docs/begleitmod-spec.md` (ganz), `docs/PLAN.md` 6, 7, 11 (Stand Phase 5 und 6), 12, 13.

**Architecture:** Zwei Ströme, die nur an zwei Stellen aufeinander warten. **Mod-Strom** (`mod/`, Gradle, ein Schreiber): Meilensteine nacheinander, je Meilenstein ein Branch `begleitmod-<m>` mit PR; neue Logik in `common` mit JUnit und `-Xint`-Allokationsprüfungen, die Adapter bleiben dünn (Spec 4). **Launcher-Strom** (`crates/`, `apps/`, ein Schreiber, Branch `phase-7-delivery`): neues Kernmodul `crates/hengst-core/src/companion.rs` (eingebettetes Manifest, Plan, Status), neue Anbieterart `Provider::Companion`, die Jar läuft durch `content::install::install` (Staging, Hash im Speicher geprüft, Laufsperre, Buch), CLI und Desktop als dünne Schicht wie in Phase 5 und 6, ein Release-Workflow `.github/workflows/mod-release.yml`. Treffpunkte: Task B1 (Messwerkzeug, beide Seiten) und Task L8 (echtes Release, nach M8).

**Tech Stack:** wie Phase 6 und M1a. Neue Abhängigkeiten: keine Crates, keine Java-Bibliotheken. `windows-sys` in `crates/hengst-core/Cargo.toml` hat `Win32_System_Registry` und `Win32_UI_WindowsAndMessaging` schon aktiv; Task B1 braucht daraus nur `GetForegroundWindow` und `GetWindowThreadProcessId`.

## Ausgangslage (am Code geprüft, `main` = `c373fbc`, Version 0.3.0)

- **Begleitmod** (`mod/`): M0, M1a und der Messmodus aus Phase 6 sind gemergt. `mod/gradle.properties` steht noch auf `mod_version=0.1.0`, obwohl Phase 6 den Messmodus hinzufügte. `FeatureCatalog.create()` listet elf Funktionen (1, 2, 3, 6, 7, 8, 9, 10, 11, 15, 21). `Canvas` kann nur `fill`, `text`, Transformation und Maße, also keine Gegenstände und keine Symbole. `GameView` liest Position, Blickrichtung, Bildschirmzustand, Serveradresse, Ping, Weltidentität, reduzierte Debug-Infos und Speicher; ein Lesezugriff auf Inventar oder Effekte fehlt, `ItemView` ist in Spec 4.3 nur angekündigt. `Feature.options()` kennt keine Spielversion.
- **Hooks heute:** modern `HengstModernMod` registriert ein HUD-Element über `HudElementRegistry.attachElementBefore(VanillaHudElements.CHAT, HUD_ID, ...)`, Mixins `GameRendererMixin` (Frame) und `MouseHandlerMixin` (Klicks); 1.8.9 Mixins `InGameHudMixin` (HUD vor dem Chat, mit Begründung, warum der Anker nicht `renderScoreboardObjective` ist: genau dort setzt M2 an), `KeyBindingMixin`, `MinecraftClientMixin`, `ScreenMixin`.
- **Spieltests:** `mod/modern/src/gametest/.../HengstClientGameTest.java` (Fabric-Client-Gametest, `./gradlew -p modern :26.3:clientGameTests` bzw. `:1.21.11:clientGameTests`), `mod/legacy/src/gametest/.../LegacyGameTest.java` (eigener Harness, `./gradlew -p legacy gameTests`), mit Kostenmessung über `HudRenderer.setRenderTimes`, Spieler-lebt-Prüfung je Fall und Allokationsfenster ab 90 s Laufzeit. Sie brauchen ein sichtbares Spielfenster; `agentfenster open_app` lehnt `gradlew.bat` ab (Ledger M1a), deshalb liefen sie bisher auf dem Desktop des Inhabers.
- **Messmodus:** `HengstCore.onHudRender` zeichnet nichts, solange ein `BenchRun` hängt (Messung immer mit allen Modulen aus). `BenchConfig` ignoriert unbekannte Felder, `perf::bench::parse_result` im Launcher hat `deny_unknown_fields`. Fokus je Version laut Spec 13; auf 1.8.9 ist `Display.isActive()` kein Beleg.
- **Kostenlage:** M1a-Messgröße im Spieltest (untätiger Rechner, Median der Läufe): vier M0-Module 19,2 / 24,6 / 23,6 µs (1.8.9 / 26.3 / 1.21.11), alle elf 46,5 / 35,7 / 38,3 µs, Grenzkosten je Textmodul 1,6 bis 6,0 µs. Bildratenvergleich M1a (Ledger `hengst-client-mod/.superpowers/sdd/2026-11-21-begleitmod-m1a/m1a-fps-report.md`, Rechner nicht ganz untätig): 1.8.9 −6,0 % mit vier Modulen und −6,2 % mit allen elf bei rund 950 FPS (+64 bzw. +68 µs), 1.21.11 und 26.3 nicht aufgelöst. Das Skript dazu (`fpsrun.sh`, JDWP-Abtastung) lag nur im Scratchpad und ist nicht im Repo.
- **Launcher, Inhalte:** `content::install::install` lädt in `<root>/tmp`-Staging, prüft SHA-512 (sonst SHA-1) im Speicher und verschiebt unter der Inhaltssperre nach `mods/`; `check_file` verlangt URL, Hash, Größe und `safe_file_name`, prüft aber keinen Host („der Host ist die Wahl der Plattform“). Eine Hostliste gibt es nur für `.mrpack` (`mrpack::ALLOWED_HOSTS`, `https_only`). `Provider { Modrinth, CurseForge, Pack }`. Das Buch `hengst-content.json` (`content::book::read`) ist bei bekannter Formatnummer streng: ein unbekannter Anbieter macht es unlesbar. `update::check` schickt jeden Eintrag außer CurseForge mit SHA-512 an die Modrinth-Hashsuche.
- **Launcher, Messung:** `perf::bench::copy_mod_jar` kopiert eine lokal gebaute Jar (`--mod-jar` ist Pflicht in `apps/cli/src/main.rs`), `bench::api_project(loader)` nennt die Modrinth-Ids von Fabric API (`P7dR8mSH`) und Legacy Fabric API (`9CJED7xi`). Die Umgebungszeile von `hengst bench` druckt `PROCESSOR_IDENTIFIER` (Familie und Stepping, kein Modellname) und den Renderer aus dem Ergebnis; PLAN 11 nennt Prozessor und Grafikkarte als „nicht festgehalten“.
- **CI:** nur `.github/workflows/ci.yml`; Job `mod` baut und testet die Mod, startet kein Spiel. Es gibt keinen Release-Workflow und nie ein Tag.
- **Desktop:** „Inhalte“ (`apps/desktop/src/features/content/`: `ContentView.tsx`, `InstalledList.tsx`, `UpdatesBar.tsx`, `ProfileBar.tsx`, `ApplyProfileDialog.tsx`), Anlegen-Dialog `features/instances/CreateInstanceDialog.tsx` mit `CreateDialogHost.tsx`, E2E-Specs unter `apps/desktop/e2e/specs/`, `DESIGN.md` 11.2, 11.13 bis 11.17.

## Nicht in Phase 7 (nicht bauen)

Cosmetics (PLAN 13.6, eigene Phase nach v0.4); ein Server-Signal zum Abschalten von Funktionen (Spec 9.4); weitere Spielversionen der Mod (Spec 4.4); Ornithe als Loader (Spec 3.1, vor M3 neu zu entscheiden, hier nicht gebaut); ein Launcher-Release mit Installer und Signatur (Phase 9); Kameraflüge im Messmodus; die Mod für Quilt, Forge oder NeoForge; ein Messen der eigenen Instanz mit ihren Mods (die Messung bleibt bei eigenen Messinstanzen).

## Entscheidungen (Kurzfassung; Begründungen und verworfene Wege am Ende unter „Entscheidungen“)

- **Bildzeitbudget:** 100 µs je Frame mit der Standardauswahl, 0 Byte je Frame im eingeschwungenen Zustand; gemessen mit dem Messmodus, Grundlinie „Mod ohne gezeichnete Module“. Spec 8.8 ist im selben Commit wie dieser Plan geändert.
- **Auslieferung** über ein eingebettetes Manifest `data/companion-mod.json` und `content::install` mit der neuen Anbieterart `Provider::Companion`; nur Adressen unter `https://github.com/clemensjl/hengst-client/releases/download/mod-v`.
- **Vorgabe:** neue Instanzen mit unterstützter Spielversion und passendem Loader bekommen die Hengst-Mod vorausgewählt im Anlegen-Dialog; bestehende Instanzen werden nie still geändert, „Inhalte“ bietet sie an.
- **Versionsschema der Mod:** `0.<n>.0` je Meilenstein (M1b 0.2.0, M2 0.3.0, M3 0.4.0, M4 0.5.0, M5 0.6.0, M6 0.7.0, M7 0.8.0, M8 0.9.0), Fehlerbehebungen `0.<n>.<p>`; 1.0.0 mit Launcher 1.0. Tag und Release `mod-v<version>`. Launcher 0.4.0 liefert Mod 0.9.0.
- **Arbeitsweise:** schlanker Ablauf (Inhaber 28.11.2026): Tests zuerst, lokale Gates, CI. Ein frischer Reviewer nur bei „Sicherheitsprüfung: ja“ (Tabelle unten), ein Durchgang, Funde behebt derselbe Schreiber im selben Task. Keine Review-Schleifen je Task.

## Global Constraints

- Alle Regeln aus `CLAUDE.md`, `.superpowers/sdd/implementer-rules.md`, `.superpowers/sdd/mod-implementer-rules.md` (Mod-Tasks; Pfad des Worktrees dort ist veraltet, maßgeblich ist der Worktree aus dem Auftrag) und den Global Constraints von Phase 6 gelten weiter: Commands nur in `command_list.rs`, mit `capabilities/main.json` und `src/ipc/client.ts` im selben Commit; `bindings_are_current`; neue DTOs in `tests/no_tokens.rs`; UI-Texte nur über i18n, Deutsch und Englisch vollständig; `no_ui_text_names_the_game`; keine Emojis.
- **Mod:** Spec 8 (keine Allokation je Frame, aktive Module als Array, Abgeschaltet kostet nichts, Mixins schmal mit `require = 1` und `FeatureState.on(<nr>)` als erste Prüfung, keine Reflection, kein Dateizugriff in Frame oder Tick, keine eigenen Threads ohne Begründung im Meilenstein). `common` bleibt Java 8 ohne Abhängigkeiten. Jede neue Funktion steht in `FeatureCatalog.create()` in Nummernfolge; persistierte Daten nur als Moduleintrag oder in `options` (Spec 5, M0-Grenze). Kein Code und keine Assets aus geschlossenen Clients; keine Funktion gibt Information über Vanilla hinaus.
- **[K]-Stellen** (Spec 7) werden vor dem Code des Tasks mit `genSources` am echten Spiel nachgeschlagen und im Bericht mit Klasse und Methode belegt; gefundene Namen werden im Docs-Task des Meilensteins in Spec 7 von [K] auf [B] gesetzt.
- Keine Live-Aufrufe in Rust-Tests (wiremock, `hengst-mock`); keine Spielstarts in Tests außer `fake-java`; nie die Registry in Tests (Phase 6, `RegistryStore`).
- Gates Rust: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace --all-features`. Frontend: `pnpm -C apps/desktop typecheck`, `test`, `format:check`, `build`. Mod: `./gradlew -p common test` (schließt `interpretedTest` ein), `./gradlew -p legacy test`, `./gradlew -p modern :1.21.11:test :26.3:test`, `./gradlew buildAll` (aus `mod/`). Kompilieren der Spieltests ohne Spiel: `./gradlew -p modern :1.21.11:compileGametestJava :26.3:compileGametestJava` und `./gradlew -p legacy compileGametestJava` [K: genaue Tasknamen im ersten Task nachsehen und hier eintragen].
- `CARGO_TARGET_DIR` auf `D:` (lokale `.cargo/config.toml`), Temp-Datenordner `%TEMP%\hengst-*` nach Gebrauch löschen, Messdaten über 1 GB nach `D:\`.
- Höchstens zwei Schreiber gleichzeitig (einer je Strom), jeder im eigenen Worktree. Nie ein Gradle-Build neben einem Rust-Workspace-Build, nie neben einem laufenden Spiel: vor jedem schweren Build `lock("build-slot")` (agent-teams), danach `unlock`.
- Commits: Dateien namentlich stagen, Nachricht endet mit dem Trailer, den die Umgebung des Schreibers vorgibt. Push, PR und Merge bei grüner CI macht der Koordinator (Freigabe des Inhabers vom 21.11.2026); ein Mod-Meilenstein merged erst, wenn zusätzlich seine Spieltests auf allen drei Versionen grün sind.
- UI-Tasks (L4, L6, L7): Skills `produkt-regelwerk` (Bauen vorher, Prüfen vor „fertig“) und am Schluss `design-unslop` im Prüfmodus auf dem echten Screenshot (agentfenster); Gestaltung nach `DESIGN.md`, das zuerst geändert wird.
- Ledger: `.superpowers/sdd/2026-12-05-phase-7-ingame/` (Belege unter `evidence/`).

## Meilensteinkarte

„Kern“ heißt `mod/common`, „Adapter“ heißt `mod/modern` (beide Knoten über Stonecutter) und `mod/legacy`. Größe in Schreiber-Sitzungen (ein Schreiber schafft zwei bis drei Tasks je Sitzung; Spieltests und Doku eingerechnet). Alle Mod-Meilensteine laufen parallel zum Launcher-Strom (andere Dateien, nur die Builds wechseln sich ab).

| Id | Funktionen (Spec 7) | Kern | Adapter | Hängt ab von | Größe |
|---|---|---|---|---|---|
| B1 | Messwerkzeug: Bildzeitbudget, Fokus, Umgebung (kein Spec-Feature) | `bench/*` | Fokus je Version | M1a, Phase 6 | 1 |
| M1b | 4 Rüstung mit Haltbarkeit, 5 Trankeffekte, 16 Resourcepack-Anzeige | `ItemView`, `Canvas.item`/`effectIcon`, drei Module | alle drei: Gegenstände und Effektsymbole zeichnen, Inventar und Effekte lesen, Neulade-Ereignis, Vanilla-Effektanzeige ausblenden (modern) | B1 | 4 |
| M2 | 17 Scoreboard anpassen, 18 Bossbar anpassen, 19 Tabliste mit Ping-Zahlen, 20 Sättigung/Hunger-Details, 26 Fadenkreuz-Editor, 38 Feuer, Schild, Kürbis niedriger/aus | Optionen, Fadenkreuz-Modell, Sättigungsanzeige, Ping-Text | fast alles je Version: `replaceElement` (modern), Mixins (1.8.9) | M1b (gemeinsame Dateien, nicht inhaltlich) | 5 |
| M3 | 12 Combo-Zähler, 14 Item-Zähler, 22 Cooldowns, 27 Trefferfarbe, 30 Alte Animationen (1.7), 41 Toggle Sprint/Sneak | Combo-Logik, Inventarzählung, Umschaltlogik | Angriffs-Hook, Cooldowns (modern), Trefferfarbe, Animationen (nur 1.8.9), Tastenzustand | M1b (`ItemView`) | 5 |
| M4 | Sperrmechanismus (Spec 9) mit recherchierter Liste; 13 Reichweite, 23 Zoom, 24 Freelook, 36 Hitbox-Optionen, 39 Statisches FOV | `ServerRestrictions`, Normalisierung, `RestrictionPolicy` echt, Zoom- und Freelook-Logik | Kamera-, FOV- und Hitbox-Hooks, Angriffs-Hook (aus M3) | M3 | 5 |
| M5 | 25 Fullbright, 29 Block-Umrandung/Overlay, 31 Item-Physik, 32 Partikel-Steuerung, 33 Zeit ändern (nur Client), 34 Wetter ändern (nur Client), 37 TNT-Countdown, 49 Chunk-Grenzen | Optionen, Countdown-Text | fast nur Render-Hooks je Version (Welt-Rendern) | M4 (Sperrmechanismus vor weiteren Kamera-nahen Funktionen) | 6 |
| M6 | 35 Nametag-Optionen, 42 Chat (Zeitstempel, Stapeln, Suche, lange Historie), 46 AutoGG / Auto-Text-Tasten, 47 Nick-Hider; Texteingabe-Widget und Suche in den Einstellungen | Texteingabe, Chat-Logik (Stapeln, Suche, Zeitstempel), Auslöser je Server | Chat-Hooks, Senden, Namen in Chat/Tab/Nametag | M4 (Host-Normalisierung) | 6 |
| M7 | 28 Motion Blur, 40 Glint-Farbe, 48 Menü-Blur und GUI-Skalierung | wenig | eigenes Rendering je Version; 26.3 mit neuem Render-Backend | M6 | 5 (davon 1 Erkundung) |
| M8 | 43 Screenshot-Manager, 44 Waypoints, 45 Minimap | Galerie-UI, Waypoint-Ablage, Kartenmodell | Screenshot-Hook, Welt-Render-Hook, dynamische Textur, eigene Threads | M4 (Sperren), M6 (Texteingabe) | 7 |
| L1 bis L8 | Auslieferung, Messknopf, kleine Übernahmen | | | B1 (L3, L6), M8 (L8) | 8 |

Summe rund 52 Sitzungen. Reihenfolge nach Spec 12 (Risiko und Nutzen). M7 und M8 tragen das meiste Unbekannte auf 26.3.

---

## Task B1: Messwerkzeug für das Bildzeitbudget, Fokus, Umgebung (Mod und CLI)

Voraussetzung für die Abnahme jedes Meilensteins. Zwei Teile, die zwei Schreiber gleichzeitig bauen können (Mod-Teil zuerst einchecken, weil der CLI-Teil das neue Ergebnisfeld liest). Enthält die Übernahmen aus Phase 6 „Fokus vor dem Messen“ und „Prozessor und Grafikkarte im Ergebnis“.

**Sicherheitsprüfung: nein** (kein neuer Prozessstart, keine neue Datei außerhalb der Messinstanz; das Ergebnis bleibt streng geprüft).

**Files (Mod):**
- Modify: `mod/common/src/main/java/io/github/clemensjl/hengst/mod/common/bench/BenchConfig.java`, `BenchRun.java`, `BenchResult.java`, `HengstCore.java`, `hud/HudRenderer.java` (falls ein zweiter Renderer für den Messfall nötig ist), `docs/begleitmod-spec.md` 13
- Test: `bench/BenchConfigTest.java`, `BenchRunTest.java`, `BenchResultTest.java`, `BenchAllocationTest.java`, `HengstCoreBenchTest.java`

**Files (CLI):**
- Create: `crates/hengst-core/src/perf/foreground.rs`
- Modify: `crates/hengst-core/src/perf/bench.rs`, `perf/bench_tests.rs`, `perf/mod.rs`, `apps/cli/src/main.rs`

**Verhalten (Mod):**
- Neues Konfigurationsfeld `hud`: `"off"` (Vorgabe, wie bisher), `"default"` (die vier M0-Module an ihren Standardplätzen) oder `"all"` (alle HUD-Module, die die Version unterstützt). Der Messfall zeichnet aus einem nur im Speicher gebauten Profil; das Profil des Spielers wird weder gelesen noch geschrieben. Andere Werte: Konfiguration abgelehnt (eine Logzeile, wie bisher).
- Neues Feld `focusWaitSeconds` (0 bis 1800, Vorgabe 300): Das Einschwingen beginnt erst, wenn das Fenster den Fokus hat; verliert es ihn vor dem Messbeginn, beginnt das Einschwingen beim nächsten Fokus neu. Kommt der Fokus nicht innerhalb der Frist, endet der Lauf sofort mit `unfocused` (statt 90 s Laufzeit zu verschwenden). Auf 1.8.9 greift das nur so weit, wie `Display.isActive()` taugt; den Beleg liefert der Launcher (unten).
- Ergebnis zusätzlich: `hud` (Echo), `measureStartMillis` und `measureEndMillis` (Wanduhr, `System.currentTimeMillis()`, nur am Anfang und Ende gelesen). Schema bleibt 1 (rein additiv).
- Ohne Systemeigenschaft unverändert: kein Objekt, keine Allokation (`inactive_without_property_allocates_nothing` bleibt grün).

**Verhalten (CLI):**
- `hengst bench ... --hud off,default` (Vorgabe `off`; erlaubt `off`, `default`, `all`). Die Läufe wechseln über Profil und HUD-Fall ab (A-off, A-default, B-off, ...), wie bisher über Profile. Die Tabelle bekommt die Spalte „HUD“ und je Profil eine Zeile „zusätzliche Bildzeit“: Median der mittleren Frametime (`durationMs / frames`) des Falls minus derselbe Median bei `off`, in µs, mit der Zahl der gezählten Läufe je Fall.
- `perf::foreground`: Trait `ForegroundProbe { fn owner_pid(&self) -> Option<u32> }`, echte Umsetzung über `GetForegroundWindow` und `GetWindowThreadProcessId` (nur lesend), Testumsetzung mit einer Liste. Während eines Laufs fragt ein eigener Task alle 250 ms und hält Zeitstempel fest, an denen der Spielprozess (die PID, die `run_once` gestartet hat) nicht vorn war. Ein Lauf zählt nur, wenn zwischen `measureStartMillis` und `measureEndMillis` keine solche Probe liegt; sonst neues lokales Problem `notForeground` in der Laufzeile. Das gilt auf allen drei Versionen und schließt die 1.8.9-Lücke aus Spec 13.
- Vor jedem Lauf eine Zeile „Bring the game window to the front and leave it there until the run ends.“ Der Launcher holt das Fenster nicht selbst nach vorn (Entscheidungen).
- Umgebungszeile: Prozessormodell aus `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0\ProcessorNameString` (nur lesen; ohne Wert `PROCESSOR_IDENTIFIER` wie bisher), Grafik aus `renderer` des Ergebnisses, dazu RAM, Java, GC, Fenstergröße.
- `BenchResult` liest die neuen Felder mit `#[serde(default)]` (Ergebnisse älterer Jars bleiben lesbar); `hud` muss dem verlangten Fall gleichen, sonst ist der Lauf ungültig („the companion jar does not support the HUD case; build a newer one“).

**Tests zuerst (Mod, JUnit):** `hud_field_accepts_off_default_all_and_refuses_others`, `default_case_draws_the_four_m0_modules_from_a_memory_profile`, `bench_never_reads_or_writes_the_player_profile`, `warmup_waits_for_focus_and_restarts_on_loss`, `no_focus_within_the_wait_ends_as_unfocused`, `result_echoes_hud_and_measure_times`, `frame_path_allocates_nothing_with_default_hud` (`@Tag("interpreted")`).

**Tests zuerst (Rust):** `hud_cases_alternate_with_profiles`, `added_frame_time_is_difference_of_median_mean_frame_times`, `run_with_foreground_gap_in_measure_window_is_not_counted`, `foreground_gap_outside_measure_window_is_ignored`, `old_result_without_new_fields_parses`, `hud_echo_mismatch_invalidates_the_run`, `cpu_name_falls_back_to_processor_identifier` (Registry über eine Naht wie `perf::gpu`; der echte Schlüssel nur `#[cfg(not(test))]`).

**Gates:** Mod-Gates, Rust-Gates; Spieltests kompilieren. Der echte Lauf ist W0.

---

## Meilenstein M1b: Gegenstände und Symbole im HUD (4, 5, 16)

Branch `begleitmod-m1b` von `main` nach B1. Abnahme: Mod-Gates grün, Spieltests beider Phasen auf allen drei Versionen grün, Grenzkosten im Spieltest (Rüstung und Trankeffekte je höchstens 30 µs, Resourcepack höchstens 10 µs; Abbruch des Spieltests bei mehr als dem Doppelten), Standardauswahl weiter im Budget (W1), 0 Byte je Frame im eingeschwungenen Zustand (Spieltest und `-Xint`).

Festgelegte Bezeichner (werden in Profilen gespeichert, später nicht umbenennen): Modul-Ids `armor`, `potion_effects`, `resource_pack`; Optionsschlüssel wie unten.

### Task M1b-1: Plattform für Gegenstände, Effekte und Ressourcenpakete (Kern)

**Files:**
- Create: `mod/common/src/main/java/io/github/clemensjl/hengst/mod/common/platform/ItemView.java`
- Modify: `platform/Platform.java`, `platform/Canvas.java`, `platform/GameView.java`, `feature/Feature.java`, `ui/SettingsModel.java` (Optionen je Version), Testhilfen `testutil/FakePlatform.java`, `FakeCanvas.java`, `CountingCanvas.java`
- Test: `platform/ItemViewTest.java` (neu), `ui/SettingsScreenTest.java`, `hud/modules/ModulesAllocationTest.java`

**Interfaces** (Java 8, alles im Client-Thread):
```java
/** Lesender Blick auf Ausrüstung und Effekte des Spielers. Nur im Tick aufrufen. */
public interface ItemView {
    ItemView NONE = ...;               // alles leer, allokiert nichts
    int HEAD = 0, CHEST = 1, LEGS = 2, FEET = 3;
    Object armor(int slot);            // undurchsichtiger Griff oder null; gültig bis zum nächsten Tick
    Object mainHand();
    Object offHand();                  // null auf 1.8.9
    int damage(Object stack);          // 0, wenn nicht beschädigbar
    int maxDamage(Object stack);       // 0, wenn nicht beschädigbar
    int count(Object stack);
    int effectCount();
    Object effect(int index);          // undurchsichtiger Griff, gültig bis zum nächsten Tick
    int effectTicksLeft(Object effect);    // -1 unbegrenzt
    int effectAmplifier(Object effect);    // 0 für Stufe I
    String effectName(Object effect);      // vom Spiel übersetzt; darf allokieren, nur bei Änderung rufen
}
// Platform:  default ItemView items() { return ItemView.NONE; }
// Canvas:    int ITEM_SIZE = 16; int EFFECT_ICON_SIZE = 18;
//            default void item(Object stack, int x, int y) {}          // Adapter zeichnen den Gegenstand in 16 x 16
//            default void effectIcon(Object effect, int x, int y) {}   // Adapter zeichnen das Effektsymbol in 18 x 18
// GameView:  default long resourcePackGeneration() { return 0; }      // steigt bei jedem Neuladen der Ressourcen
//            default List<String> resourcePackNames() {...}           // oberstes zuerst, ohne Standardpaket; nur bei neuer Generation rufen
// Feature:   public List<OptionSpec> options(GameVersion v) { return options(); }
```
Griffe werden nur per Referenz verglichen und nie über einen Tick hinaus behalten (wie `worldIdentity`). Die `default`-Methoden halten alle bestehenden Umsetzer (auch die anonymen in `HengstModernModTest` und `HengstLegacyModTest`, Lehre F4 aus M1a) kompilierbar; die echten Adapter überschreiben sie in M1b-4 und M1b-5.

**Tests zuerst:** `none_item_view_is_empty_and_allocates_nothing`, `fake_items_report_damage_and_count`, `counting_canvas_records_item_and_icon_calls`, `settings_show_only_options_of_the_running_version`.

**Gates:** Mod-Gates.

### Task M1b-2: Modul 4 Rüstung mit Haltbarkeit (Kern)

**Files:**
- Create: `hud/modules/ArmorModule.java`
- Modify: `FeatureCatalog.java` (Nummer 4 nach Keystrokes), `common/src/main/resources/hengst/lang/{en_us,de_de}.json`
- Test: `hud/modules/ArmorModuleTest.java`, `InfoModulesAllocationTest.java`, `ModulesTest.java` (Standardplätze), `ui/SettingsScreenTest.java` (Zeilenkoordinaten verschieben sich durch neue Einträge, Lehre F13)

**Verhalten:**
- Gruppe HUD, beim ersten Start aus. Je belegtem Platz eine Zeile in der Reihenfolge Kopf, Brust, Beine, Füße, mit `held_item` zusätzlich die Haupthand; leere Plätze haben keine Zeile; nichts angelegt heißt Größe 0 (nicht gezeichnet).
- Zeile: Gegenstand (16 × 16, `Canvas.item`), daneben der Text. `durability` (Auswahl): `remaining` „123“ (Standard), `percent` „45%“ (abgerundet), `remaining_max` „123/363“, `none` ohne Text. Nicht beschädigbarer Gegenstand: Anzahl, wenn größer als 1, sonst kein Text.
- `layout` (Auswahl): `vertical` (Standard) oder `horizontal`. `color_by_durability` (Schalter, an): unter 50 % gelb, unter 25 % rot, sonst Modulfarbe; die Zahl bleibt der Träger.
- Texte entstehen im Tick, nur wenn sich Griff, Schaden oder Anzahl eines Platzes ändern (ein String je Änderung).
- Standardplatz `BOTTOM_RIGHT`, -2, -2 (unter der rechten Spalte, neben der Hotbar).

**Tests zuerst:** `rows_follow_slot_order_and_skip_empty_slots`, `durability_styles_render_as_specified`, `non_damageable_item_shows_count_only_above_one`, `held_item_row_only_with_option`, `nothing_equipped_has_no_size`, `colour_thresholds_at_50_and_25_percent`, `text_is_rebuilt_only_on_change` (Schranke ein String), `frame_and_tick_allocate_nothing_in_steady_state` (`@Tag("interpreted")`), `default_places_of_all_modules_do_not_overlap` (erweitert: alle 14 Module bei 320 × 240 im ungünstigsten Fall: Rüstung mit Haupthand, drei Effekte, längster Paketname).

**Gates:** Mod-Gates.

### Task M1b-3: Modul 5 Trankeffekte und Modul 16 Resourcepack-Anzeige (Kern)

**Files:**
- Create: `hud/modules/PotionEffectsModule.java`, `hud/modules/ResourcePackModule.java`
- Modify: `FeatureCatalog.java`, Sprachdateien
- Test: `hud/modules/PotionEffectsModuleTest.java`, `ResourcePackModuleTest.java`, `InfoModulesAllocationTest.java`, `ModulesTest.java`

**Verhalten Trankeffekte (`potion_effects`, Gruppe HUD, aus):**
- Je aktivem Effekt eine Zeile, sortiert nach Restzeit aufsteigend, unbegrenzte zuletzt, gleiche Zeit nach Name. `style` (Auswahl): `full` (Symbol, Name mit Stufe, Restzeit; Standard) oder `compact` (Symbol und Restzeit).
- Stufe als römische Zahl ab II (I wird nicht gezeigt), über X als Zahl. Restzeit „m:ss“, ab einer Stunde „h:mm:ss“, unbegrenzt „∞“ auf den modernen Versionen und „**:**“ auf 1.8.9 (so zeigt es das jeweilige Spiel) [K: Glyphe in der Schrift von 1.21.11 und 26.3].
- Name und Stufe entstehen nur bei geänderter Effektmenge (Griffe), die Restzeit nur, wenn sich die gezeigte Sekunde ändert.
- `hide_vanilla` (Schalter, an): blendet die Vanilla-Effektsymbole oben rechts aus, solange das Modul läuft; nur auf 1.21.11 und 26.3 angeboten (1.8.9 hat keine Vanilla-HUD-Anzeige, Spec 7 Zeile 5).
- Standardplatz `MIDDLE_LEFT`, 2, Versatz so, dass der Überdeckungstest besteht (der Task wählt und begründet die Zahl).

**Verhalten Resourcepack (`resource_pack`, Gruppe HUD, aus):**
- Einzeilig: oberstes aktives Paket ohne das Standardpaket, „Pack: Faithful“, mit `show_count` (Schalter, an) „Pack: Faithful (+2)“. Kein Paket: leer, ohne Größe. Formatzeichen (§) werden entfernt, Länge wie die Server-Adresse auf 40 Zeichen gekürzt (19, „..“, 19).
- Gelesen nur, wenn `resourcePackGeneration()` sich geändert hat (kein Abfragen je Tick).
- Standardplatz `TOP_RIGHT`, -2, 108 (unter Speicher).

**Tests zuerst:** `effects_sorted_by_time_infinite_last`, `level_as_roman_from_two`, `duration_formats`, `compact_style_drops_the_name`, `names_rebuilt_only_when_the_effect_set_changes`, `seconds_text_once_per_second`, `hide_vanilla_option_only_on_modern_versions`; `pack_shows_top_pack_and_count`, `no_pack_has_no_size`, `formatting_codes_are_removed_and_long_names_cut`, `names_read_only_on_new_generation`; Allokation im eingeschwungenen Zustand für beide (`@Tag("interpreted")`).

**Gates:** Mod-Gates.

### Task M1b-4: Adapter modern (1.21.11 und 26.3)

**Files:**
- Create: `mod/modern/src/main/java/io/github/clemensjl/hengst/mod/modern/ModernItems.java` (`ItemView`)
- Modify: `ModernCanvas.java` (`item`, `effectIcon`), `ModernPlatform.java` (`items()`, Ressourcen-Generation, Paketnamen), `HengstModernMod.java` (Neulade-Listener, Ausblenden der Vanilla-Effekte), `assets/hengst/lang/*.json` falls nötig
- Test: `mod/modern/src/test/java/.../HengstModernModTest.java`, `ModernItemsTest.java` (neu, soweit ohne Spiel prüfbar)

**Schritte:**
- [ ] [K] nachschlagen und im Bericht belegen (`./gradlew -p modern :1.21.11:genSources :26.3:genSources`): Rüstung über `LocalPlayer.getItemBySlot(EquipmentSlot)`, Hände `getMainHandItem()`/`getOffhandItem()`; Schaden `ItemStack.getDamageValue()`/`getMaxDamage()`/`isDamageableItem()`; Effekte `getActiveEffects()`, `MobEffectInstance.getDuration()`/`isInfiniteDuration()`/`getAmplifier()`; Name über die Beschreibung des Effekts; Zeichnen 1.21.11 `GuiGraphics.renderItem(ItemStack, int, int)` und das Effektsymbol (`Gui.getMobEffectSprite` bzw. Nachfolger mit `blitSprite`), 26.3 die Gegenstücke auf `GuiGraphicsExtractor`; Ressourcen `Minecraft.getResourcePackRepository().getSelectedPacks()` und `Pack.getTitle()`; ein Neulade-Ereignis der Fabric API (`ResourceManagerHelper`/Neulade-Listener des Clients) oder ein Mixin am Ende des Neuladens.
- [ ] `ItemView` ohne Allokation im eingeschwungenen Zustand: die Griffe sind die `ItemStack`- und `MobEffectInstance`-Objekte des Spiels; die Effektliste wird im Tick in ein wiederverwendetes Array kopiert, nur wenn sich ihre Größe oder ein Element geändert hat [K: liefert `getActiveEffects()` eine Ansicht ohne neue Sammlung?].
- [ ] Vanilla-Effekte ausblenden: `HudElementRegistry.replaceElement(VanillaHudElements.STATUS_EFFECTS)` (1.21.11) bzw. `MOB_EFFECTS` (26.3) mit einem Element, das zuerst `FeatureState.on(5)` und die Option prüft und sonst das ursprüngliche Element zeichnet [B laut Spec 7].
- [ ] Ressourcen-Generation: Zähler im Adapter, erhöht im Neulade-Ereignis; Namen werden erst gelesen, wenn der Kern nach einer neuen Generation fragt.

**Tests zuerst:** `items_view_reports_none_outside_a_world`, `effect_snapshot_is_reused_when_unchanged` (mit nachgebildeter Liste, soweit ohne Spiel möglich), `vanilla_effects_drawn_when_feature_off`.

**Gates:** Mod-Gates, `compileGametestJava` beider Knoten.

### Task M1b-5: Adapter 1.8.9

**Files:**
- Create: `mod/legacy/src/main/java/io/github/clemensjl/hengst/mod/legacy/LegacyItems.java`, falls nötig `legacy/mixin/ResourceReloadMixin.java`
- Modify: `LegacyCanvas.java`, `LegacyPlatform.java`, `HengstLegacyMod.java`, `hengst.mixins.json`
- Test: `mod/legacy/src/test/java/.../HengstLegacyModTest.java`, `LegacyItemsTest.java` (neu)

**Schritte:**
- [ ] [K] nachschlagen (`./gradlew -p legacy genSources`, Legacy Yarn build.604): Rüstung `PlayerInventory.armor` (Index 3 Kopf bis 0 Füße), Hand `PlayerInventory.getMainHandStack()`; Schaden `ItemStack.getDamage()`/`getMaxDamage()`/`isDamageable()`; Effekte `getStatusEffectInstances()`, `StatusEffectInstance.getDuration()`/`getAmplifier()`, Symbol über `StatusEffect.hasIcon()`/`getIconLevel()` aus `textures/gui/container/inventory.png`; Gegenstände `ItemRenderer.renderInGuiWithOverrides(ItemStack, int, int)` mit `DiffuseLighting.enable...`, `GlStateManager.enableRescaleNormal()`; Ressourcen `MinecraftClient.getResourcePackLoader()` und das Neuladen (`MinecraftClient.reloadResources()` oder ein Ereignis der Legacy Fabric API 1.13.5).
- [ ] GL-Zustand: Der HUD-Durchgang zeichnet mit abgeschaltetem Tiefentest (Spec 7, gemeinsamer HUD-Hook). Für Gegenstände schaltet `LegacyCanvas.item` Licht und Tiefe ein und stellt danach genau den Zustand des Durchgangs wieder her; einmal je Modul, nicht je Gegenstand, wenn die Messung das verlangt (Kandidat aus Spec 7.3, „GL-Zustand nur beim Wechsel setzen“).
- [ ] Neuladen: ein `@Inject` am Ende des Neuladens mit `require = 1`, erste Prüfung `HengstLegacyMod.ENABLED`.

**Tests zuerst:** `items_view_reports_none_outside_a_world`, `armor_slots_map_head_to_feet`, `effect_icon_index_maps_to_texture_cell`.

**Gates:** Mod-Gates, `compileGametestJava`.

### Task M1b-6: Spieltests der drei Module auf allen drei Versionen, Kosten

**Files:**
- Modify: `mod/modern/src/gametest/java/.../HengstClientGameTest.java`, `mod/legacy/src/gametest/java/.../LegacyGameTest.java`

**Schritte je Version** (eine Methode `itemModules(...)` in `fullPhase` nach `infoModules`, vor `dragFpsToBottomRight`; Ablauf wie M1a Task 14: einschalten über `applyConfigForTest()`, `FeatureState.on(nr)` prüfen, auf Text warten, Screenshot `hengst-1b-<id>`, F1-Basis, Pixelprüfung im Rechteck aus dem Layout, ausschalten):
- [ ] `armor`: Spieler bekommt Eisenhelm und Diamantstiefel (modern über den Server-Spieler im Test, 1.8.9 über `PlayerInventory.armor` im Harness [K]); Helm auf halbe Haltbarkeit (`setDamageValue`/`setDamage` [K]). Erwartet: zwei Zeilen, Text der Stiefel „429“ bzw. die Zahl laut Spiel, Helm gelb gefärbt (Pixel mit gelbem Anteil im Textbereich), Gegenstandspixel im Symbolbereich ungleich der F1-Basis. `percent` umschalten: „50%“. Alles ablegen: kein Rechteck im Layout.
- [ ] `potion_effects`: zwei Effekte über Befehl (modern `/effect give @s minecraft:speed 30 1` und `minecraft:night_vision infinite`; 1.8.9 `/effect @p 1 30 1` und `/effect @p 16 1000000 0` [K Befehlsform]). Erwartet: Zeile „Speed II 0:2x“ (Zahl im Bereich), unbegrenzter Effekt zuletzt, Symbolpixel gezeichnet. Modern zusätzlich: mit `hide_vanilla` sind die Pixel der Vanilla-Symbole oben rechts gleich der Basis ohne Effekte, ohne die Option ungleich; Modul aus: Vanilla-Symbole wieder da.
- [ ] `resource_pack`: der Test legt ein Mini-Paket als Ordner im Testlauf an (eigene Datei `pack.mcmeta` mit der Paketversion der Version [K], kein Inhalt aus dem Spiel), wählt es aus und lädt neu (modern `getResourcePackRepository().setSelected(...)` und `reloadResourcePacks()` [K], 1.8.9 über die Optionen und `reloadResources()` [K]). Erwartet „Pack: hengst-test“; Paket abwählen: leer.
- [ ] Kosten: die Fälle der Messgröße aus M1a (`setRenderTimes`) für die drei neuen Module (Grenzkosten mit den vier M0-Modulen an, allein als Information, gepaarte Gegenprobe für das teuerste); Fehlschlag über 60 µs (Gegenstände, Symbole) bzw. 20 µs (Paketname); Urteilszeile gegen 30 bzw. 10 µs im Log. Frame-Allokation mit allen 14 Modulen: 0 Byte im geprüften Fenster ab 90 s.
- [ ] Gegenprobe je Version einmal, nicht committen: Gegenstand mit Alpha 0 gezeichnet lässt die Pixelprüfung fehlschlagen.

**Run:** `./gradlew -p modern :26.3:clientGameTests`, `./gradlew -p modern :1.21.11:clientGameTests`, `./gradlew -p legacy gameTests`, nacheinander, nur im Fensterblock oder auf dem Agent-Desktop (siehe „Fensterblöcke“). Bis dahin: kompilieren (Gates).

### Task M1b-7: Doku und Version 0.2.0

**Files:** `docs/begleitmod-spec.md` (7: Zeilen 4, 5, 16 mit [B] wo belegt; neuer Abschnitt 7.4 „Die drei Funktionen von M1b“ mit Optionen und Standardplätzen wie 7.1; 8.8 Messwerte der Grenzkosten; 12 Status), `mod/README.md`, `mod/gradle.properties` (`mod_version=0.2.0`).

**Gates:** `./gradlew buildAll` (Jar-Namen `hengst-mod-0.2.0+<mc>.jar`).

---

## Meilenstein M2: Vanilla-HUD anpassen (17, 18, 19, 20, 26, 38)

Branch `begleitmod-m2` nach dem Merge von M1b. Diese sechs Funktionen sind keine verschiebbaren HUD-Module, sondern Schalter und Optionen über Elementen des Spiels (`Feature`, nicht `HudModule`; Gruppe HUD bzw. Optik). Abnahme wie M1b; Funktionen ohne eigenes Zeichnen (17, 18, 38) müssen abgeschaltet nichts kosten (leerer Hook „alle aus“ unverändert im Spieltest), eigene Zeichnungen (19, 20, 26) höchstens 10 µs Grenzkosten.

Festgelegte Ids: `scoreboard`, `boss_bar`, `tab_ping`, `saturation`, `crosshair`, `overlays`.

### Task M2-1: Kern der sechs Funktionen

**Files:**
- Create: `feature/VanillaTweak.java` (Basisklasse: `Feature` mit Optionen, ohne Layout), `hud/CrosshairModel.java`, `hud/SaturationText.java`, `feature/tweaks/{ScoreboardTweak,BossBarTweak,TabPingTweak,SaturationTweak,CrosshairTweak,OverlaysTweak}.java`
- Modify: `FeatureCatalog.java`, `platform/GameView.java` (`default float saturation()`, `default int foodLevel()`, `default boolean vehicleHealthShown()`), Sprachdateien, `ui/SettingsScreen.java` (Vorschau des Fadenkreuzes im Optionsbereich)
- Test: je Funktion ein Test, `hud/CrosshairModelTest.java`, `ui/SettingsScreenTest.java`, Allokationstests

**Verhalten:**
- 17 `scoreboard`: `scale` (0,5 bis 1,5, Schritt 0,05, Standard 1,0), `offset_y` (−100 bis 100 GUI-Pixel, Standard 0), `hide_numbers` (aus), `background` (Deckkraft 0 bis 100 %, Standard wie Vanilla). Lage bleibt am rechten Rand, Mitte (Vanilla-Anker), verschoben um `offset_y`.
- 18 `boss_bar`: `scale` (0,5 bis 1,5), `hidden` (aus), `offset_y` (0 bis 100).
- 19 `tab_ping`: Zahl in ms statt der Balken in der Spielerliste, vom Server gemeldet; `colour` (an: grün unter 150, gelb unter 300, sonst rot; Zahl bleibt der Träger), Zahl 0 oder kleiner „?“. Texte entstehen nur, wenn sich eine Latenz ändert; ein Zwischenspeicher je Zahl 0 bis 9999 wird beim ersten Bedarf gefüllt (höchstens einmal je Wert).
- 20 `saturation`: `style` `text` (Standard; „5.4“ rechts neben der Hungerleiste) oder `bar` (dünner Balken über der Hungerleiste, aus `fill`); ausgeblendet, wenn die Gesundheitsanzeige eines Reittiers die Hungerleiste ersetzt. Position aus der Breite und Höhe des Bildschirms wie die Hungerleiste des Spiels (rechts von `width/2 + 91`, `height − 39`, auf allen drei Versionen gleich [K]).
- 26 `crosshair`: parametrisch: `shape` (`cross`, `dot`, `cross_dot`, `circle`), `length` (1 bis 10), `thickness` (1 bis 4), `gap` (0 bis 8), `colour` (wie die Modulfarben), `outline` (an). `CrosshairModel` schreibt Rechtecke in ein wiederverwendetes `int[]` (neu nur bei Optionsänderung); gezeichnet mit `Canvas.fill`. Nur sichtbar, wo das Spiel ein Fadenkreuz zeigt (nicht in F5, nicht mit offenem Bildschirm, nicht unter F1). Kein Pixel-Editor (Entscheidungen).
- 38 `overlays`: `fire_offset` (0 bis 0,5, Standard 0,3: senkt das Feuer im Bild), `fire_hidden` (aus; nur mit Feuerresistenz-Effekt wirksam, sonst ist Feuer Vanilla-Information über eigenen Schaden), `pumpkin_hidden` (an), `shield_offset` (0 bis 0,3; nur 1.21.11 und 26.3).

**Tests zuerst:** `crosshair_rectangles_per_shape`, `crosshair_buffer_rebuilt_only_on_option_change`, `saturation_text_once_per_change`, `saturation_hidden_with_vehicle_health`, `tab_ping_text_cache_and_colour_thresholds`, `ping_zero_or_less_is_unknown`, `fire_hidden_requires_fire_resistance`, `shield_option_only_on_modern`, Allokation im eingeschwungenen Zustand für Fadenkreuz, Sättigung, Tab-Ping (`@Tag("interpreted")`).

**Gates:** Mod-Gates.

### Task M2-2: Adapter modern

**Files:** `HengstModernMod.java`, `ModernPlatform.java`, neue Mixins unter `modern/mixin/` (`PlayerTabOverlayMixin`, `ScreenEffectRendererMixin`, `ItemInHandRendererMixin`, je nach [K] `ScoreboardSidebarMixin`), `hengst.mixins.json`, Tests in `HengstModernModTest.java`.

**Schritte:**
- [ ] [K] nachschlagen und belegen: Scoreboard über `HudElementRegistry.replaceElement(VanillaHudElements.SCOREBOARD, ...)` mit Pose-Transformation [B], Zahlen ausblenden 1.21.11 `Gui.displayScoreboardSidebar` [K], 26.3 in `Hud` [K]; Bossbar `replaceElement(BOSS_BAR)` [B]; Tab-Ping `PlayerTabOverlay.renderPingIcon` [K]; Sättigung `attachElementAfter(FOOD_BAR)` [B], `FoodData.getSaturationLevel()` [K]; Fadenkreuz `replaceElement(CROSSHAIR)` [B]; Feuer `ScreenEffectRenderer.renderScreenEffect` (1.21.11 [B], 26.3 [K]); Kürbis `Gui.renderCameraOverlays` (1.21.11 [B]) bzw. in `Hud` (26.3 [K]); Schild `ItemInHandRenderer` [K].
- [ ] Jedes ersetzte Element zeichnet das ursprüngliche, wenn `FeatureState.on(<nr>)` falsch ist; jeder Mixin prüft das als Erstes und kehrt zurück.

**Tests zuerst:** `replaced_elements_delegate_to_vanilla_when_off`, `mixins_declare_require_one` (liest `hengst.mixins.json` und die Annotationen).

**Gates:** Mod-Gates, `compileGametestJava`.

### Task M2-3: Adapter 1.8.9

**Files:** neue Mixins unter `legacy/mixin/` (`ScoreboardMixin` an `InGameHud.renderScoreboardObjective` [B], `BossBarMixin` an `InGameHud.renderBossBar()V` [B], `PlayerListHudMixin` am Ping-Symbol [K], `CrosshairMixin` an `InGameHud.showCrosshair()Z` [B], `FireOverlayMixin` an `HeldItemRenderer.renderFireOverlay` [B], `PumpkinMixin` an `InGameHud.renderPumpkinBlur` [B]), `LegacyPlatform.java` (Hunger und Sättigung über `HungerManager.getSaturationLevel()` [K]), Sättigungsanzeige im bestehenden HUD-Durchgang oder nach den Statusleisten [K], `hengst.mixins.json`, Tests.

**Schritte:**
- [ ] [K] nachschlagen. Das Scoreboard-Mixin darf den HUD-Anker von `InGameHudMixin` (Aufruf `ClientWorld.getScoreboard()`) nicht verschieben: Spieltest „HUD liegt weiter vor dem Chat“ läuft mit.
- [ ] Schild gibt es auf 1.8.9 nicht (Spec 7 Zeile 38, „teils“): Option nicht angeboten.

**Tests zuerst:** `mixins_declare_require_one`, `shield_option_absent_on_legacy`.

**Gates:** Mod-Gates, `compileGametestJava`.

### Task M2-4: Spieltests M2 auf allen drei Versionen

**Schritte je Version** (Methode `vanillaTweaks(...)`, nach `itemModules`):
- [ ] `scoreboard`: `/scoreboard objectives add t dummy`, `/scoreboard objectives setdisplay sidebar t`, `/scoreboard players set a t 42` (1.8.9-Form [K]). Rechteck der Seitenleiste per Pixelvergleich mit der Basis ohne Seitenleiste bestimmen; mit `scale` 0,5 ist es kleiner, mit `offset_y` 40 tiefer; `hide_numbers`: keine roten Pixel in der Zahlenspalte.
- [ ] `boss_bar`: modern `/bossbar add hengst:t "T"` und `/bossbar set hengst:t players @a`; 1.8.9 ein Wither mit `NoAI` in einer Welt mit Schwierigkeit leicht und dem Spieler im Kreativmodus [K: Befehlsform von `/summon` in 1.8.9], danach entfernt. `hidden`: Pixel der Leiste gleich der Basis.
- [ ] `tab_ping`: im Einzelspieler zeigt das Spiel keine Spielerliste; geprüft wird nur, dass mit offener Tab-Taste nichts gezeichnet wird und kein Fehler auftritt. Mit Testserver (Frage 1 an den Inhaber) zusätzlich „<n>“ statt Balken; ohne Antwort steht „nicht im Spiel geprüft“ im Bericht und in Spec 7.
- [ ] `saturation`: Sättigung über den Server-Spieler setzen [K Setter], Text „5.4“ an der erwarteten Stelle; im Boot ohne Reittier weiter sichtbar, auf einem Pferd mit Gesundheitsanzeige nicht (modern; 1.8.9 [K]).
- [ ] `crosshair`: Bildmitte mit Form `cross_dot`, Farbe rot: rote Pixel in der Mitte, Vanilla-Muster nicht; F5: keine.
- [ ] `overlays`: Spieler mit Feuerresistenz in Feuer: mit `fire_hidden` ist die untere Bildhälfte gleich der Basis ohne Feuer; Kürbis als Kopf: mit `pumpkin_hidden` keine Kürbis-Pixel am Rand; modern Schild in der Nebenhand: mit `shield_offset` liegt das Schild tiefer (Pixelschwerpunkt).
- [ ] Kosten: Grenzkosten für Fadenkreuz, Sättigung, Tab-Ping (wo zeichenbar) wie M1b-6; „alle aus“ unverändert (Hookzeit-Differenz unter 1 µs zu M1b). Allokation 0 Byte.

### Task M2-5: Doku und Version 0.3.0

**Files:** Spec 7 (Zeilen 17 bis 20, 26, 38 auf [B] wo belegt; Abschnitt 7.5 „M2 im Einzelnen“), 8.8 (Messwerte), 12 (Status), `mod/README.md`, `mod/gradle.properties` (`0.3.0`).

---

## Spätere Meilensteine (Taskliste, Einzelheiten beim Erreichen)

Jeder Meilenstein bekommt vor dem Start einen eigenen kurzen Plan auf Grundlage dieser Liste (Muster M1b und M2), mit [K]-Nachschlagen als erstem Schritt. Abnahme immer: Mod-Gates, Spieltests auf allen drei Versionen (wo die Funktion existiert), Grenzkosten im Spieltest, Standardauswahl im Bildzeitbudget (nächster Fensterblock), 0 Byte je Frame, Doku und Versionssprung.

**M3 Kampf und Bewegung (0.4.0).**
- *M3-1 Angriffs-Hook und Combo (12).* Neuer Einstieg `HengstCore.onAttack(Object target)` aus 1.8.9 `MinecraftClient.doAttack()V` [B] und modern `ClientPreAttackCallback` [B]; Combo zählt Treffer auf ein Ziel, solange der Spieler keinen Schaden nimmt (`hurtTime` [K]) und höchstens 3 s zwischen Treffern; Kern rein, Adapter melden nur Ereignisse.
- *M3-2 Item-Zähler (14) und Cooldowns (22).* Inventarscan alle 10 Ticks über eine Erweiterung von `ItemView` (Zählung je Gegenstandsart ohne Allokation im eingeschwungenen Zustand); 1.8.9 nur Pfeile und Tränke; Cooldowns nur modern (`getCooldowns()` [K]) mit Gegenstandssymbol aus M1b.
- *M3-3 Trefferfarbe (27) und Alte Animationen (30).* Trefferfarbe über die Overlay-Farbe des Renderers [K] je Version; Alte Animationen nur 1.8.9 (`HeldItemRenderer.applySwordBlockTransformation`, `applyEquipAndSwingOffset` [B]).
- *M3-4 Toggle Sprint/Sneak (41).* 1.8.9 eigene Umsetzung über `KeyBinding.setKeyPressed(IZ)V` im Tick [B]; modern über die Vanilla-Option „Umschalten“ plus HUD-Anzeige und „immer sprinten“ über `KeyMapping.setDown(Z)V` [K]; als HUD-Textmodul mit Zustand.
- *M3-5 Spieltests, Kosten, Doku.* Fairness: keine Funktion klickt, zielt oder verlängert Reichweite; Combo zählt nur, was der Client ohnehin sieht.

**M4 Server-Sperren und Kamera (0.5.0).** Sicherheitsprüfung: ja (Tabelle).
- *M4-1 Recherche der Serverregeln.* Hypixel und weitere große Server (mindestens fünf, mit öffentlicher Regelseite): welche der Funktionen 13, 24, 36, 44, 45 und welche weiteren verboten sind. Ergebnis als `server-restrictions.json` mit `source` und `checked` je Eintrag (Spec 9.2). Neue sperrbare Funktionen nur nach Frage 3 an den Inhaber.
- *M4-2 `ServerRestrictions` und `RestrictionPolicy`.* Normalisierung (Kleinbuchstaben, Port weg, abschließender Punkt weg, IPv6 in Klammern, IP nur exakt), Subdomain-Treffer, bindende Sperre, eigener Aus-Schalter je Server in `settings.json` unter dem normalisierten Host (Spec 9.2), gesperrte Funktionen ausgegraut mit Grund; die offene Grenze aus Spec 7.3 („keine Benachrichtigung beim Abschalten durch eine Sperre“) wird hier definiert: `Feature.onGateChanged(boolean active)`.
- *M4-3 Zoom (23) und Statisches FOV (39).* FOV-Hooks je Version (1.8.9 `GameRenderer.getFov(FZ)F` RETURN [B], `updateMovementFovMultiplier` [B]; modern [K]); Zoom mit Taste (`HOLD`), Mausempfindlichkeit beim Zoom [K].
- *M4-4 Freelook (24) und Reichweite (13).* Kamera vom Spieler entkoppelt (1.8.9 `GameRenderer.transformCamera(F)V` [B], modern `Camera.setup` und `Entity.turn(DD)V` [K]); Reichweite als Abstand Auge zu Trefferpunkt beim Angriff aus dem M3-Hook. Beide sperrbar.
- *M4-5 Hitbox-Optionen (36).* Vanilla-Hitboxen (F3+B) einfärben und filtern, sperrbar; zeigt nur, was F3+B zeigt.
- *M4-6 Spieltests, Kosten, Doku.* Sperrlogik vollständig in JUnit (Spec 9.3); im Spiel ohne Server nur Einzelspieler („keine Sperren“) und eine künstlich gesetzte Richtlinie über einen Testhaken.

**M5 Welt-Optik (0.6.0).**
- *M5-1 Fullbright (25), Zeit (33) und Wetter (34) nur im Client.* Lightmap bzw. Tageszeit und Regenstärke nur in der Darstellung; die Welt des Servers bleibt unberührt.
- *M5-2 Block-Umrandung (29) und Chunk-Grenzen (49).* Umrandung 1.21.11 `LevelRenderer.renderBlockOutline` [B], 26.3 `submitBlockOutline` [B], 1.8.9 [K]; Chunk-Grenzen per eigener Taste über den Debug-Renderer der Version [K].
- *M5-3 Item-Physik (31), Partikel (32), TNT-Countdown (37).* Renderer-Hooks [K]; Partikel nur dämpfen oder abschalten; TNT-Text aus der synchronisierten Zündzeit.
- *M5-4 Spieltests, Kosten, Doku.* Kosten der Welt-Hooks werden zusätzlich zur HUD-Messgröße mit dem Messmodus (`--hud off,all` mit eingeschalteten Welt-Funktionen) gemessen und berichtet.

**M6 Chat und Namen (0.7.0).** Sicherheitsprüfung: ja.
- *M6-1 Texteingabe-Widget und Suche in den Einstellungen* (Spec 6: Suche ab M6). Eingabe über die Bildschirm-Hülle je Version, Zeichen aus den Tastenereignissen.
- *M6-2 Chat (42).* Zeitstempel, Stapeln gleicher Zeilen, Suche als Leiste über dem Chat, längere Historie (`@ModifyConstant` auf 100 [K]); Chattext ist fremde Eingabe: nur angezeigt, nie ausgeführt.
- *M6-3 AutoGG und Auto-Text-Tasten (46).* Auslöser je Server aus einer Datei, höchstens eine Nachricht je 3 s, nie auf Servern, deren Regeln es verbieten (Sperrliste aus M4), Texte nur vom Spieler.
- *M6-4 Nametag-Optionen (35) und Nick-Hider (47).* Nur die eigene Anzeige; Kosten im Spieltest gemessen (Spec 7 Zeile 47).
- *M6-5 Spieltests, Kosten, Doku.*

**M7 Render-Effekte (0.8.0).**
- *M7-1 Erkundung 26.3.* Eine Sitzung: was das neue Render-Backend für Motion Blur, Glint und Menü-Blur erlaubt (`VulkanGpuSurfaceMixin` der Fabric API als Hinweis); Ergebnis entscheidet, ob 28 und 40 auf 26.3 „nein“ werden (Spec 7, „teils“). Entscheidung im M7-Plan.
- *M7-2 Motion Blur (28).* 1.8.9 Akkumulations-Framebuffer [K], 1.21.11 Post-Effekt [K], 26.3 nach M7-1.
- *M7-3 Glint-Farbe (40) und Menü-Blur/GUI-Skalierung (48).* Modern Schnellzugriff auf die Vanilla-Optionen; 1.8.9 eigener Blur bei `Screen.renderBackground` [B Name].
- *M7-4 Spieltests, Kosten, Doku.* Motion Blur kostet mehr als jedes HUD-Modul; es ist aus und zählt nicht zur Standardauswahl, seine Kosten werden mit dem Messmodus berichtet.

**M8 Karte und Bilder (0.9.0).** Sicherheitsprüfung: ja.
- *M8-1 Screenshot-Manager (43).* Galerie als `UiScreen` in common, Vorschaubilder als Textur je Version [K], Laden der Bilder auf einem eigenen Thread (Begründung: Dateizugriff und Dekodieren gehören nicht in Tick oder Frame). Löschen nur in den Papierkorb bzw., wo Java 8 das nicht kann, mit Rückfrage; nur Dateien im Screenshot-Ordner des Spiels.
- *M8-2 Waypoints (44).* Ablage je Server (normalisierter Host aus M4) und Welt; Dateiname aus einem Hash des Hosts, nie aus dem Host selbst; nur selbst gesetzte Punkte; sperrbar.
- *M8-3 Minimap (45).* Farben aus geladenen Chunks (`MapColor` [K]), dynamische Textur [K], Kachelberechnung auf einem eigenen Thread mit fester Größe; keine Entities, kein Höhlenmodus; sperrbar.
- *M8-4 Spieltests, Kosten, Doku, Version 0.9.0.*

---

## Auslieferung durch den Launcher (Tasks L1 bis L8)

Branch `phase-7-delivery` von `main` nach B1. Unabhängig vom Mod-Strom bis L8.

**Ablauf für den Nutzer:**
1. Anlegen-Dialog: unter „Leistungsprofil“ ein Schalter „Hengst-Mod installieren“ / „Install the Hengst mod“, Hilfezeile „HUD und Komfortfunktionen im Spiel. Lässt sich in ‚Inhalte‘ abschalten und entfernen.“ Vorausgewählt, wenn das Manifest die Spielversion mit diesem Loader kennt (1.8.9 mit Legacy Fabric, 1.21.11 und 26.3 mit Fabric); sonst inert mit Grund „Die Hengst-Mod gibt es für 1.8.9 (Legacy Fabric), 1.21.11 und 26.3 (Fabric).“ bzw. „Braucht Fabric oder Legacy Fabric.“
2. Installiert wird nach dem Anlegen über denselben Fortschritt wie das Profil: ein Plan aus API-Mod (Modrinth, wenn nicht schon da) und Hengst-Jar (Anbieter `Companion`), beide über `content::install::install`. Scheitert es, bleibt die Instanz, der Dialog sagt es mit „Erneut versuchen“.
3. „Inhalte“ > „Installiert“: die Jar erscheint als „Hengst“ mit Herkunft „Hengst Client“ und der Mod-Version; Abschalten (`.jar.disabled`) und Entfernen (Papierkorb) wie jede Mod. Fehlt sie bei einer unterstützten Instanz, steht über der Liste eine Zeile „Hengst-Mod hinzufügen“ (nie automatisch).
4. Updates: kommt mit einer neuen Launcher-Version ein neueres Manifest, nennt „Nach Updates suchen“ die Hengst-Mod wie jede andere Mod; Einspielen über denselben Weg (alte Datei in den Papierkorb). Kein Netzzugriff für die Prüfung.
5. Nicht unterstützte Version oder Loader: keine Zeile, kein Schalter; eine schon vorhandene Hengst-Jar bleibt, wie sie ist.

### Task L1: Manifest, Anbieterart `Companion`, Status (Kern)

**Sicherheitsprüfung: ja.** Der Reviewer prüft: das Manifest kommt nur aus dem eingebetteten `data/companion-mod.json` (kein Nachladen); jede Adresse beginnt mit `https://github.com/clemensjl/hengst-client/releases/download/mod-v<modVersion>/` und endet mit dem Dateinamen; Dateiname `hengst-mod-<modVersion>+<game>.jar` besteht `safe_file_name`; SHA-512 128 Hex-Zeichen; Größe bis `MAX_FILE_BYTES`; nur die drei unterstützten Paare; `Provider::Companion` erreicht nie die Modrinth-Hashsuche und keine Plattform-API.

**Files:**
- Create: `data/companion-mod.json` (Schema 1, `entries` leer bis L8), `crates/hengst-core/src/companion.rs`, Fixture `crates/hengst-core/tests/fixtures/companion/valid.json`
- Modify: `crates/hengst-core/src/lib.rs`, `content/mod.rs` (`Provider::Companion`, Anzeige „Hengst Client“), `content/update.rs` (Companion aus der Hashsuche nehmen), `perf/apply.rs` (Zweig im `match` auf `Provider`), `error.rs` (`CompanionData(String)`, `CompanionUnsupported { game, loader }`), `apps/desktop/src-tauri/src/dto/content.rs` (`ProviderDto::Companion`), `src/ipc/bindings/*`, `src/i18n/{de,en}.json` (Herkunft)

**Schema:**
```json
{ "schema": 1, "modVersion": "0.9.0",
  "entries": [ { "game": "1.21.11", "loader": "fabric",
                 "file": "hengst-mod-0.9.0+1.21.11.jar", "size": 512345,
                 "sha512": "<128 hex>",
                 "url": "https://github.com/clemensjl/hengst-client/releases/download/mod-v0.9.0/hengst-mod-0.9.0+1.21.11.jar",
                 "api": "P7dR8mSH" } ] }
```
`api` ist die Modrinth-Id der API-Mod; `perf::bench::api_project` liest künftig von hier (eine Quelle).

**Verhalten:** `Manifest::shipped()` (`include_str!`, `OnceLock`), `Manifest::from_json` (Tests, E2E). `companion::entry(game, loader) -> Option<&Entry>`. `companion::status(paths, id) -> Status { Unsupported, Available, Installed { version, enabled }, UpdateAvailable { from, to } }` aus Instanz und Buch (Eintrag mit `Provider::Companion`, Projekt-Id `hengst`). Versionen semantisch verglichen (`0.10.0` neuer als `0.9.0`).

**Tests zuerst:** `shipped_manifest_parses_and_validates` (gilt für jede spätere Fassung), `foreign_host_is_refused`, `http_is_refused`, `url_must_name_the_tag_and_file`, `bad_hash_is_refused`, `unsupported_pair_is_refused`, `status_of_vanilla_and_quilt_is_unsupported`, `status_reads_the_book_entry`, `newer_manifest_version_is_an_update`, `companion_entries_never_reach_the_modrinth_hash_lookup` (`update::check` mit wiremock: keine Anfrage), `error_text_quotes_no_file_content`.

**Gates:** Rust-Gates, Frontend-Typecheck und Tests (i18n, Bindings).

### Task L2: Planen, Installieren, Entfernen, Aktualisieren (Kern)

**Sicherheitsprüfung: ja.** Der Reviewer prüft: die Jar erreicht `mods/` nur über `install::install` (Staging, Hash im Speicher vor jedem Schreiben, Laufsperre, `ContentFileExists` für fremde Dateien gleichen Namens); die Adresse wird vor dem Planen noch einmal gegen die Hostregel geprüft (Verteidigung in der Tiefe, falls ein Test-Manifest durchrutscht); Entfernen nur über `install::remove` (Papierkorb); eine von Hand abgelegte Hengst-Jar (kein Buch-Eintrag) wird nie ersetzt, sondern gemeldet.

**Files:** `crates/hengst-core/src/companion.rs`, `content/update.rs` (Companion-Kandidaten aus dem Manifest, `apply_one` plant über `companion::plan`), Tests unter `companion/tests.rs`.

**Verhalten:** `companion::plan(paths, id, manifest, modrinth) -> CompanionPlan { api: Option<InstallPlan>, jar: InstallPlan }`: die API-Mod über `plan_many` mit `api` als Wurzel (übersprungen, wenn im Buch oder als Datei gleichen Namens vorhanden; Profile bringen sie meist schon), die Jar als ein `PlannedFile` mit `Provider::Companion`, `project_id` `hengst`, `id` = `modVersion`, Titel „Hengst“. Beide Pläne laufen nacheinander über `install::install` (wie gemischte Anbieter bei Profilen). Liegt eine andere Hengst-Jar von Hand in `mods/` (Name beginnt mit `hengst-mod-`, kein Buch-Eintrag): Plan abgelehnt mit `CompanionManualCopy { file }`, damit nie zwei Begleitmods laden.

**Tests zuerst** (Temp-Ordner, wiremock liefert Jar und API-Mod): `plan_has_api_and_jar`, `api_already_installed_is_not_planned`, `install_goes_through_staging_and_hash_check` (falscher Hash: nichts in `mods/`), `install_refused_while_the_game_runs`, `manual_copy_blocks_the_plan`, `update_replaces_the_old_jar_to_the_trash`, `remove_uses_the_recycle_bin_callback`, `disabled_jar_stays_disabled_after_update` [im Task entscheiden und begründen, falls `install::install` das heute anders macht].

**Gates:** Rust-Gates.

### Task L3: CLI `hengst companion`, `hengst bench` mit ausgelieferter Jar

**Sicherheitsprüfung: ja** (Messläufe starten Prozesse; Messinstanzen bekommen jetzt Dateien über einen zweiten Weg). Der Reviewer prüft: ohne `--mod-jar` kommt die Jar nur über `companion::plan` und `install::install` in die Messinstanz; mit `--mod-jar` wird ein Companion-Eintrag der Messinstanz abgeschaltet (`set_enabled`, umkehrbar) und nie gelöscht; alles bleibt auf Instanzen mit dem Merkmal `bench` beschränkt (Phase 6).

**Files:** `apps/cli/src/main.rs`, `crates/hengst-core/src/perf/bench.rs`, Tests in `perf/bench_tests.rs` und der CLI.

**Verhalten:** `hengst companion status <instanz>`, `hengst companion add <instanz> [--yes]` (Plan drucken, ohne `--yes` nachfragen), `hengst companion remove <instanz>`. `hengst bench`: `--mod-jar` wird freiwillig; ohne sie installiert der Lauf die Jar aus dem Manifest und druckt ihren SHA-512; ohne Manifest-Eintrag für das Paar: Fehler mit Hinweis auf `--mod-jar`.

**Tests zuerst:** `companion_add_without_yes_installs_nothing`, `bench_without_mod_jar_uses_the_manifest`, `bench_with_mod_jar_switches_the_shipped_jar_off`, `bench_without_manifest_entry_asks_for_mod_jar`, `bench_never_touches_a_normal_instance` (bestehend, weiter grün).

**Gates:** Rust-Gates.

### Task L4: Desktop: Commands, Anlegen-Dialog, „Inhalte“

**Sicherheitsprüfung: ja** (Eingaben aus der Web-Ansicht, Installation). Der Reviewer prüft: Commands nehmen nur Instanz-Id und Plan-Id; installiert wird nur über eine `plan_id` dieser Sitzung (`peek_plan`, wie Phase 5 und 6); keine Adresse, kein Pfad und kein Hash kommen aus der Web-Ansicht; der E2E-Build liest das Manifest aus `<root>/e2e-companion.json`, der normale Build nie aus einer Datei.

**Files:**
- Modify zuerst: `DESIGN.md` (11.2 Feld „Hengst-Mod“, 11.13 Zeile „Hengst-Mod hinzufügen“ und Herkunft „Hengst Client“, Zustände: nicht unterstützt, verfügbar, installiert, abgeschaltet, Update, Installation gescheitert, Instanz läuft)
- Create: `apps/desktop/src-tauri/src/commands/companion.rs`, `dto/companion.rs`, `apps/desktop/src/features/content/CompanionBar.tsx` mit Test, `apps/desktop/e2e/specs/companion.e2e.ts`, Fixtures `apps/desktop/e2e/fixtures/e2e-companion.json` und eine Test-Jar im Mock
- Modify: `command_list.rs`, `capabilities/main.json`, `state.rs`, `content.rs` (Pläne im selben Speicher), `src/ipc/client.ts`, `src/ipc/bindings/*`, `tests/no_tokens.rs`, `features/instances/CreateInstanceDialog.tsx`, `CreateDialogHost.tsx`, `features/content/ContentView.tsx`, `InstalledList.tsx` (Herkunft), `src/i18n/{de,en}.json`, `crates/hengst-testkit/src/bin/hengst-mock.rs` (liefert die Test-Jar unter einer GitHub-förmigen Adresse; im E2E-Build gilt die Hostregel für den Mock-Host, so wie `mrpack` Tests ihren Mock erlauben)

**Commands:** `companion_status(instance) -> CompanionStatusDto`, `companion_plan(instance) -> CompanionPlanDto { plan_ids, files, total_bytes }`; installiert wird mit dem bestehenden `content_install(plan_id, channel)`, entfernt mit `content_remove`.

**Tests zuerst** (Rust mit `mock_builder`, Vitest mit `mockIPC`): `companion_install_needs_a_plan_id_from_this_session`, `companion_plan_and_play_are_mutually_exclusive`, `capability_allows_exactly_the_commands`, `ts_client_covers_every_command`, `bindings_are_current`, `no_dto_or_event_contains_a_token`; Frontend: Schalter vorausgewählt nur bei unterstütztem Paar, inert mit Grund, Profil und Hengst-Mod in einem Fortschritt, Fehler lässt die Instanz bestehen, Zeile „Hengst-Mod hinzufügen“ nur bei „verfügbar“, Herkunft in der Liste, i18n vollständig, `no_ui_text_names_the_game`. E2E `companion.e2e.ts`: anlegen mit Hengst-Mod, Datei in der Liste, abschalten, entfernen, wieder hinzufügen.

**Gates:** Rust- und Frontend-Gates; E2E läuft im Agent-Desktop-Durchgang A1 (unten).

### Task L5: Release-Workflow der Mod

**Sicherheitsprüfung: ja** (Lieferkette: was hier gebaut wird, führt der Launcher bei Nutzern aus). Der Reviewer prüft: Schreibrecht (`contents: write`) nur in diesem Workflow und nur im Job, der das Release anlegt; Auslöser nur `workflow_dispatch` (kein Lauf aus Pull Requests oder Forks); Aktionen auf feste Versionen gepinnt; keine Secrets außer `GITHUB_TOKEN`; die eingegebene Version muss `mod_version` gleichen, sonst Abbruch; ein schon vorhandenes Tag oder Release bricht ab (nie überschreiben).

**Files:**
- Create: `.github/workflows/mod-release.yml`
- Modify: `mod/build.gradle` bzw. die Builds der Unterprojekte (`preserveFileTimestamps = false`, `reproducibleFileOrder = true` für alle Jar-Aufgaben, auch `remapJar` und die eingebettete `common`-Jar), `apps/cli/src/main.rs` (versteckter Befehl `hengst companion manifest --dist <ordner> --version <v>`: liest die drei Jars, berechnet Größe und SHA-512, schreibt die Einträge im Schema von L1 auf stdout), `.github/workflows/ci.yml` (Job `mod`: zweimal `buildAll`, gleiche SHA-512 verlangt; danach `hengst companion manifest` auf `mod/dist` und Prüfung gegen das Schema)

**Ablauf des Workflows:** Eingabe `version`. Job 1 (Lesen): Checkout von `main`, JDK 25 (temurin), `./gradlew buildAll`, CLI bauen, `hengst companion manifest`, Artefakte hochladen. Job 2 (Schreiben, `contents: write`): legt Tag `mod-v<version>` auf den gebauten Commit und das Release mit den drei Jars, `SHA512SUMS` und `companion-mod.json` (die Einträge) an, als Vorabversion markiert, bis L8 sie prüft.

**Tests zuerst:** `manifest_command_matches_the_schema` (Rust, mit drei kleinen Test-Jars), `manifest_command_refuses_a_wrong_version_in_the_file_name`; CI: Reproduzierbarkeit zweier Builds (der neue Schritt im Job `mod`). Kann die Reproduzierbarkeit der Loom-Jars nicht hergestellt werden, wird das im Bericht belegt, der CI-Schritt entfällt und L8 vergleicht nur Release-Dateien gegen das Manifest des Workflows (Entscheidungen).

**Gates:** Rust-Gates, `actionlint` falls lokal vorhanden (sonst im Bericht vermerken), CI auf dem PR.

### Task L6: Messknopf in der App (Übernahme aus Phase 6)

**Sicherheitsprüfung: ja** (Prozessstart aus der App). Der Reviewer prüft: die App startet Messläufe nur für die drei unterstützten Paare und nur in Messinstanzen (`perf::bench`), mit fester Konfiguration (keine Werte außer Spielversion, Loader, Profilen und Laufzahl aus der Web-Ansicht, alle als Enum oder Zahl im Bereich); ein laufender Messlauf sperrt Spielen und Installieren; Abbrechen beendet nur den Prozess, den die Messung gestartet hat.

**Files:**
- Modify: `crates/hengst-core/src/perf/bench.rs` (die Schleife aus `apps/cli/src/main.rs` `run_bench` wird `perf::bench::run_series(..., progress, cancel)`; die CLI ruft sie nur noch auf), `apps/cli/src/main.rs`
- Create: `apps/desktop/src-tauri/src/commands/bench.rs`, `dto/bench.rs`, `apps/desktop/src/features/content/BenchDialog.tsx` mit Test, `e2e/specs/bench.e2e.ts` (mit `fake-java`, das ein vorbereitetes Ergebnis schreibt)
- Modify: `DESIGN.md` zuerst (neuer Abschnitt 11.18 „Messen“), `command_list.rs`, `capabilities/main.json`, `client.ts`, Bindings, i18n, `ProfileBar.tsx` (Knopf „Messen…“ / „Measure…“ nur bei unterstütztem Paar)

**Verhalten:** Dialog mit Profilwahl (Vorgabe alle drei), Laufzahl (1 bis 5, Vorgabe 3), Hinweis „Dauert etwa {{minutes}} Minuten. Das Spielfenster muss die ganze Zeit vorn bleiben; die Messung nutzt eigene Instanzen.“, Fortschritt je Lauf, am Ende die Tabelle wie in der CLI mit Umgebungszeile; Ergebnis kopierbar. Fenster der App geht während der Läufe nicht in den Infobereich, damit der Spieler sieht, was läuft.

**Tests zuerst:** `run_series_is_shared_by_cli_and_app` (gleiche Ausgabe der Zusammenfassung), `bench_refuses_unsupported_pairs`, `bench_blocks_play_and_install`, `cancel_kills_only_the_bench_process`; Frontend: Knopf nur bei unterstütztem Paar, Dauer-Schätzung, Fortschritt, Tabelle, i18n.

**Gates:** Rust- und Frontend-Gates.

### Task L7: Kleine Übernahmen aus Phase 6

**Files:** `apps/desktop/src/features/instances/CreateInstanceDialog.tsx`, Test, `DESIGN.md` 11.2 falls nötig.

**Verhalten:** Die Fehlerzeile zu einem zu langen Namen liegt bei 1366 × 768 unter dem sichtbaren Bereich (PLAN 11, Phase 6). Der Dialogkörper scrollt, und beim Fehler wird das Feld mit seiner Zeile in den sichtbaren Bereich gebracht und fokussiert (DESIGN.md 13).

**Tests zuerst:** `name_error_scrolls_into_view`, `focus_moves_to_the_invalid_field`.

**Gates:** Frontend-Gates; Sicht in A1.

### Task L8: Erstes echtes Release einbinden (nach M8)

Läuft erst, wenn M8 gemergt ist und der Inhaber den Workflow ausgelöst hat (der einzige Handgriff des Inhabers, siehe unten).

**Sicherheitsprüfung: ja** (die Hashes, die ab jetzt jeder Launcher prüft). Der Reviewer prüft: jede Zeile von `data/companion-mod.json` stimmt mit dem heruntergeladenen Release-Asset überein (Größe, SHA-512) und mit dem lokalen Build desselben Commits, soweit L5 Reproduzierbarkeit hergestellt hat; Adressen zeigen auf das Tag `mod-v0.9.0`.

**Schritte:**
- [ ] Release-Dateien herunterladen (öffentlich, lesend), `SHA512SUMS` prüfen, lokal `buildAll` auf dem Tag-Commit und vergleichen.
- [ ] Release-Regel: die drei SHA-512 aus der Zusammenfassung des Laufs mit dem lokalen, reproduzierbaren `buildAll` desselben Commits vergleichen. `sha512sum -c` im Release-Job belegt nur die unversehrte Übertragung (Jars und Summen aus demselben Build-Job). Bei jeder Abweichung wird nichts übernommen und der Inhaber informiert.
- [ ] `data/companion-mod.json` aus der `companion-mod.json` des Releases übernehmen; `shipped_manifest_parses_and_validates` grün.
- [ ] In den Release-Notizen des Berichts als bekannte Grenzen nennen: Gradle-Abhängigkeiten ohne `verification-metadata.xml` (offene Härtung), JDK und Rust-Toolchain nicht auf eine Patch-Version festgelegt.
- [ ] Vorabversions-Markierung des Releases bleibt beim Inhaber (eine Zeile im Bericht, kein Agent ändert das Release).
- [ ] Fensterblock W5.

---

## Übernahmen aus Phase 6

**Übernommen:**
- Messknopf in der App: Task L6.
- Fokus vor dem Messen: Task B1 (die Mod wartet auf Fokus, der Launcher belegt den Vordergrund für alle Versionen, auch 1.8.9). Das Fenster selbst nach vorn holen wird nicht versucht (Entscheidungen).
- Fehlende gültige Reihe „Max FPS“ auf 26.3: Fensterblock W0.
- Prozessor- und Grafikmodell in der Umgebungszeile: Task B1.
- Fehlerzeile außerhalb des sichtbaren Bereichs im Anlegen-Dialog: Task L7.

**Nicht übernommen (mit Grund):** das G1/ZGC-Paar auf 26.3 (kein Bezug zur Mod, der Standard bleibt G1 nach der 1.21.11-Messung); Messungen in einer schweren Szene oder auf einem zweiten Rechner (keine Szene ohne Kameraflug, kein zweiter Rechner); Profile mit Forge, NeoForge, Quilt; Lücken im Profilkatalog; CurseForge mit Key; Reste aus Phase 4 und 5 (Tray-Symbol, 125 %, Zoom, Tastensperre im Release, Titelleiste, echtes Microsoft-Token); das Entfernen alter Profil-Mods beim Wechsel auf ein kleineres Profil. Mehrspieler-Prüfungen hängen an Frage 1.

---

## Fensterblöcke (Spiel im Vordergrund auf dem Rechner des Inhabers)

Allgemein: vor jedem Block prüfen, ob ein Spiel des Inhabers läuft (`Get-Process` auf javaw, FortniteClient, RDR2, Steam-Spiele); nie neben einem Build; ein Spiel zur Zeit; Ton aus; eigene Datenordner unter `%TEMP%\hengst-*` (über 1 GB nach `D:\`), danach gelöscht; Belege unter `evidence/`. Jeder Block hat eine feste Liste und eine Höchstdauer; was nicht fertig wird, wandert in den nächsten Block, nicht in einen Zusatzblock.

**Ohne Inhaber vorab (A0, einmal):** Versuch, die Spieltests auf dem unsichtbaren Agent-Desktop zu starten (agentfenster `open_app` mit `powershell.exe` bzw. `cmd.exe` und dem Gradle-Aufruf als Argument statt `gradlew.bat`). Gelingt das und laufen die Suiten dort grün (Phase 4 hat Spiele auf dem Agent-Desktop schon bis zu geladenen Texturen gestartet), laufen alle Funktions-Spieltests künftig dort, ohne Fensterblock; die Blöcke unten schrumpfen dann auf die Messungen. Gelingt es nicht, steht der Grund im Ledger.

**Ohne Inhaber laufend (A1):** E2E-Suite und Sichtprüfung der App mit agentfenster auf dem Agent-Desktop nach L4, L6, L7 (dreimal grün, hell und dunkel, Deutsch und Englisch, 960 × 600 und 1366 × 768, `design-unslop` im Prüfmodus); kein Fensterblock nötig.

| Block | Wann | Was | Dauer |
|---|---|---|---|
| W0 | direkt nach B1 | `hengst bench --hud off,default` mit `--mod-jar` auf 1.8.9, 1.21.11, 26.3 (Vanilla-Profil, je Fall drei gezählte Läufe): Grundlinie des Bildzeitbudgets auf `main`. Fokusprobe: ein Lauf mit absichtlich verdecktem Fenster (die Mod wartet, nach dem Hervorholen zählt der Lauf; ein Wechsel während der Messung wird als `notForeground` verworfen). Fehlende Reihe 26.3 „Max FPS“ (drei gezählte Läufe). | höchstens 90 min |
| W1 | M1b und M2 fertig (vor dem Merge von M2) | Spieltests M1b und M2 auf allen drei Versionen, falls A0 scheiterte (je etwa 15 min); Bildzeitbudget `--hud off,default,all` auf allen drei Versionen; Sichtprüfung der neuen Module an den Screenshots der Suiten. | höchstens 2 h |
| W2 | M3 und M4 fertig | wie W1 für M3 und M4; zusätzlich Zoom und Freelook von Hand je Version (5 min). | höchstens 2 h |
| W3 | M5 und M6 fertig | wie W1 für M5 und M6; Welt-Funktionen im Messmodus eingeschaltet. | höchstens 2 h |
| W4 | M7 und M8 fertig | wie W1 für M7 und M8; Motion Blur gesondert gemessen. | höchstens 2 h |
| W5 | nach L8 (echtes Release) | App (Debug-Build mit `dev-offline`, eigener Datenordner): je Version eine Instanz mit Hengst-Mod aus dem echten Release anlegen, starten, Mod geladen, HUD sichtbar (F2-Screenshot); `hengst bench` ohne `--mod-jar` ein Lauf je Version; ein Messlauf aus der App (L6). Was davon kein Vordergrundfenster braucht, läuft vorher auf dem Agent-Desktop. | höchstens 60 min |

Ein Meilenstein merged nach grünen Spieltests (A0-Weg oder Block); das Bildzeitbudget wird im nächsten Block gemessen und ist Teil der Abnahme. Liegt eine Messung über 100 µs, ist der nächste Task des Mod-Stroms die Behebung (erster Kandidat: GL-Zustand auf 1.8.9 nur bei Wechsel setzen, Spec 7.3), vor jeder neuen Funktion.

---

## Sicherheitsprüfung (frischer Reviewer, ein Durchgang)

| Task | Warum |
|---|---|
| L1 | Manifest bestimmt, welche Datei ausgeführt wird; Hostregel, Hashformat |
| L2 | Download-Prüfung, Installieren und Ersetzen in `mods/`, Papierkorb |
| L3 | Prozessstart der Messläufe, zweiter Weg einer Jar in Messinstanzen |
| L4 | Eingaben aus der Web-Ansicht, Installation aus der App |
| L5 | Lieferkette: Release-Workflow mit Schreibrecht |
| L6 | Prozessstart aus der App |
| L8 | die Hashes, die jeder Launcher ab v0.4 prüft |
| M4 | Serverregeln (Sperrliste bindend), Host-Normalisierung, Reichweite, Freelook, Hitboxen lesen Spielzustand, den Anti-Cheats beachten |
| M6 | sendet Chatnachrichten (AutoGG), verarbeitet fremden Chattext, ändert angezeigte Namen |
| M8 | löscht Nutzerdateien (Screenshots), schreibt Dateien je Server (Pfad aus Host), eigene Threads, Minimap liest Weltdaten (sperrbar) |

Alle übrigen (B1, M1b, M2, M3, M5, M7, L7, Docs): nur Tests, Gates und CI. M3 und M5 prüfen die Fairness-Regel (Spec 1.4, 2) im eigenen Task gegen die Spec, ohne Reviewer.

---

## Reihenfolge und Parallelität

1. **B1** (Mod-Teil und CLI-Teil, zwei Schreiber), dann **W0**.
2. Mod-Strom: **M1b** (M1b-1 bis M1b-7), **M2**, dann **W1**; weiter M3, M4, **W2**, M5, M6, **W3**, M7, M8, **W4**.
3. Launcher-Strom parallel: **L1**, **L2**, **L3**, **L7**, **L4**, **A1**, **L5**, **L6**, **A1**. Rechnerisch fertig, bevor M3 endet; danach ist der Launcher-Strom frei für Rückläufer aus den Blöcken.
4. Nach M8: Mod-Doku (Version 0.9.0), **Handgriff des Inhabers** (Release auslösen), **L8**, **W5**, **Task D**, Push, PR, Merge bei grüner CI.

Gemeinsame Dateien beider Ströme: `docs/begleitmod-spec.md` (Mod-Strom schreibt 7, 8.8, 12; Launcher-Strom nur 11 und 13 in B1 und D) und `apps/cli/src/main.rs` (nur Launcher-Strom). Builds wechseln sich über `build-slot` ab.

## Handgriff des Inhabers (einziger)

Nach dem Merge von M8: auf GitHub unter „Actions“ den Workflow „mod-release“ öffnen, „Run workflow“ wählen, Branch `main` lassen, bei „version“ `0.9.0` eintragen (muss `mod_version` in `mod/gradle.properties` gleichen) und starten. Das veröffentlicht die drei Jars als Vorabversion unter dem Tag `mod-v0.9.0`; das ist der unwiderrufliche Schritt (öffentliche Dateien, auf die künftige Launcher zeigen). Danach übernimmt ein Agent L8. Die Markierung „Vorabversion“ nimmt der Inhaber nach W5 zurück, wenn er will.

**Was der Workflow belegt und was nicht.** Die Prüfung `sha512sum -c` im Release-Job belegt nur, dass das Artefakt unversehrt angekommen ist: Jars und Prüfsummen stammen aus demselben Build-Job. Deshalb gilt die Release-Regel: Bevor die Werte aus der Zusammenfassung des Laufs in `data/companion-mod.json` übernommen werden (L8), werden die drei SHA-512 mit einem lokalen, reproduzierbaren `buildAll` desselben Commits verglichen; bei jeder Abweichung wird nichts übernommen. Bekannte Grenzen: Gradle-Abhängigkeiten (Loom, Mappings, Bibliotheken) werden ohne Gradle-Abhängigkeitsprüfung geholt (`verification-metadata.xml` ist noch nicht eingerichtet; offene Härtung). JDK (`java-version: '25'`) und Rust-Toolchain (`stable`) sind nicht auf eine Patch-Version festgelegt. Festgelegt sind die Aktionen (volle Commit-SHA) und die Gradle-Distribution (`distributionSha256Sum` im Wrapper).

---

### Task D: Doku und Version 0.4.0

**Files:** `docs/PLAN.md` (6: Stand der Mod; 7 „Benchmark-Modus“ jetzt auch in der App; 11 „Stand Phase 7“ mit Umgesetzt, Wie geprüft, Nicht geprüft, Bekannte Grenzen und den Messwerten der Blöcke W0 bis W5; Tabelle der Phasen; 13 offene Entscheidungen), `docs/begleitmod-spec.md` (11 „Auslieferung“ so, wie gebaut: Manifest eingebettet, Installation über `content::install`, Vorgabe im Anlegen-Dialog statt „beim Start legen und entfernen“; 12 Status aller Meilensteine; 13 neue Felder), `README.md` (Hengst-Mod, `hengst companion`, Messen in der App, Tabelle „gemessen auf einem Rechner“ nur aus den Blöcken), `mod/README.md`, Version `0.4.0` in `Cargo.toml` (`[workspace.package]`), `apps/desktop/src-tauri/tauri.conf.json`, `apps/desktop/package.json`.

**Gates:** Rust- und Frontend-Gates (Version steckt in `USER_AGENT` und `AppInfo`).

---

## Entscheidungen

1. **Bildzeitbudget 100 µs je Frame mit der Standardauswahl** (Spec 8.8, geändert in diesem Commit). Grundlage: 1.8.9 +64 µs im M1a-Vergleich, Auflösung der Methode etwa 40 µs, 100 µs = 2 % bei 200 FPS. Verworfen: 50 µs auch für die Gesamtzeit (1.8.9 läge heute schon darüber, obwohl die Messgröße im Spieltest bei 19 µs liegt; der Unterschied zwischen beiden Größen ist ungeklärt und wäre erst zu beheben); weiter ein Prozentwert (bestraft hohe Bildraten).
2. **Grundlinie der Messung ist die Mod ohne gezeichnete Module, nicht „ohne Mod“.** Der Messmodus steckt in der Mod; dass eine abgeschaltete Mod nichts Messbares kostet, zeigte M0 und prüft der leere Hook im Spieltest je Meilenstein. Verworfen: das JDWP-Skript von M1a (nicht im Repo, misst mit einem Debugger am Prozess).
3. **Grenzkosten für Module mit Gegenständen oder Symbolen 30 µs**, für Textmodule weiter 10 µs. Verworfen: ein gemeinsames Budget je Modul (Gegenstände kosten auf 1.8.9 Licht- und Tiefenwechsel, die kein Textmodul hat).
4. **Manifest eingebettet, kein Nachladen aus dem Netz.** Wie die Profile (Phase 6): was ausgeführt wird, steht im geprüften Build. Folge: ein Mod-Update kommt mit einer Launcher-Version. Verworfen: Manifest zur Laufzeit von GitHub holen (eine entfernte Datei bestimmte ausführbaren Code; bräuchte eine Signatur, die erst mit Phase 9 kommt).
5. **Eine Installationskette:** `Provider::Companion` durch `content::install`, Hostregel nur für diese Anbieterart (GitHub-Releases dieses Repos, nur `https`). Verworfen: eigener Downloader in `companion.rs`; das Legen der Jar bei jedem Start und Entfernen bei ausgeschalteter Option (Spec 11 alte Fassung): der Startweg bekäme Netz- und Dateiarbeit und die Mod wäre in „Inhalte“ nicht sichtbar.
6. **Vorauswahl nur bei neuen Instanzen**, bestehende nur auf Klick. Begründung: PLAN 2 Punkt 2 (das Beste als Vorgabe, abschaltbar), sichtbar im Dialog, keine stille Änderung an Instanzen. Verworfen: nur auf Wunsch (Hengst ohne seine Mod wäre ein Launcher wie andere); automatisch auch in bestehende Instanzen.
7. **Buchformat bleibt.** Ein Buch mit Companion-Eintrag ist für Builds vor 0.4 unlesbar; es gibt keine veröffentlichten Builds davor (nie ein Tag). Verworfen: Buchformat 2 (machte jedes Buch für ältere Builds schreibgeschützt).
8. **Release per `workflow_dispatch` durch den Inhaber, Manifest danach per Agent (L8).** Verworfen: ein gemeinsamer Workflow für Launcher und Mod (es gibt vor Phase 9 kein Launcher-Release); ein Workflow, der selbst einen PR mit dem Manifest öffnet (mehr Schreibrechte im Workflow).
9. **Reproduzierbare Jars werden versucht**, sind aber keine Bedingung: ohne sie prüft L8 gegen die Release-Dateien und das Manifest des Workflows.
10. **Versionsschema der Mod** `0.<Meilenstein>.0`, M8 = 0.9.0, 1.0.0 mit Launcher 1.0. Verworfen: Mod-Version gleich Launcher-Version (die Mod wird nicht mit jeder Launcher-Änderung neu gebaut).
11. **`ItemView` mit undurchsichtigen Griffen** wie `worldIdentity`, Zeichnen über `Canvas.item`/`effectIcon` als `default`-Methoden. Verworfen: Gegenstandsdaten in Kern-Typen kopieren (Allokation je Tick); abstrakte Methoden (brächen alle Umsetzer zwischen zwei Tasks).
12. **Resourcepack über ein Neulade-Ereignis**, nicht durch Abfragen je Tick (die Abfragen des Spiels allokieren).
13. **Optionen je Version** über `Feature.options(GameVersion)`; „Vanilla-Effekte ausblenden“ und „Schild“ erscheinen nur, wo es sie gibt.
14. **M2 ohne Ziehen im HUD-Editor:** Scoreboard und Bossbar bekommen Skalierung und Versatz als Optionen. Verworfen für M2: als verschiebbares Modul (bräuchte je Version die Größe des Vanilla-Elements je Frame).
15. **Fadenkreuz parametrisch, ohne Pixel-Editor.** Verworfen für M2: Raster-Editor (neues Widget, eigene Ablage; später möglich).
16. **Sättigung als Zahl oder Balken**, keine eigenen Hunger-Symbole (keine Texturen je Version, keine Nähe zu fremden Mods).
17. **Feuer ganz ausblenden nur mit Feuerresistenz.** Sonst ist das Feuer die Vanilla-Warnung vor eigenem Schaden.
18. **Quilt bekommt die Mod nicht** (Spec 2: nicht getestet).
19. **Fokus:** die Mod wartet, der Launcher belegt den Vordergrund von außen. Verworfen: das Fenster nach vorn holen (Windows-Vordergrundsperre; der Versuch mit `SDL_RaiseWindow` in Phase 6 brachte keinen Tastaturfokus).
20. **Messen in der App nutzt dieselben Messinstanzen wie die CLI**, nie die eigene Instanz (deren `options.txt` und Welten blieben sonst nicht unberührt).
21. **Automatischer Arbeitsspeicher zählt Hengst-Jar und API-Mod wie jede Mod** (eine Instanz ohne andere Mods bekommt damit 3072 statt 2048 MB). Verworfen: Ausnahmen in `perf::memory` (Sonderfall für zwei kleine Jars).

## Fragen an den Inhaber

1. **Testserver und Mojang-EULA.** Für Ping, Server-Adresse, Tabliste mit Ping-Zahlen (19), die Server-Sperren (M4) und AutoGG (M6) bräuchten die Spieltests einen lokalen Server, und der startet nur mit `eula=true`, also deiner Zustimmung zur Minecraft-EULA für die Server-Software. Darf der Test das setzen? Ohne Antwort bleiben diese Funktionen „nicht im Spiel geprüft“.
2. **Hengst-Mod vorausgewählt?** Neue Instanzen mit 1.8.9, 1.21.11 oder 26.3 bekommen die Mod im Anlegen-Dialog angehakt (abwählbar, später entfernbar). Passt das, oder soll sie nur auf Wunsch kommen?
3. **Sperrliste ohne Einzelfrage.** Spec 9.1 verlangt deine Entscheidung für jede weitere sperrbare Funktion. Darf M4 jede Funktion sperrbar machen, die ein großer Server auf seiner öffentlichen Regelseite verbietet (mit Quelle in der Liste), ohne dich je Funktion zu fragen?
