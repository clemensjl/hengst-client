# Hengst Client Phase 8 (Ausbau: Backups, Crash-Analyse, Import, Server, Skins, Deep Links, i18n) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** v0.9 Beta. Der Launcher sichert Instanzen und stellt sie wieder her, übersetzt Abstürze in verständliche Ursachen mit Hinweis, übernimmt Instanzen aus anderen Launchern, zeigt eine Serverliste mit Ping und Quick-Join, wechselt Skin und Cape des Kontos, nimmt Deep Links aus dem Browser an und ist für weitere Sprachen vorbereitet. Grundlage: `docs/PLAN.md` Abschnitt 11 (Zeile "8 Ausbau"), Abschnitt 7 (Punkte der Priorität 1 unter "Konten", "Instanzen", "Server", "Diagnose", "Komfort"), Abschnitt 8 (Sicherheit), Abschnitt 9 (Plattformregeln), Abschnitt 10 (Tests).

**Architecture:** Jeder Teilbereich bekommt ein eigenes Kernmodul in `crates/hengst-core/src/` mit synchroner oder asynchroner API ohne Oberfläche, dazu Befehle in der CLI (`apps/cli`), danach eine dünne Command-Schicht in der Desktop-App wie in Phase 5 (DTOs, `ts-rs`-Bindings, `command_list.rs`) und die Ansichten. Alles, was Dateien liest oder schreibt, Netz anfasst oder fremde Daten auswertet, liegt im Kern; die Web-Ansicht reicht weiter keine Pfade herein (Phase-4-Regel), sondern nur Kennungen, die der Kern vorher selbst ausgegeben hat.

**Tech Stack:** wie Phase 5 und 6. Neue Abhängigkeiten nur, wo der Plan sie nennt (Abschnitt "Entscheidungen"); jede mit Lizenzprüfung (GPL-3.0-verträglich) und, wenn sich `Cargo.lock` ändert, neu erzeugter Lizenzliste der App (`node scripts/licenses.mjs` in `apps/desktop`).

## Ausgangslage

- Branch `phase-8-ausbau` von `phase-7-ingame` (`659f26a`, Phase 7 noch nicht gemergt). Ledger unter `.superpowers/sdd/2026-12-06-phase-8-ausbau/`.
- Kern-API, auf die sich der Plan stützt: `instances::{instance_dir, load, list, create, update, delete, is_link, validate_name, INSTANCE_FILE}`, `paths::{join_relative, unique_temp, replace_file, write_atomic_sync, validate_id, is_windows_reserved}`, `runlock::is_running`, `content::install::refuse_running`, `content::book::{BOOK_FILE, list}`, `content::mrpack` (Muster für Archivgrenzen und Pfadprüfung), `game::Redactor` und `secret::REDACTED` (Schwärzung), `auth::minecraft` (Profilabruf mit injizierbarem Endpunkt), `download::{http_client, USER_AGENT, MAX_JSON_BYTES}`, `process::CancelFlag`, `progress::{Progress, ProgressSink}`, `Error` (erschöpfend in `apps/desktop/src-tauri/src/error.rs` abgebildet).
- Desktop: `recycle::move_to_recycle_bin`, Dateidialog-Muster `settings::java_choose` und `pack_choose`, i18n mit `de.json` und `en.json` (vollständig, durch `i18n.test.ts` geprüft).
- Nicht vorhanden: eine freigegebene Microsoft-Anmeldung. Die Mojang-Freigabe der Azure-App steht aus (PLAN 11, Stand Phase 2); jeder Aufruf der Minecraft-Dienste mit echtem Konto endet heute mit 403.

## Nicht in Phase 8 (nicht bauen)

Linux und macOS, Signatur, Auto-Update, Website, Security-Review vor v1.0 (alles Phase 9); empfohlene Server (PLAN 7, "S"); Instanz per Code teilen und Instanz-Sync (S); Screenshot-Galerie (S); Cosmetics-Backend (PLAN 13 Punkt 6, eigene Phase); Discord Rich Presence, Hell/Dunkel und Akzentfarbe, Resourcepacks und Shaderpacks, CurseForge-Modpacks und Export (Priorität 1, aber nicht in der Phasenzeile 8; eigener Plan); Offline-Konto für Nutzer mit gekauftem Konto (gehört zu Konten, eigener Plan nach der Mojang-Freigabe).

## Entscheidungen

Wo PLAN.md etwas offen lässt und es einen vernünftigen Standard gibt, gilt hier:

- **Backups als Zip-Archive unter `<Datenordner>/backups/<Instanz-Id>/backup-<Unix-Sekunden>[-n].zip`**, mit einem eigenen Eintrag `hengst-backup.json` (`format: 1`, Instanz-Id, Zeitpunkt, Dateizahl, Bytes). Grund: Zip ist mit der vorhandenen Abhängigkeit `zip` les- und schreibbar, mit Bordmitteln von Windows zu öffnen und braucht keinen neuen Code für Kompression. Der Ordner liegt neben `instances/`, damit ein Backup das Löschen der Instanz (Papierkorb) übersteht.
- **Ein Backup ist "nachweislich eigen"**, wenn es direkt in `backups/<id>/` liegt, kein Link ist, sein Name genau der Grammatik `backup-<Ziffern>[-<Ziffern>].zip` folgt und es ein Zip ist, dessen `hengst-backup.json` gültig ist und dieselbe Instanz-Id nennt. Nur solche Dateien werden gelistet, wiederhergestellt oder gelöscht. Grund: Anforderung "Löschen nur von Dateien, die nachweislich eigene Backups sind".
- **Was gesichert wird:** der ganze Instanzordner außer `.natives` (wird bei jedem Start neu erzeugt) und den Temp-Dateien des Launchers (`*.part`). Links und Reparse-Points werden nicht verfolgt, sondern übersprungen und im Ergebnis gezählt. Grund: Prism sichert ebenfalls den ganzen Ordner; geteilte Daten (`versions`, `libraries`, `assets`) liegen ohnehin außerhalb.
- **Grenzen für Backups (Anlegen und Wiederherstellen gleich):** höchstens 200.000 Einträge, je Eintrag höchstens 8 GiB, zusammen höchstens 64 GiB entpackt, ein Eintrag ab 1 MiB höchstens 1000-mal so groß wie gepackt. Ein frisch geschriebenes Backup durchläuft vor dem Umbenennen dieselbe Prüfung wie beim Wiederherstellen; was sie nicht besteht, wird nicht abgelegt. Grund: jedes Backup, das der Launcher anlegt, lässt sich auch wiederherstellen; große Welten bleiben möglich, ein Zip-Bomben-Archiv nicht.
- **Wiederherstellen ersetzt die ganze Instanz** (kein Zusammenführen): erst vollständige Prüfung des Archivs, dann Entpacken in einen frischen Ordner unter `<Datenordner>/tmp/` (gleiches Laufwerk wie `instances/`), dann zwei Umbenennungen (alter Ordner weg, neuer an seinen Platz, bei einem Fehler zurück). Der alte Ordner geht an einen `trash`-Callback (App: Papierkorb; CLI: endgültig löschen nach Rückfrage). Ein Backup stellt nur die Instanz wieder her, aus der es stammt. Grund: Zusammenführen hinterließe Dateien neuerer Mods neben alten Welten; ein Tausch ist atomar genug, um nie eine halbe Instanz zu zeigen.
- **Kein Backup und kein Wiederherstellen, solange das Spiel der Instanz läuft** (Run-Lock). Grund: Welt-Dateien sind offen, Windows sperrt geladene Jars.
- **Automatische Backups (Task 8.11):** nur in der App, nach einem Spielende, höchstens eines je Instanz und 24 Stunden, abschaltbar, standardmäßig aus; behalten werden die 5 neuesten automatischen, von Hand angelegte werden nie automatisch gelöscht. Grund: PLAN 7 "Welt-Backups mit Zeitplan"; ein Zeitplan ohne laufenden Launcher bräuchte einen Systemdienst, und während das Spiel läuft, sind die Welt-Dateien offen.
- **Crash-Analyse rein lokal und regelbasiert:** eine feste Regeltabelle im Kern (falsche Java-Version, fehlende Abhängigkeit, unverträgliche Mods, doppelte Mod, Mixin-Konflikt, zu wenig Arbeitsspeicher, Grafiktreiber, Absturz der JVM selbst), jede mit Ursache, Beleg (eine geschwärzte, gekürzte Zeile) und festem Hinweistext. Grund: PLAN 7 "bekannte Muster mit Klartext-Lösung"; keine Netzabfrage, keine Telemetrie (PLAN 8).
- **Quellen der Crash-Analyse:** der neueste Absturzbericht `crash-reports/crash-*.txt`, `logs/latest.log` und die neueste `hs_err_pid*.log` der Instanz. Gelesen werden höchstens 1 MiB vom Anfang eines Berichts und die letzten 4 MiB eines Logs. Dateinamen kommen nur aus der Ordnerliste, nie aus dem Inhalt.
- **Schwärzung der Crash-Analyse:** jede ausgegebene Zeile läuft durch `game::Redactor` (wenn der Aufrufer das Token kennt, etwa die App nach einem Lauf), danach durch eine allgemeine Schwärzung: Werte nach `--accessToken`, `token:<...>:` in alten Sitzungsargumenten, JWT-förmige Zeichenketten und der Benutzerordner (`C:\Users\<Name>`, auch der Wert von `USERPROFILE`) werden ersetzt. Grund: Logs anderer Launcher und der CLI sind ungeschwärzt (PLAN 8, "Die CLI schwärzt nichts").
- **Log-Upload zu mclo.gs (Task 8.6)** nur auf Klick, mit Vorschau des geschwärzten Textes und ausdrücklicher Bestätigung, höchstens 10 MiB, nur über `https://api.mclo.gs/1/log`. Grund: PLAN 2 Punkt 3 "Crash-Upload nur nach Klick"; Senden an Dritte ist unwiderruflich.
- **Import-Quellen in dieser Phase:** Prism Launcher und MultiMC (gleiches Format: `instance.cfg`, `mmc-pack.json`, Spielordner `minecraft/` oder `.minecraft/`), CurseForge-App (`minecraftinstance.json`), offizieller Launcher (ein Profil aus `launcher_profiles.json`) und ein beliebiger Spielordner mit von Hand angegebener Version und Loader ("Ordner"). Die Modrinth App wird über "Ordner" abgedeckt: ihre Profildaten liegen seit Version 0.8 in einer SQLite-Datenbank, für die eine neue Abhängigkeit nötig wäre, und die Datenbank enthält auch Kontodaten.
- **Was der Import übernimmt:** Name, Spielversion, Loader mit Version, Arbeitsspeicher (nur `-Xmx` bzw. `MaxMemAlloc`, geprüft auf 512 bis 65536 MB) und die Dateien des Spielordners. Nicht übernommen: Java-Pfad (fremde ausführbare Datei), alle übrigen JVM-Argumente (die Instanz hat dafür kein Feld; die Vorschau nennt, was wegfällt), Spielzeit, Gruppen, Symbole. Grund: Anforderung "JVM-Argumente aus fremden Profilen nicht ungeprüft übernehmen"; ein Feld für freie JVM-Argumente gibt es erst, wenn eine Prüfregel dafür feststeht.
- **Der Import kopiert, er verschiebt nie** und schreibt nichts in den Quellordner. Grund: der andere Launcher bleibt benutzbar; ein Fehler kann nichts beim Nutzer zerstören.
- **Was der Import nie liest oder kopiert:** auf oberster Ebene des Spielordners `versions`, `libraries`, `assets`, `runtime`, `natives`, `.natives`, `logs`, `crash-reports`, `instance.json`, `hengst-content.json`, jede Datei, deren Name mit `launcher_` beginnt, und in jeder Tiefe jede Datei, deren Name `account`, `credential`, `token` oder `msa` enthält (ohne Beachtung der Groß- und Kleinschreibung). Kontodateien anderer Launcher (`accounts.json` von Prism, `launcher_accounts*.json` und `launcher_msa_credentials*` des offiziellen Launchers) werden nie geöffnet. `launcher_profiles.json` ist keine Kontodatei, enthielt aber in sehr alten Versionen einen Block `authenticationDatabase`: er wird beim Lesen nicht ausgewertet (nur `profiles` wird deserialisiert), nie gespeichert und nie ausgegeben. Logs und Absturzberichte bleiben draußen, weil Logs anderer Launcher Tokens im Klartext enthalten können.
- **Grenzen des Imports:** wie bei Backups (200.000 Dateien, 8 GiB je Datei, 64 GiB zusammen), gezählt an den tatsächlich gelesenen Bytes. Metadatendateien (`instance.cfg`, `mmc-pack.json`, `minecraftinstance.json`, `launcher_profiles.json`) höchstens 1 MiB.
- **Serverliste:** je Instanz ihre eigene `servers.dat` (das Spiel liest sie, NBT unkomprimiert), dazu Favoriten des Launchers in `<Datenordner>/servers.json`, die beim Quick-Join in die `servers.dat` der Instanz übernommen werden. Ping über das Server-List-Ping-Protokoll (ab 1.7) mit Rückfall auf den alten Ping (bis 1.6), SRV-Auflösung `_minecraft._tcp` über `DnsQuery_W` aus `windows-sys` (neues Feature `Win32_NetworkManagement_Dns`, keine neue Crate). Quick-Join: `--quickPlayMultiplayer host:port` ab 1.20, sonst `--server`/`--port`. Grund: PLAN 7 "Serverliste mit Ping und Spielerzahl, Quick-Join, Favoriten".
- **Skins und Capes** über die offizielle API von `api.minecraftservices.com` (`GET /minecraft/profile`, `POST /minecraft/profile/skins` als Multipart mit `variant` classic oder slim, `DELETE /minecraft/profile/skins/active`, `PUT` und `DELETE /minecraft/profile/capes/active`), Endpunkt injizierbar wie `auth::minecraft`. Eine Skin-Datei muss ein PNG von 64 × 64 oder 64 × 32 Pixeln und höchstens 24 KiB sein; geprüft wird der PNG-Kopf (Signatur, IHDR), ohne Bildbibliothek. Grund: PLAN 7 "offizielle Mojang-API".
- **Deep Links:** eigenes Schema `hengst://` (Instanz öffnen, Mod oder Modpack von Modrinth installieren, Server beitreten), registriert vom Installer unter `HKCU\Software\Classes\hengst`. `modrinth://` nur als Schalter in den Einstellungen, standardmäßig aus, und nur, wenn kein anderes Programm das Schema schon besitzt. Jeder Link führt nur zu einer Bestätigung in der App, nie direkt zu einem Download oder Start. Grund: PLAN 7 nennt beide Schemata; `modrinth://` gehört der Modrinth App, ein stilles Übernehmen bräche sie beim Nutzer.
- **i18n:** Deutsch und Englisch bleiben vollständig und Pflicht. Weitere Sprachen kommen als zusätzliche JSON-Dateien mit Rückfall auf Englisch für fehlende Schlüssel; eine Prüfung im Test stellt sicher, dass keine zusätzliche Sprache Schlüssel enthält, die es in Englisch nicht gibt, und dass Platzhalter übereinstimmen. Die CLI bleibt englisch. Welche Plattform (Weblate oder Crowdin) siehe "Offene Fragen".
- **Arbeitsweise (Inhaberentscheidung "schlanker Ablauf" ab Phase 5):** keine Reviewer je Task. Jeder Task: Tests zuerst (Red-Run festhalten), Umsetzung, Gates, Commit. Ein frischer Prüfer nur bei "Sicherheitsprüfung: ja"; er liest den Diff des Tasks und meldet Funde mit Datei, Zeile und Pfad vom Eingang bis zur Auswirkung.

## Global Constraints

- Alle Regeln aus `CLAUDE.md` und den Plänen der Phasen 4 bis 6 (Abschnitt Global Constraints) gelten weiter, insbesondere: keine Tokens in Logs, DTOs, Fehlertexten; Commands nur in `command_list.rs`, mit `capabilities/main.json` und `src/ipc/client.ts` im selben Commit; `bindings_are_current`; neue DTOs in `tests/no_tokens.rs`; UI-Texte nur über i18n, Deutsch und Englisch vollständig nach DESIGN.md 12; keine Emojis; "Minecraft" nie im Produktnamen und nicht in UI- oder CLI-Texten (Ausnahme: der Hinweis "Not an official Minecraft product").
- Fehlertexte des Kerns sind feste Texte und zitieren nie Dateiinhalte (serde-Meldungen zitieren Inhalt).
- Jeder relative Pfad aus einem Archiv oder einer fremden Datei geht durch `paths::join_relative`; Links und Reparse-Points werden beim Lesen nie verfolgt (`instances::is_link` auf `symlink_metadata`), beim Schreiben entstehen keine Links, Ziele entstehen mit `create_new`-Semantik in frisch angelegten Ordnern.
- Alle Basis-URLs injizierbar; Tests nur gegen wiremock bzw. `hengst-mock`, nie gegen echte Dienste.
- Gates je Task (Rust): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features -j 6 -- -D warnings`, `cargo test --workspace --all-features -j 6` (`-j 3`, wenn ein Spiel läuft). Gates je Task (Frontend): `pnpm -C apps/desktop typecheck`, `test`, `format:check`, `build`. Build-Ausgabe nie auf C: (lokale `.cargo/config.toml`, nicht im Repo).
- Commits auf Englisch, Dateien namentlich stagen, Abschlusszeile `Co-Authored-By`. Push auf `phase-8-ausbau`; kein PR, kein Tag, kein Versionssprung in dieser Phase ohne Auftrag.

## Dateistruktur

```
crates/hengst-core/src/
  backup.rs, backup/tests.rs        Backups anlegen, listen, wiederherstellen, löschen (8.1)
  crash.rs, crash/tests.rs          Crash-Analyse und allgemeine Schwärzung (8.2)
  import/mod.rs, import/tests.rs    Import aus Prism/MultiMC, CurseForge-App, offiziellem Launcher, Ordner (8.3)
  servers/{mod.rs,nbt.rs,ping.rs,srv.rs}   servers.dat, Favoriten, Ping, SRV (8.7)
  auth/skins.rs                     Profil, Skin hochladen, Cape wählen (8.9)
  deeplink.rs                       Parser für hengst:// und modrinth:// (8.10)
  error.rs                          + Varianten der Teilbereiche
apps/cli/src/main.rs                + hengst backup|crash|import (8.1 bis 8.3), server (8.7), skin (8.9)
apps/desktop/src-tauri/src/
  commands/{backups,crash,import,servers,skins}.rs, dto/*   (8.4, 8.5, 8.8, 8.9)
  deeplink.rs                                               (8.10)
apps/desktop/src/features/{backups,crash,import,servers,skins}/*
apps/desktop/src/i18n/*                                     (8.12)
```

---

### Task 8.1: Backups im Kern und in der CLI

**Sicherheitsprüfung: ja.** Der Prüfer liest `backup.rs` und prüft: kein Archiv-Eintrag landet außerhalb des Zielordners (`..`, absolute Pfade, Laufwerks- und UNC-Pfade, Backslashes, `:` und damit alternative Datenströme, reservierte Gerätenamen, doppelte Namen ohne Beachtung der Groß- und Kleinschreibung); Link-Einträge im Archiv werden abgelehnt, Links im Instanzordner beim Sichern nicht verfolgt; die Grenzen gelten für das Verzeichnis des Zips und für die tatsächlich gelesenen Bytes; Wiederherstellen schreibt nur in einen frischen Ordner unter `tmp/` und tauscht erst nach vollständiger Prüfung und vollständigem Entpacken; der Tausch betrifft nur die gewählte Instanz; Löschen und Wiederherstellen nehmen nur nachweislich eigene Backups; ein laufendes Spiel blockiert.

**Files:**
- Create: `crates/hengst-core/src/backup.rs`, `crates/hengst-core/src/backup/tests.rs`
- Modify: `crates/hengst-core/src/lib.rs` (`pub mod backup`), `error.rs` (`BackupInvalid(String)`, `BackupTooLarge`, `BackupNotFound { name }`), `instances.rs` (`lock_existing` für die Crate sichtbar), `apps/desktop/src-tauri/src/error.rs` (Abbildung, vorerst `Internal`, Tabellenzeilen), `apps/cli/src/main.rs`

**Verhalten:**
- `create(paths, id, now, cancel) -> BackupInfo`: Instanzsperre, Run-Lock prüfen, Ordner rekursiv ohne Linkverfolgung lesen, Zip in eine Temp-Datei neben dem Ziel schreiben, die Temp-Datei mit derselben Prüfung wie beim Wiederherstellen lesen, dann ohne Überschreiben an den endgültigen Namen legen.
- `list(paths, id) -> Vec<BackupInfo>` (neueste zuerst; nur nachweislich eigene; andere Dateien im Ordner werden übersprungen).
- `restore(paths, id, name, trash, cancel)`: Instanzsperre, Run-Lock, Eigentum, vollständige Prüfung (Grenzen, Pfade, Links, Manifest passt zu Instanz und Inhalt, `instance.json` vorhanden und nicht aus einem neueren Format), Entpacken in `tmp/restore-<id>-<pid>-<n>`, Run-Lock erneut prüfen, Tausch, alter Ordner an `trash`. Jeder Fehler vor dem Tausch lässt die Instanz unverändert und entfernt den Temp-Ordner.
- `delete(paths, id, name)`: nur nachweislich eigene Backups, nur die eine Datei.
- CLI: `hengst backup create <instance>`, `hengst backup list <instance>`, `hengst backup restore <instance> <name> [--yes]`, `hengst backup delete <instance> <name> [--yes]`.

**Tests zuerst** (`backup/tests.rs`, Temp-Ordner, gebaute Zips):
- `create_then_list_then_restore_round_trip`, `create_skips_natives_and_temp_files`, `create_does_not_follow_links` (Junction im Instanzordner)
- `restore_refuses_traversal_absolute_drive_unc_backslash_and_ads_entries`, `restore_refuses_link_entries`, `restore_refuses_duplicate_names_in_any_case`
- `restore_refuses_too_many_entries_too_large_entry_too_large_total_and_bombs`, `restore_counts_real_bytes_not_the_declared_size`
- `restore_refuses_a_backup_of_another_instance`, `restore_refuses_missing_or_too_new_instance_json`
- `a_failed_restore_leaves_the_instance_untouched_and_no_temp_folder`, `restore_replaces_the_whole_folder_and_hands_the_old_one_to_trash`
- `delete_refuses_foreign_files_links_and_odd_names`, `list_skips_foreign_files`
- `running_instance_blocks_create_and_restore` (Windows, gehaltener Run-Lock)

**Prüfung:** Rust-Gates. CLI gegen einen Temp-Datenordner auf D: mit `--home`.

---

### Task 8.2: Crash-Analyse im Kern und in der CLI

**Sicherheitsprüfung: ja.** Der Prüfer prüft: Größengrenzen beim Lesen, keine Zeile aus einem Log wird als Pfad, Befehl oder URL verwendet, Dateien werden nur aus der Ordnerliste gewählt und nicht über Links gelesen, jede ausgegebene Zeile ist geschwärzt (Token, Sitzungsargument, JWT, Benutzerordner) und gekürzt, Steuerzeichen werden entfernt.

**Files:**
- Create: `crates/hengst-core/src/crash.rs`, `crates/hengst-core/src/crash/tests.rs`
- Modify: `lib.rs`, `game.rs` (`Redactor` für `crash` nutzbar, ohne die API nach außen zu öffnen), `apps/cli/src/main.rs`

**Verhalten:**
- `analyze_text(text) -> Vec<Finding>`: Regeltabelle, je Ursache höchstens ein Fund, Reihenfolge nach Gewicht (Java vor Abhängigkeit vor Mixin vor Speicher vor Treiber vor unbekannt).
- `analyze(paths, id, secrets) -> Report`: Quellen wählen (siehe Entscheidungen), lesen mit Grenzen, Funde zusammenführen, Belege schwärzen.
- `Cause::hint()` liefert einen festen englischen Hinweis für die CLI; die App übersetzt die Ursache über i18n-Schlüssel (Task 8.5).
- CLI: `hengst crash <instance>`.

**Tests zuerst:** je Regel ein Ausschnitt aus einem echten Log-Format (Fabric, Forge, NeoForge, Vanilla, JVM): `wrong_java_names_the_needed_version`, `fabric_missing_dependency_names_the_mods`, `forge_missing_mods_names_the_mods`, `mixin_conflict_names_the_config`, `out_of_memory`, `graphics_driver`, `duplicate_mod`, `jvm_crash_file`, `unknown_crash_keeps_the_description`; dazu `evidence_is_redacted_for_tokens_sessions_jwts_and_user_paths`, `evidence_is_cut_and_has_no_control_characters`, `large_logs_are_read_from_the_end_only`, `links_are_not_read`, `newest_crash_report_wins`.

**Prüfung:** Rust-Gates. CLI gegen einen Temp-Datenordner mit Beispieldateien.

---

### Task 8.3: Import aus anderen Launchern im Kern und in der CLI

**Sicherheitsprüfung: ja.** Der Prüfer prüft: der Quellordner wird nur gelesen, nie beschrieben; Links und Reparse-Points werden nicht verfolgt; Kontodateien werden nie geöffnet (Prüfung über die Ausschlussliste vor jedem `open`); Grenzen für Metadaten, Dateizahl, Einzel- und Gesamtgröße an den gelesenen Bytes; Zielpfade nur über `join_relative` in die frisch angelegte Instanz, keine Überschreibung der Dateien des Launchers; nichts aus der Quelle wird ausgeführt; JVM-Argumente und Java-Pfad werden nicht übernommen, Speicher nur im erlaubten Bereich; `gameDir` aus `launcher_profiles.json` muss ein absoluter lokaler Ordner sein (kein UNC- oder Gerätepfad, kein Link); bei einem Fehler geht die neue Instanz an `trash`.

**Files:**
- Create: `crates/hengst-core/src/import/mod.rs`, `crates/hengst-core/src/import/tests.rs`
- Modify: `lib.rs`, `error.rs` (`ImportInvalid(String)`, `ImportTooLarge`), `apps/desktop/src-tauri/src/error.rs`, `apps/cli/src/main.rs`

**Verhalten:**
- `Source::{Prism(dir), CurseForge(dir), Official { dir, profile }, Folder { dir, game, loader }}`, `detect(dir) -> Option<Format>`.
- `preview(&Source) -> ImportPreview` (Name, Spielversion, Loader, Speicher, Spielordner, Dateien, Bytes, übersprungene Einträge mit Grund, weggefallene Einstellungen).
- `official_profiles(dir) -> Vec<OfficialProfile>` für die Auswahl.
- `import(paths, &Source, &ImportPreview, trash, cancel, now) -> Instance`: liest die Quelle erneut und lehnt ab, wenn sie nicht mehr zur Vorschau passt; legt die Instanz über `instances::create` an, kopiert, setzt den Speicher über `instances::update`.
- Loader-Zuordnung: Prism-UIDs `net.fabricmc.fabric-loader` (mit `net.legacyfabric.intermediary` Legacy Fabric), `org.quiltmc.quilt-loader`, `net.minecraftforge`, `net.neoforged`; CurseForge `baseModLoader.name` (`forge-…`, `neoforge-…`, `fabric-<v>-<game>`, `quilt-<v>-<game>`); offizieller Launcher `lastVersionId` (`fabric-loader-<v>-<game>`, `quilt-loader-<v>-<game>`, `<game>-forge-<v>`, `neoforge-<v>` mit Spielversion aus der NeoForge-Nummer, sonst Vanilla). Was sich nicht eindeutig lesen lässt, wird abgelehnt mit dem Hinweis auf den Ordner-Import.
- CLI: `hengst import <dir> [--format auto|prism|curseforge|official|folder] [--profile <name>] [--game <v>] [--loader <k>] [--loader-version <v>] [--yes]`, ohne `--yes` mit Vorschau und Rückfrage.

**Tests zuerst:** `prism_instance_is_read_with_loader_memory_and_game_dir`, `multimc_dot_minecraft_folder_is_found`, `curseforge_loader_names_are_parsed`, `official_profile_versions_are_parsed`, `official_latest_release_profile_is_refused`, `official_auth_database_is_never_kept`, `account_and_launcher_files_are_never_copied`, `logs_and_crash_reports_are_not_copied`, `links_in_the_source_are_not_followed`, `jvm_args_and_java_path_are_dropped_and_named`, `memory_out_of_range_is_dropped`, `oversized_metadata_is_refused`, `too_many_files_and_too_large_files_are_refused`, `unc_and_relative_game_dirs_are_refused`, `the_source_is_never_written`, `a_changed_source_is_refused`, `a_failed_import_trashes_the_new_instance`, `protected_names_are_not_copied`.

**Prüfung:** Rust-Gates. CLI gegen nachgebaute Quellordner unter einem Temp-Ordner auf D:.

---

### Task 8.4: Backups in der App

**Files:** `apps/desktop/src-tauri/src/commands/backups.rs`, `dto/backups.rs`, `command_list.rs`, `capabilities/main.json`, `src/ipc/client.ts`, Bindings, `apps/desktop/src/features/backups/*`, `i18n/{de,en}.json`, E2E-Spec `backups.e2e.ts`.

**Verhalten:** In der Instanzliste je Instanz "Sicherungen" (Liste mit Datum, Größe, Dateizahl; "Jetzt sichern", "Wiederherstellen" mit Bestätigung, die sagt, dass der aktuelle Stand in den Papierkorb geht, "Löschen" mit Bestätigung). Fortschritt und Abbrechen beim Anlegen. Die Web-Ansicht kennt Backups nur über Instanz-Id und Backup-Namen.

**Tests:** Vitest für Dialoge und Zustände, `bindings_are_current`, `no_tokens`, E2E gegen `hengst-mock` und `fake-java`.

**Prüfung:** Gates; Sicht- und Funktionsprüfung **nur im Fenster** (agentfenster): Anlegen, Wiederherstellen, Löschen, laufendes Spiel blockiert, Darstellung 960 × 600 und 1366 × 768, Deutsch und Englisch.

---

### Task 8.5: Crash-Analyse in der App

**Files:** `commands/crash.rs`, `dto/crash.rs`, `play.rs` (nach einem unerwarteten Ende die Analyse mit dem Redactor des Laufs), `features/crash/*`, i18n.

**Verhalten:** Die Meldung "Das Spiel wurde unerwartet beendet" bekommt "Ursache anzeigen": Ursache, Hinweis, Beleg, Quelle (nur Dateiname), Knopf "Logdatei öffnen" (vorhandener Weg über `open.rs`). Ursachen werden über i18n-Schlüssel übersetzt, nicht über die englischen Hinweise des Kerns.

**Prüfung:** Gates; im Fenster mit `fake-java`, das einen Absturzbericht schreibt.

---

### Task 8.6: Log-Upload zu mclo.gs

**Sicherheitsprüfung: ja** (Senden an Dritte). Files: `crates/hengst-core/src/crash/upload.rs`, `commands/crash.rs`, `features/crash/*`.

**Verhalten:** Vorschau des geschwärzten Textes, Bestätigung mit dem Namen des Dienstes, Upload nur über HTTPS an den festen Endpunkt, Link zum Ergebnis über `open_url` mit geprüfter URL unter `https://mclo.gs/`. Kein automatischer Upload, kein Upload aus der CLI ohne `--yes` und Vorschau.

**Tests:** wiremock (Endpunkt injizierbar), `upload_sends_only_redacted_text`, `upload_is_refused_over_10_mib`.

**Prüfung:** Gates. Ein echter Upload nur nach ausdrücklichem Ja des Inhabers (unwiderruflich, öffentlich).

---

### Task 8.7: Serverliste, Ping und Quick-Join im Kern und in der CLI

**Sicherheitsprüfung: ja.** Der Prüfer prüft: `servers.dat` wird mit Größen- und Tiefengrenzen gelesen (NBT höchstens 1 MiB, Tiefe 16, Listen höchstens 1000 Einträge) und atomar geschrieben, unbekannte Felder bleiben erhalten; Ping mit Zeitgrenzen (Verbindung 5 s, Antwort 5 s), Antwort höchstens 256 KiB, VarInts begrenzt; MOTD wird als Text behandelt (Formatcodes entfernt, Steuerzeichen raus, Länge begrenzt); das Favicon nur als `data:image/png;base64,` mit gültiger PNG-Signatur und höchstens 64 KiB; Adressen aus fremden Listen werden nie als Pfad oder Befehl verwendet; Quick-Join-Argumente sind getrennte Argumente, keine Zeichenkette für eine Shell.

**Files:** `crates/hengst-core/src/servers/{mod.rs,nbt.rs,ping.rs,srv.rs}`, `launch.rs` (Quick-Join), `Cargo.toml` (`windows-sys` Feature `Win32_NetworkManagement_Dns`), CLI `hengst server list|add|remove|ping`, `hengst launch --join <host[:port]>`.

**Tests:** NBT-Rundreise mit erhaltenen Feldern, kaputte und zu tiefe NBT, Ping gegen einen lokalen TCP-Mock (neues und altes Protokoll, zu große Antwort, Zeitüberschreitung, kaputte VarInts), SRV-Auswertung mit gemockter Antwort, Quick-Join-Argumente je Versionsbereich.

**Prüfung:** Gates. Echter Ping gegen einen lokalen Testserver (Memory "EULA Testserver": lokaler Server mit `eula=true` erlaubt); Quick-Join mit dem Entwicklungskonto nur gegen einen lokalen Server im Offline-Modus. Beitritt zu Online-Servern **nur mit echtem Konto** prüfbar.

---

### Task 8.8: Serverliste in der App

**Files:** `commands/servers.rs`, `dto/servers.rs`, `features/servers/*`, i18n, E2E `servers.e2e.ts` (Ping gegen einen TCP-Mock aus `hengst-testkit`).

**Verhalten:** Ansicht "Server" je Instanz (Liste aus `servers.dat` plus Favoriten), Ping beim Öffnen und auf Knopfdruck, Spielerzahl, Version, MOTD als Klartext, Favicon nur aus der geprüften PNG-Antwort (CSP erlaubt `data:`), "Beitreten" startet die Instanz mit Quick-Join.

**Prüfung:** Gates; **nur im Fenster** prüfbar: Darstellung, Ping-Zustände, Start mit Quick-Join (lokaler Testserver).

---

### Task 8.9: Skins und Capes

**Sicherheitsprüfung: ja.** Der Prüfer prüft: das Token geht nur im Authorization-Header an den injizierten Dienst, nie in URL, Log, Fehlertext oder DTO; Skin-Dateien werden vor dem Upload geprüft (PNG-Signatur, IHDR, Maße, Größe) und nur aus dem Dateidialog des Kerns gelesen; Antworten mit Größengrenze; Skin- und Cape-URLs aus der Profilantwort werden nur angezeigt, wenn sie unter `https://textures.minecraft.net/` liegen.

**Files:** `crates/hengst-core/src/auth/skins.rs`, `crates/hengst-testkit/src/auth.rs` (Mock-Antworten für Skins und Capes), CLI `hengst skin show|set|reset`, `hengst cape list|use|hide`, App `commands/skins.rs`, `features/skins/*`.

**Tests:** wiremock und `hengst-mock`: Profil mit Skins und Capes, Upload als Multipart mit `variant`, Ablehnung falscher Bilder, Cape setzen und verbergen, 401 führt zu "Neu anmelden nötig", 429 zu `RateLimited`.

**Prüfung:** Gates. **Heute nicht echt prüfbar:** Skin-Upload und Cape-Wahl lassen sich nur gegen gemockte Antworten testen, weil es keine freigegebene Microsoft-Anmeldung gibt (Mojang-Freigabe der Azure-App steht aus). Die echte Prüfung (Upload, Wechsel classic/slim, Cape setzen und verbergen, Anzeige im Spiel) braucht ein echtes Konto nach der Freigabe und geschieht dann im Fenster.

---

### Task 8.10: Deep Links

**Sicherheitsprüfung: ja.** Der Prüfer prüft: der Parser nimmt nur die festen Aktionen an (`hengst://instance/<id>`, `hengst://install/modrinth/<project>[/<version>]`, `hengst://modpack/modrinth/<project>/<version>`, `hengst://join/<host>[:<port>]`, bei eingeschaltetem Schalter `modrinth://mod/<slug>` und `modrinth://modpack/<slug>`), Kennungen durch `check_remote_id` bzw. `validate_id`, Hosts als Hostname oder IP ohne Benutzerinfo; jeder Link öffnet nur eine Bestätigung in der App; die Registrierung schreibt nur unter `HKCU\Software\Classes\hengst` und übernimmt `modrinth` nie, wenn es einem anderen Programm gehört; ein zweiter App-Start reicht den Link an die laufende Instanz weiter (Single-Instance) und wird sonst verworfen.

**Files:** `crates/hengst-core/src/deeplink.rs`, `apps/desktop/src-tauri/src/deeplink.rs`, `tauri.conf.json` (Plugin `tauri-plugin-deep-link` und `tauri-plugin-single-instance`, Lizenzen MIT/Apache-2.0 prüfen), Installer-Einstellungen, Einstellungen "Modrinth-Links öffnen".

**Tests:** Parser-Tabelle mit gültigen und bösartigen Links (Pfadanteile mit `..`, Prozentkodierung, überlange Links, unbekannte Aktionen, Benutzerinfo, Steuerzeichen).

**Prüfung:** Gates. **Nur im Fenster und am echten System** prüfbar: Registrierung durch den Installer, Klick auf einen Link im Browser, Weiterreichen an die laufende App. Die Registrierung ändert die Registry des Nutzers und gehört deshalb in einen Lauf mit Zustimmung des Inhabers, nicht in automatisierte Tests.

---

### Task 8.11: Automatische Backups

**Files:** `crates/hengst-core/src/backup.rs` (Kennzeichen "automatisch" im Manifest, Aufräumen der automatischen), `apps/desktop/src-tauri/src/play.rs` (nach Spielende), Einstellungen.

**Tests:** Aufräumen behält die 5 neuesten automatischen und alle von Hand angelegten; höchstens ein automatisches je 24 Stunden; ein fehlgeschlagenes automatisches Backup meldet sich, ohne das Spielende zu stören.

**Prüfung:** Gates; im Fenster mit `fake-java`.

---

### Task 8.12: i18n-Ausbau

**Files:** `apps/desktop/src/i18n/index.ts` (Rückfall auf Englisch, Sprachliste aus vorhandenen Dateien), `i18n.test.ts` (Schlüssel- und Platzhalterprüfung für jede Sprache), Einstellungen (Sprachauswahl aus der Liste), `CONTRIBUTING.md` (wie man übersetzt).

**Tests:** Vitest: Platzhalter stimmen überein, keine überzähligen Schlüssel, fehlende Schlüssel fallen auf Englisch zurück.

**Prüfung:** Gates; im Fenster: Sprachwechsel mit einer Testsprache, abgeschnittene Texte bei 960 × 600.

---

## Reihenfolge und Parallelität

1. Kern und CLI ohne Konto, nacheinander in einem Worktree (sie berühren alle `error.rs` und die Fehlerabbildung der App): **8.1 Backups**, **8.2 Crash-Analyse**, **8.3 Import**.
2. Danach parallel möglich (je eigener Worktree und eigener Build-Ordner, höchstens zwei Schreiber gleichzeitig): **8.7 Server (Kern, CLI)** und **8.12 i18n**; **8.9 Skins (Kern, CLI)** gegen Mocks.
3. App-Teile nacheinander, weil sie `command_list.rs`, `capabilities/main.json`, `client.ts` und die Bindings teilen: **8.4**, **8.5**, **8.8**, Skins-App aus **8.9**.
4. **8.6 Upload**, **8.10 Deep Links**, **8.11 automatische Backups** zum Schluss (8.10 braucht den Installer, 8.11 baut auf 8.4 auf).
5. E2E-Lauf über alle Specs dreimal grün, Sicht- und Funktionsprüfung im Fenster, Stand in `docs/PLAN.md` nachtragen.

## Was nur im Fenster oder nur mit echtem Konto prüfbar ist

- **Nur im Fenster (agentfenster):** alle Ansichten und Dialoge der Tasks 8.4, 8.5, 8.8, 8.9 (App-Teil), 8.11, 8.12; Darstellung bei 960 × 600 und 1366 × 768 in beiden Sprachen; Deep Links aus dem Browser; der Windows-Dateidialog für Skin und Import.
- **Nur mit echtem Konto (nach der Mojang-Freigabe):** Skin hochladen, zurücksetzen, Modell wechseln, Cape wählen und verbergen (heute nur gegen Mocks), Beitritt zu Servern im Online-Modus, Anzeige des eigenen Skins im Spiel. Bis dahin gelten diese Teile als "gegen Mocks getestet, nicht echt geprüft".
- **Nur mit Zustimmung des Inhabers:** echter Upload zu mclo.gs (öffentlich, unwiderruflich), Registrierung der URL-Schemata im echten Benutzerprofil.

## Sicherheitsanforderungen je Teilbereich (Zusammenfassung)

| Teilbereich | Eingang (nicht vertrauenswürdig) | Anforderungen |
|---|---|---|
| Backups | Zip-Archive in `backups/`, Instanzordner | Pfadregeln (`join_relative`), keine Links, Grenzen für Dateizahl, Einzel- und Gesamtgröße und Kompressionsrate, Prüfung vor jedem Schreiben, Temp-Ordner auf demselben Laufwerk und Tausch, nur eigene Backups löschen, Run-Lock |
| Crash-Analyse | Logs, Absturzberichte, JVM-Absturzdateien | Lesegrenzen, nichts als Pfad oder Befehl verwenden, Schwärzung (Token, Sitzung, JWT, Benutzerordner), Kürzen, Steuerzeichen raus |
| Upload | geschwärzter Text | nur auf Klick mit Vorschau, fester Endpunkt, Größengrenze |
| Import | fremde Ordner, Metadaten, `launcher_profiles.json` | nur lesen, keine Links, Kontodateien nie öffnen, Ausschlussliste, Grenzen, keine Ausführung, keine JVM-Argumente und kein Java-Pfad, Speicher im Bereich, nur lokale absolute Spielordner |
| Server | `servers.dat`, Antworten fremder Server, DNS | NBT-Grenzen, Zeitgrenzen, Antwortgrenzen, MOTD als Text, Favicon geprüft, Argumente ohne Shell |
| Skins | Bilddatei, Profilantwort | Token nur im Header, PNG-Prüfung, Antwortgrenzen, nur Texturen von `textures.minecraft.net` anzeigen |
| Deep Links | URL aus dem Browser | feste Aktionen, geprüfte Kennungen, nur Bestätigung, `modrinth://` nur auf Wunsch und ohne fremdes Schema zu übernehmen |
| i18n | Übersetzungsdateien von Mitwirkenden | keine HTML-Interpolation (React escapt), Platzhalterprüfung im Test |

## Offene Fragen an den Inhaber

Hier wird nicht gebaut, bis eine Antwort da ist.

1. **3D-Skin-Vorschau gegen DESIGN.md:** PLAN 7 nennt "Skin-Vorschau 3D", DESIGN.md (Zeilen 26 und 1060) verbietet Skin-Renders und Spielgrafik in der Oberfläche. Soll die Skin-Ansicht eine 3D-Vorschau des eigenen Skins zeigen (Ausnahme von DESIGN.md, neue Frontend-Abhängigkeit, etwa `skinview3d`, MIT), oder nur Dateiname, Modell (classic/slim) und eine flache Abbildung der Textur?
2. **Übersetzungsplattform:** Weblate (Hosted Libre für Open Source, kostenlos) oder Crowdin (kostenlos für Open Source, eigenes Konto)? Beides braucht ein Konto des Inhabers; bis dahin kommen weitere Sprachen nur als Pull Request mit JSON-Datei.
3. **mclo.gs als Dienst:** Der Upload sendet Logs an einen Dienst Dritter (Betreiber Aternos GmbH, Deutschland). Soll er in v0.9 enthalten sein, und muss die Datenschutzerklärung der künftigen Projektseite ihn nennen (legal-at)?
4. **`modrinth://` überhaupt anbieten?** Der Plan baut es als Schalter, standardmäßig aus. Falls Modrinth das Übernehmen ihres Schemas durch Dritte nicht wünscht, entfällt es ganz.

### Entscheidungen des Koordinators (06.12.2026)

- **Skin-Vorschau (Frage 1):** flach in 2D, Vorder- und Rückseite, keine 3D-Renders und keine neue Frontend-Abhängigkeit. Grund: DESIGN.md verbietet Skin-Renders in der Oberfläche.
- **Log-Upload zu mclo.gs (Frage 3, Task 8.6):** nicht in Phase 8. Der Absturzbericht lässt sich stattdessen geschwärzt in eine Datei exportieren. Grund: der Datenschutz beim Senden an einen Dritten ist ungeklärt.
- **Deep Links (Frage 4, Task 8.10):** `hengst://` und `modrinth://` sind auf Phase 9 verschoben, zusammen mit dem Installer; in Phase 8 wird dazu nichts gebaut. Grund: das Registrieren eines Protokolls ist ein Eingriff in die Windows-Registry und gehört zum Installer.
- **Übersetzungsplattform (Frage 2):** vertagt. In Phase 8 nur die technische Grundlage (alle Texte über die Sprachdateien, Prüfung auf fehlende Schlüssel). Grund: beide Plattformen brauchen ein Konto des Inhabers, die Grundlage ist davon unabhängig.

---

## Stand der Umsetzung

Wird beim Abschluss der Tasks nachgetragen (Commits, Testzahlen, was echt geprüft ist).
