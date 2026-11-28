# Hengst Client Phase 5 (Inhalte: Modrinth, CurseForge, .mrpack) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** v0.2. Die Desktop-App sucht Mods gemeinsam auf Modrinth und CurseForge (Filter Spielversion, Loader, Kategorie), installiert sie mit Abhängigkeiten in eine Instanz, aktiviert, deaktiviert und entfernt sie, prüft Updates und spielt sie gesammelt ein, und legt aus einer `.mrpack`-Datei eine startbare Instanz an. Grundlage: `docs/PLAN.md` Abschnitt 11 (Zeile "5 Inhalte"), Abschnitt 7 (M-Punkte unter "Inhalte" und "Modpacks", dazu "Updates prüfen und gesammelt einspielen"), Abschnitt 8 (Hash-Prüfung, Herkunft, CurseForge-Key), Abschnitt 9 (CurseForge- und Modrinth-Regeln), Abschnitt 10 (Tests).

**Architecture:** Neues Kernmodul `crates/hengst-core/src/content/` mit einer gemeinsamen Anbieter-Schnittstelle (Modrinth, CurseForge), einem Installationsbuch je Instanz und dem `.mrpack`-Import. Die Desktop-Crate bekommt eine dünne Command-Schicht wie in Phase 4 (DTOs, `ts-rs`-Bindings, `command_list.rs`), die Oberfläche eine neue Ansicht "Inhalte". Alle Netzaufrufe laufen im Kern; die Web-Ansicht bekommt nur DTOs.

**Tech Stack:** wie Phase 4 (Plan `2026-11-21-phase-4-desktop-mvp.md`, Abschnitt Tech Stack). Neue Kern-Abhängigkeiten: keine, wenn möglich (`reqwest`, `serde_json`, `sha1`, `sha2`, `zip`, `md-5` sind schon da). CurseForge-Fingerprints (MurmurHash2) werden nicht gebraucht, siehe Entscheidungen.

## Ausgangslage

- Branch `phase-5-content` von `origin/main` (`1a4b2a4`, Phase 4 gemergt). Ledger unter `.superpowers/sdd/2026-11-28-phase-5-content/`.
- Kern-API, auf die sich der Plan stützt: `download::{http_client, USER_AGENT}` und `Downloader` (paralleles Laden mit SHA-1-Prüfung, Wiederholung, https-only-Weiterleitungen, Größengrenzen `MAX_JSON_BYTES`, `MAX_FILE_BYTES`), `paths::{join_relative, unique_temp, write_atomic_sync, replace_file, validate_id, is_windows_reserved}`, `instances::{create, load, list, instance_dir, NewInstance, InstanceLoader, validate_name}`, `runlock::is_running`, `loaders::{LoaderKind, list_versions}`, `loaders::forge::{lock_file, LockTiming}`, `progress::{Progress, ProgressSink, Transfer}`, `Error` (erschöpfend in `apps/desktop/src-tauri/src/error.rs` abgebildet).
- Desktop: `recycle::move_to_recycle_bin` (Papierkorb mit Vorprüfung), Dateidialog-Muster `settings::java_choose` (Rust öffnet den Dialog, die Web-Ansicht reicht nie einen Pfad herein), Testkit `crates/hengst-testkit` mit `hengst-mock` für E2E.
- Noch nicht vorhanden: jeder Modrinth- oder CurseForge-Code, ein CurseForge-API-Key (siehe "Braucht den Inhaber").

## Nicht in Phase 5 (nicht bauen)

Resourcepacks, Shaderpacks, Datapacks (PLAN 7, Priorität 1); Modpacks aus der Suche installieren, CurseForge-Modpacks, Export als `.mrpack` oder CF-Zip; Rollback auf eine frühere Mod-Version; Konflikterkennung aus `data/`; Hinweisdialog mit Browser-Erkennung für CurseForge-Mods mit Weitergabesperre (Phase 5 zeigt nur den Hinweis und einen Link zur Projektseite); lokaler Mod-Cache über Instanzen mit Hardlinks; Projektbilder und Beschreibungstexte über die Kurzbeschreibung hinaus; CLI-Befehle für Inhalte; FPS-Profile (Phase 6); Begleitmod-Auslieferung (Phase 7); Deep Links (`modrinth://`, Phase 8).

## Entscheidungen

- **Ein Anbieter-Trait `ContentProvider`** (`search`, `versions`, `version`, `latest_for`) mit Modrinth und CurseForge als Implementierungen. Grund: PLAN 3 verlangt "eine gemeinsame Schnittstelle", und CurseForge kann so ohne Key wegfallen (PLAN 12).
- **Gemeinsame Suche = zwei Anfragen, getrennte Ergebnisblöcke je Anbieter**, kein gemischtes Ranking. Grund: die Relevanzwerte der beiden APIs sind nicht vergleichbar; Doppelte werden nicht zusammengeführt.
- **Installationsbuch `<instanz>/hengst-content.json`** mit eigenem `format: 1` (Migrationsregel wie `instance.json`). Grund: `instance.json` bleibt klein (1-MiB-Grenze) und die CLI liest das Buch nicht.
- **Hashes:** Modrinth-Dateien werden gegen SHA-512 geprüft (SHA-1 als zweiter Wert), CurseForge-Dateien gegen SHA-1 (`algo = 1`); eine Datei ohne Hash wird abgelehnt (`Error::NoChecksum`). Grund: PLAN 8 "Alle Downloads mit Hash-Prüfung".
- **Updates über Hashes:** Modrinth `POST /v2/version_files/update` mit den SHA-512-Werten des Buchs, CurseForge `GET /v1/mods/{id}/files` mit Spielversion und Loader. Grund: funktioniert auch für Dateien aus einem `.mrpack`, ohne MurmurHash2.
- **Deaktivieren = Umbenennen** `x.jar` ↔ `x.jar.disabled`. Grund: Konvention von Prism und Modrinth App, das Spiel lädt nur `.jar`.
- **Entfernen und Ersetzen in den Papierkorb** über einen Callback wie `instances::delete` (Desktop: `recycle::move_to_recycle_bin`). Grund: umkehrbar, gleiche Regel wie beim Löschen von Instanzen.
- **Herkunft:** Dateien in `mods/`, die nicht im Buch stehen, erscheinen als "Von Hand hinzugefügt"; `.jar`-Dateien in den Overrides eines `.mrpack` werden in der Vorschau gezählt und als "ohne Plattform-Herkunft" genannt. Grund: PLAN 8 (fractureiser).
- **Keine Arbeit an laufenden Instanzen:** Installieren, Umschalten, Entfernen, Update und Import lehnen ab, solange `runlock::is_running` oder die App selbst die Instanz startet. Grund: Windows sperrt geladene Jars, ein halber Mods-Ordner bricht das Spiel.
- **CurseForge-Key:** zur Build-Zeit über `option_env!("HENGST_CURSEFORGE_API_KEY")`, in Debug-Builds zusätzlich zur Laufzeit aus derselben Umgebungsvariable; im Kern als `Secret`, nie geloggt, nie in Fehlertexten oder DTOs. Fehlt er, ist CurseForge "nicht verfügbar" und die Suche zeigt nur Modrinth mit einem Hinweis. Grund: PLAN 8 und 12; ein eingebauter Key ist aus der Exe auslesbar, das ist bei jedem Launcher so und wird in PLAN 8 benannt.
- **Weitergabesperre:** CurseForge-Dateien mit `downloadUrl: null` oder `allowModDistribution: false` werden nie geladen; die Zeile zeigt "Nur auf CurseForge herunterladbar" mit Link zur Projektseite über `open_url` (neue feste `UrlTarget`-Variante mit geprüfter Projekt-URL unter `https://www.curseforge.com/`). Grund: PLAN 2 Punkt 4 und PLAN 9.
- **`.mrpack` nur aus einer Datei:** Rust öffnet den Dateidialog (`pack_choose`), liest die Datei, gibt eine Vorschau mit Kennung zurück; `pack_install` nimmt nur diese Kennung. Grund: die Web-Ansicht reicht keine Pfade herein (Phase-4-Regel).
- **Erlaubte Download-Hosts in `.mrpack`:** `cdn.modrinth.com`, `github.com`, `raw.githubusercontent.com`, `gitlab.com` (Modrinth-Formatdoku), nur https. Andere Hosts lehnen den Import ab. Grund: Modrinth-Spezifikation, kein Laden von beliebigen Servern.
- **Keine Bilder aus dem Netz in der Web-Ansicht:** CSP bleibt `img-src 'self' data:`, Ergebnisse zeigen ein generisches Symbol. Grund: keine Anfragen an Dritte aus der Web-Ansicht, CSP unverändert.
- **Ansicht "Inhalte" in der Seitenleiste** zwischen "Instanzen" und "Log", bezogen auf die gewählte Instanz (Umschalter oben), mit den Segmenten "Installiert" und "Entdecken". Grund: DESIGN.md 11.12 kennt keine Instanz-Detailseite; eine eigene Ansicht ändert die bestehenden nicht.
- **Arbeitsweise (Inhaberentscheidung 28.11.2026):** keine Reviewer je Task, keine Review-Runden. Jeder Task: Tests zuerst, Umsetzung, lokale Gates, Commit. Ein frischer Reviewer nur bei "Sicherheitsprüfung: ja"; er liest den Diff des Tasks, nicht das Repo, und meldet Funde mit Datei, Zeile und Pfad vom Eingang bis zur Auswirkung. Bestätigte Funde behebt derselbe Schreiber im selben Task, ohne zweite Runde.

## Global Constraints

- Alle Regeln aus `CLAUDE.md` und dem Phase-4-Plan (Abschnitt Global Constraints) gelten weiter, insbesondere: keine Tokens oder Keys in Logs, DTOs, Fehlertexten; Commands nur in `command_list.rs`, mit `capabilities/main.json` und `src/ipc/client.ts` im selben Commit; `bindings_are_current`; neue DTOs in `tests/no_tokens.rs`; UI-Texte nur über i18n, Deutsch und Englisch vollständig nach DESIGN.md 12; keine Emojis.
- Alle Basis-URLs injizierbar (`content::ContentEndpoints { modrinth, curseforge }`, Standard `https://api.modrinth.com` und `https://api.curseforge.com`); Tests nur gegen wiremock bzw. `hengst-mock`, nie gegen die echten APIs.
- Modrinth: `USER_AGENT` des Kerns (enthält Kontakt), bei 429 einmal nach `Retry-After` (höchstens 10 s) wiederholen, sonst Fehler `rateLimited`. CurseForge: Header `x-api-key`, keine Massendownloads (Downloads nur auf Nutzeraktion).
- Antwortgrößen: JSON über `MAX_JSON_BYTES`, Dateien über `MAX_FILE_BYTES`; `.mrpack` höchstens 64 MiB, entpackt höchstens 2 GiB und 20.000 Einträge.
- Jeder Dateiname aus Metadaten geht durch eine neue Funktion `content::safe_file_name` (eine Komponente, kein `/`, `\`, `:`, nicht `is_windows_reserved`, Endung `.jar` für Mods), jeder relative Pfad aus einem `.mrpack` durch `paths::join_relative`.
- Gates je Task (Rust): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace --all-features`. Gates je Task (Frontend, ab Task 8 und bei jeder Änderung unter `apps/desktop/src`): `pnpm -C apps/desktop typecheck`, `pnpm -C apps/desktop test`, `pnpm -C apps/desktop format:check`, `pnpm -C apps/desktop build` (Chunk-Größen in den Bericht). `CARGO_TARGET_DIR` zeigt auf den Build-Cache außerhalb des Systemlaufwerks (lokale Einstellung, nicht im Repo).
- Commits: Dateien namentlich stagen, Nachricht endet mit `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`. Kein Push durch den Task-Schreiber.
- Parallel arbeiten nur Tasks aus derselben Gruppe (siehe "Reihenfolge und Parallelität"), jeder in eigenem Worktree mit eigenem Build-Ordner, höchstens zwei Schreiber gleichzeitig (RAM).

## Dateistruktur

```
crates/hengst-core/src/
  content/mod.rs            Typen, ContentProvider, ContentEndpoints, safe_file_name (Task 1)
  content/modrinth.rs       Modrinth-Client (Task 1)
  content/curseforge.rs     CurseForge-Client (Task 2)
  content/book.rs           hengst-content.json, Liste mit Herkunft (Task 3)
  content/install.rs        Abhängigkeiten auflösen, laden, umschalten, entfernen (Task 3)
  content/update.rs         Updates prüfen und einspielen (Task 4)
  content/mrpack.rs         .mrpack lesen, Vorschau, Import (Task 5)
  download.rs               + SHA-512-Prüfung (Task 3)
  error.rs                  + Varianten der Phase (Task 1)
  progress.rs               + Transfer::Content, Notice mit Schlüssel (Task 3, C2)
crates/hengst-testkit/src/{modrinth.rs,curseforge.rs}   Mock-Antworten (Tasks 1, 2)
apps/desktop/src-tauri/src/
  commands/content.rs, dto/content.rs, content.rs        (Task 6)
  commands/packs.rs, dto/packs.rs                        (Task 7)
apps/desktop/src/features/content/*                      (Task 8)
apps/desktop/src/features/packs/*                        (Task 9)
apps/desktop/e2e/specs/{content.e2e.ts,pack.e2e.ts}      (Tasks 8, 9)
```

---

### Task 1: Kern-Grundlage und Modrinth-Client

**Files:**
- Create: `crates/hengst-core/src/content/mod.rs`, `content/modrinth.rs`, `crates/hengst-testkit/src/modrinth.rs`, Fixtures `crates/hengst-core/tests/fixtures/modrinth/*.json`
- Modify: `crates/hengst-core/src/lib.rs` (`pub mod content`), `error.rs`, `crates/hengst-testkit/src/lib.rs`, `apps/desktop/src-tauri/src/error.rs` (Abbildung der neuen Varianten, sonst bricht der Build), `apps/desktop/src/ipc/bindings/*` falls `ErrorCode` wächst

**Verhalten:**
- Typen: `Provider { Modrinth, CurseForge }`, `SearchQuery { text, game, loader: Option<LoaderKind>, category: Option<String>, offset, limit (höchstens 50) }`, `SearchPage { hits: Vec<ProjectHit>, total, offset }`, `ProjectHit { provider, id, slug, title, summary, author, downloads, categories }`, `ContentVersion { provider, project_id, id, name, file: RemoteFile, dependencies: Vec<Dependency>, published }`, `RemoteFile { url: Option<String>, file_name, size, sha1: Option<String>, sha512: Option<String> }`, `Dependency { project_id, version_id: Option<String>, kind: Required | Optional | Incompatible | Embedded }`.
- `trait ContentProvider` (async): `search(&SearchQuery)`, `versions(project_id, game, loader)` (neueste zuerst), `version(version_id)`, `categories()`.
- Modrinth: `GET /v2/search` mit `facets` (`project_type:mod`, `versions:<game>`, `categories:<loader>`, optional Kategorie), `GET /v2/project/{id}/version?game_versions=[..]&loaders=[..]`, `GET /v2/version/{id}`, `GET /v2/tag/category`. Loader-Abbildung in einer Funktion `modrinth_loaders(kind) -> &[&str]`: Fabric `fabric`, Quilt `quilt` und `fabric`, Forge `forge`, NeoForge `neoforge`, Legacy Fabric: Tag am Mock nicht raten, im Task gegen die Modrinth-Doku bzw. `/v2/tag/loader` prüfen und im Bericht belegen; gibt es keinen, liefert die Suche für Legacy Fabric "keine Ergebnisse für diesen Loader".
- Ohne Loader (Vanilla-Instanz) gibt es keine Mod-Suche: `Error::ContentNeedsLoader`.
- Neue `Error`-Varianten für die ganze Phase (eine Stelle, damit spätere Tasks parallel laufen können): `ContentNeedsLoader`, `ContentUnavailable { provider }` (CurseForge ohne Key), `RateLimited { provider }`, `NoCompatibleVersion { project }`, `IncompatibleContent { project, with }`, `DistributionBlocked { project }`, `ContentFileExists { file }`, `ContentNotFound { file }`, `PackInvalid(String)`, `PackHostRefused { host }`, `PackTooLarge`, `PackUnsupportedLoader { name }`.
- 429: eine Wiederholung nach `Retry-After` (höchstens 10 s), danach `RateLimited`.

**Tests zuerst** (`content/modrinth.rs`, wiremock mit Fixtures):
- `search_sends_facets_for_game_loader_and_category`, `search_maps_hits`, `quilt_searches_quilt_and_fabric`
- `versions_are_newest_first_and_filtered`, `version_without_hashes_keeps_none`
- `rate_limit_waits_once_then_fails`, `oversized_answer_is_refused`
- `vanilla_instance_has_no_mod_search`
- `user_agent_names_the_project`

**Gates:** Rust-Gates.

---

### Task 2: CurseForge-Client

**Sicherheitsprüfung: ja.** Der Reviewer prüft: der Key erscheint in keinem Log, `Debug`-Ausgabe, Fehlertext (`Error::Http` und `Error::Status` tragen URLs: der Key steht im Header, nie in der URL), DTO oder Testsnapshot; er ist nicht im Repo und nicht in `ci.yml` im Klartext; Release-Builds lesen keine Laufzeit-Umgebungsvariable; gesperrte Dateien werden nie geladen.

**Files:**
- Create: `crates/hengst-core/src/content/curseforge.rs`, `crates/hengst-testkit/src/curseforge.rs`, Fixtures `tests/fixtures/curseforge/*.json`
- Modify: `content/mod.rs` (nur Registrierung), `crates/hengst-testkit/src/lib.rs`, `.github/workflows/ci.yml` (Release-Build-Schritte bekommen `HENGST_CURSEFORGE_API_KEY: ${{ secrets.HENGST_CURSEFORGE_API_KEY }}`, Tests nicht)

**Verhalten:**
- `CurseForge::new(endpoint, key: Option<Secret>)`; ohne Key liefert jede Methode `ContentUnavailable`.
- `GET /v1/mods/search?gameId=432&classId=6&searchFilter&gameVersion&modLoaderType&categoryId&index&pageSize`, `GET /v1/mods/{id}/files?gameVersion&modLoaderType`, `GET /v1/mods/files/{fileId}` bzw. `/v1/mods/{modId}/files/{fileId}`, `GET /v1/categories?gameId=432&classId=6`. `modLoaderType`: Forge 1, Fabric 4, Quilt 5, NeoForge 6 (aus der CurseForge-Doku im Task bestätigen und belegen); Legacy Fabric hat keinen Typ: `NoCompatibleVersion`.
- SHA-1 aus `hashes` mit `algo = 1`; Abhängigkeiten `relationType` 3 = Required, 2 = Optional, 5 = Incompatible, 1 = Embedded.
- `downloadUrl: null` oder `allowModDistribution: false` ergibt `RemoteFile.url = None`; der Installer wirft dann `DistributionBlocked`.
- Key-Quelle: `fn curseforge_key() -> Option<Secret>`: `option_env!` zur Build-Zeit, in `cfg(debug_assertions)` sonst `std::env::var`.

**Tests zuerst:**
- `no_key_means_unavailable_without_a_request`, `key_goes_in_the_header_only` (Mock prüft Header, URL enthält ihn nicht)
- `error_text_never_contains_the_key` (Mock antwortet 403 und 500, `to_string()` und `{:?}` des Fehlers enthalten den Test-Key nicht)
- `blocked_file_has_no_url`, `relation_types_map_to_dependency_kinds`, `legacy_fabric_has_no_files`

**Gates:** Rust-Gates.

---

### Task 3: Installieren, Buch, Umschalten, Entfernen

**Sicherheitsprüfung: ja.** Der Reviewer prüft: jede Datei wird vor dem Umbenennen an ihren Platz gegen SHA-512 bzw. SHA-1 geprüft; Dateinamen und Ziele bleiben in `<instanz>/mods/` (`safe_file_name`, keine Verfolgung von Junctions oder Symlinks beim Schreiben, Ziel über `instance_dir`); eine vorhandene, nicht im Buch stehende Datei wird nie überschrieben; Entfernen löscht nur Dateien im Buch oder ausdrücklich gewählte Einträge der Liste und nur über den Papierkorb-Callback; nichts läuft, während die Instanz läuft; ein Abbruch hinterlässt keine halben Dateien und ein konsistentes Buch.

**Files:**
- Create: `crates/hengst-core/src/content/book.rs`, `content/install.rs`
- Modify: `crates/hengst-core/src/download.rs` (`Download` bekommt `sha512: Option<String>`; geprüft wird SHA-512, wenn vorhanden, sonst SHA-1), `progress.rs` (`Transfer::Content`), `content/mod.rs`

**Verhalten:**
- Buch `hengst-content.json`: `{ format: 1, entries: [{ provider, project_id, version_id, title, file_name, sha1, sha512, enabled, explicit, installed_at }] }`; Lesen über `serde_json::Value`, `format` zu neu ergibt Ablehnung jedes Schreibens; Schreiben atomar (`write_atomic_sync`) unter einer Sperrdatei je Instanz (`lock_file` mit `LockTiming` wie `instances`).
- `list(paths, id) -> Vec<InstalledItem>`: Buch plus alle `*.jar` und `*.jar.disabled` in `mods/`; nicht im Buch: `origin: Manual`; im Buch, Datei fehlt: `missing: true`.
- `plan_install(provider, version, instance) -> InstallPlan`: löst `Required`-Abhängigkeiten rekursiv auf (je Projekt die neueste passende Version für Spielversion und Loader; schon installierte Projekte werden übersprungen; Zyklen beendet ein Besucht-Set; höchstens 64 Einträge), `Incompatible` mit installiertem Projekt ergibt `IncompatibleContent`, `Embedded` und `Optional` werden nicht geladen. Der Plan nennt alle Dateien mit Größe, damit die Oberfläche bestätigen lässt.
- `install(plan, trash, progress, cancel)`: Laufsperre prüfen, alle Dateien in `<root>/tmp/` laden und prüfen, erst dann nacheinander nach `mods/` umbenennen und je Datei das Buch schreiben; Datei gleichen Namens im Buch eines anderen Projekts oder ohne Buch: `ContentFileExists`. Ältere Version desselben Projekts geht in den Papierkorb.
- `set_enabled(paths, id, file_name, bool)`: Umbenennen, Buch nachziehen; Datei fehlt: `ContentNotFound`.
- `remove(paths, id, file_names, trash)`: in den Papierkorb, Einträge aus dem Buch; gibt Projekte zurück, die das entfernte als `Required` brauchen (Warnung, kein Block).

**Tests zuerst** (Temp-Ordner, wiremock, Papierkorb als Test-Callback):
- `install_fetches_required_dependencies_once`, `dependency_cycle_ends`, `incompatible_installed_project_refuses`
- `hash_mismatch_leaves_mods_untouched` (Mock liefert falsche Bytes), `sha512_is_checked_when_present`
- `existing_manual_file_is_never_overwritten`, `unsafe_file_name_is_refused` (`..\\x.jar`, `CON.jar`, `a/b.jar`, `x.jar.`)
- `cancel_mid_download_leaves_no_temp_and_a_valid_book`
- `running_instance_refuses_install_toggle_and_remove`
- `toggle_renames_and_updates_book`, `remove_goes_to_trash_and_reports_dependents`
- `list_marks_manual_and_missing_files`, `too_new_book_is_read_only`

**Gates:** Rust-Gates.

---

### Task 4: Updates prüfen und einspielen

**Sicherheitsprüfung: ja.** Der Reviewer prüft: eine neue Datei ersetzt die alte erst nach erfolgreicher Prüfung; die alte geht in den Papierkorb, nie direkt gelöscht; Dateien ohne Buch werden nie ersetzt; ein Update kann den Ort nicht verlassen (neuer Dateiname durch `safe_file_name`); ein Update auf eine gesperrte CurseForge-Datei wird übersprungen, nicht geladen.

**Files:**
- Create: `crates/hengst-core/src/content/update.rs`
- Modify: `content/mod.rs`, `content/modrinth.rs` (`version_files_update`), `content/curseforge.rs` (`latest_for`), Fixtures

**Verhalten:**
- `check(paths, id) -> Vec<UpdateCandidate { file_name, from_version, to: ContentVersion }>`: Modrinth-Einträge (und alle Buch-Einträge mit SHA-512, auch aus einem `.mrpack`) in einer Anfrage `POST /v2/version_files/update` (`algorithm: sha512`, `loaders`, `game_versions`); CurseForge-Einträge je Projekt über `latest_for`. Nur Dateien im Buch. Gleiche Version: kein Kandidat.
- `apply(paths, id, candidates, trash, progress, cancel)`: Laufsperre prüfen, alle neuen Dateien laden und prüfen, dann je Kandidat neue Datei hinein, alte in den Papierkorb, Buch schreiben; Abhängigkeiten neuer Versionen wie in Task 3 (`plan_install`). Ein Fehler bei einem Kandidaten stoppt nicht die übrigen; das Ergebnis nennt je Datei Erfolg oder Fehler.

**Tests zuerst:**
- `check_sends_one_hash_request_for_modrinth`, `pack_files_with_sha512_get_updates`, `manual_files_are_never_candidates`
- `apply_replaces_only_after_verification`, `old_file_goes_to_trash`, `one_failure_does_not_stop_the_rest`
- `blocked_curseforge_update_is_skipped`, `running_instance_refuses_apply`

**Gates:** Rust-Gates.

---

### Task 5: `.mrpack`-Import

**Sicherheitsprüfung: ja.** Der Reviewer prüft: Zip-Pfade (Overrides und `files[].path`) können `<instanz>` nicht verlassen (`join_relative`, auch `overrides/../`, absolute Pfade, Laufwerksbuchstaben, ADS mit `:`, reservierte Namen, Groß-/Kleinschreibung-Kollisionen); Grenzen für Dateigröße, entpackte Größe und Eintragszahl greifen vor dem Schreiben; nur erlaubte Hosts und https; jede Datei aus `files[]` wird gegen SHA-512 geprüft; ein abgebrochener oder gescheiterter Import hinterlässt keine halbe Instanz (Ordner wird verworfen); der Import führt nichts aus (kein Installer-Lauf außer dem normalen Loader-Weg beim ersten Start).

**Files:**
- Create: `crates/hengst-core/src/content/mrpack.rs`, Test-Packs werden im Test erzeugt (kein Binärfixture im Repo)
- Modify: `content/mod.rs`, `crates/hengst-core/src/instances.rs` (nur falls `create` einen Hook zum Verwerfen bei Fehlern braucht)

**Verhalten:**
- `read(file) -> PackPreview { name, version_id, game, loader: Option<InstanceLoader>, files: count + Gesamtgröße, optional_files, skipped_server_only, override_jars }`: liest `modrinth.index.json` (`formatVersion: 1`, `game: "minecraft"`), `dependencies` `minecraft`, `fabric-loader`, `quilt-loader`, `forge`, `neoforge` (mehr als ein Loader oder ein unbekannter Schlüssel: `PackUnsupportedLoader`). `env.client: "unsupported"` wird übersprungen, `optional` installiert und in der Vorschau genannt.
- `install(paths, preview, file, progress, cancel) -> Instance`: legt die Instanz über `instances::create` an (Name aus dem Pack, `validate_name`, gekürzt auf 64 Zeichen), Loader-Version fest aus dem Pack, lädt `files[]` (erste erlaubte URL, Prüfung SHA-512), entpackt `overrides/`, dann `client-overrides/` (überschreibt `overrides`), trägt jede Datei unter `mods/` mit Hashes ins Buch ein (`provider: Modrinth`, wenn die URL auf `cdn.modrinth.com` zeigt, sonst `Pack`). Fehler oder Abbruch: Instanzordner in den Papierkorb-Callback, keine halbe Instanz in der Liste.

**Tests zuerst:**
- `reads_index_and_loader_dependencies`, `two_loaders_are_refused`, `unknown_dependency_is_refused`
- `path_traversal_in_files_and_overrides_is_refused` (Tabelle mit `../`, `/x`, `C:/x`, `a\\b`, `mods/x.jar:ads`, `CON`)
- `foreign_host_and_http_are_refused`, `hash_mismatch_aborts_and_leaves_no_instance`
- `zip_limits_apply_before_writing` (Eintragszahl, entpackte Größe), `client_overrides_win`
- `server_only_files_are_skipped`, `override_jars_are_counted_in_preview`

**Gates:** Rust-Gates.

---

### Task 6: Desktop-Commands für Inhalte

**Sicherheitsprüfung: ja.** Der Reviewer prüft: jedes Argument aus der Web-Ansicht wird in Rust geprüft (Instanz-Id über `instance_dir`, Dateinamen nur aus der aktuellen Liste der Instanz, Versionen nur über eine Kennung, die das Backend vorher ausgegeben hat, keine freien URLs oder Pfade); kein DTO enthält den CurseForge-Key; Installieren, Entfernen und Update sind je Instanz serialisiert und gegen einen laufenden Start der App gesperrt; die neue `UrlTarget`-Variante öffnet nur `https://www.curseforge.com/minecraft/mc-mods/<slug>` bzw. `https://modrinth.com/mod/<slug>` mit geprüftem Slug.

**Files:**
- Create: `apps/desktop/src-tauri/src/content.rs` (Dienst, Vorgangssperren), `commands/content.rs`, `dto/content.rs`
- Modify: `command_list.rs`, `capabilities/main.json`, `state.rs` (`content: ContentService`, Endpunkte aus `--e2e-base-url` im Feature `e2e`), `error.rs` (Codes `contentNeedsLoader`, `contentUnavailable`, `rateLimited`, `noCompatibleVersion`, `incompatibleContent`, `distributionBlocked`, `contentFileExists`, `contentNotFound`; `instanceRunning` gibt es schon), `open.rs` (`UrlTarget::ProjectPage { provider, slug }`), `dto/mod.rs`, `tests/no_tokens.rs`, `src/ipc/client.ts`, `src/ipc/bindings/*`, `crates/hengst-testkit/src/bin/hengst-mock.rs` (Modrinth- und CurseForge-Mock einhängen)

**Commands:** `content_search(instance, provider, query)`, `content_categories(provider)`, `content_versions(instance, provider, project)`, `content_plan_install(instance, provider, version) -> InstallPlanDto` (mit `plan_id`), `content_install(plan_id, channel)`, `content_list(instance)`, `content_set_enabled(instance, file, enabled)`, `content_remove(instance, files)`, `content_updates_check(instance)`, `content_updates_apply(instance, file_names, channel)`, `content_cancel(op)`. Nach jeder Änderung `DataChanged { scope: Content }` (neuer `DataScope`).

**Tests zuerst** (`tauri::test::mock_builder`, Testkit-Mocks):
- `search_without_curseforge_key_returns_modrinth_and_a_notice`
- `install_needs_a_plan_id_from_this_session`, `unknown_file_name_is_refused`
- `install_and_play_are_mutually_exclusive`, `second_install_on_same_instance_is_refused`
- `no_dto_or_event_contains_a_token` um die neuen DTOs erweitert, plus Prüfung auf den Test-Key
- `project_page_url_is_built_from_a_checked_slug`
- `capability_allows_exactly_the_commands`, `ts_client_covers_every_command`, `bindings_are_current` (bestehend, laufen mit)

**Gates:** Rust-Gates, dazu `pnpm -C apps/desktop typecheck` (Bindings).

---

### Task 7: Desktop-Commands für `.mrpack`

**Sicherheitsprüfung: ja.** Der Reviewer prüft: der Pfad kommt nur aus dem Dateidialog in Rust (im Feature `e2e` aus `<root>/e2e-pick.txt`, nur dort); `pack_install` nimmt nur eine Vorschau-Kennung dieser Sitzung, die Datei wird zwischen Vorschau und Import nicht neu gewählt und ihr SHA-256 beim Import erneut geprüft (die Datei kann sich geändert haben); Fehler verwerfen die angelegte Instanz.

**Files:**
- Create: `apps/desktop/src-tauri/src/commands/packs.rs`, `dto/packs.rs`
- Modify: `command_list.rs`, `capabilities/main.json`, `state.rs`, `error.rs` (`packInvalid`, `packHostRefused`, `packTooLarge`, `packUnsupportedLoader`), `e2e_hook.rs` (Datei `e2e-pick.txt`), `tests/no_tokens.rs`, `src/ipc/client.ts`, `src/ipc/bindings/*`

**Commands:** `pack_choose() -> PackChoice { Cancelled | Preview(PackPreviewDto) }`, `pack_install(preview_id, channel) -> InstanceDto`, `pack_cancel(op)`. Danach `DataChanged { Instances }`.

**Tests zuerst:** `install_needs_a_preview_id_from_this_session`, `changed_file_between_preview_and_install_is_refused`, `failed_import_leaves_no_instance_in_the_list`, `e2e_pick_file_is_ignored_without_the_feature` (Build ohne `e2e` liest die Datei nicht).

**Gates:** Rust-Gates, `pnpm -C apps/desktop typecheck`.

---

### Task 8: Oberfläche "Inhalte"

**Files:**
- Modify: `DESIGN.md` (zuerst: 7.2 Navigation mit "Inhalte", neue Abschnitte 11.13 Inhalte mit "Installiert" und "Entdecken", 11.14 Installationsplan-Dialog, 11.15 Updates; Zustände Leer, Laden, Fehler, ohne Loader, ohne CurseForge-Key, gesperrte Datei, Instanz läuft, viele Ergebnisse), `src/app/views.ts`, `src/app/Shell.tsx`, `src/i18n/{de,en}.json`, `src/ipc/events.ts`
- Create: `src/features/content/{ContentView.tsx,InstalledList.tsx,DiscoverPanel.tsx,InstallPlanDialog.tsx,UpdatesBar.tsx,contentStore.ts}` mit Tests, `e2e/specs/content.e2e.ts`

**Verhalten:**
- Ansicht lädt lazy (eigener Chunk, Bundle-Carry). Umschalter der Instanz oben, vorbelegt mit der gewählten.
- "Entdecken": Suchfeld (Eingabe entprellt 300 ms), Anbieter-Segmente "Modrinth" / "CurseForge", Kategorie-Auswahl, Spielversion und Loader fest aus der Instanz (angezeigt, nicht änderbar); Ergebnisse je Anbieter, "Mehr laden"; Knopf "Installieren" öffnet den Plan-Dialog mit allen Dateien, Größen und Abhängigkeiten; Fortschritt im Dialog, Abbrechen.
- "Installiert": Liste mit Name, Version, Anbieter oder "Von Hand hinzugefügt", Schalter "Aktiv", Menü "Entfernen" (Dialog nennt Papierkorb und abhängige Projekte), oben "Nach Updates suchen" und danach "Alle aktualisieren (n)".
- Gesperrte CurseForge-Datei: Zeile mit "Nur auf CurseForge herunterladbar" und Link-Knopf "Auf CurseForge öffnen".
- Fehler über einen gemeinsamen Helfer `errorOf` (Carry C4), Texte nach DESIGN.md 12.
- `produkt-regelwerk` im BAUEN-Modus (Zustandsliste vor dem Code), nach dem Code die Gegenprüfung; neue Komponenten nur nach `pick-ui-library`, sonst shadcn.

**Tests zuerst** (Vitest mit `mockIPC`): Leer- und Fehlerzustände, Vanilla-Instanz zeigt "Diese Instanz hat keinen Loader", Doppelklick auf "Installieren" startet einen Vorgang, laufende Instanz sperrt alle Änderungen mit Begründung, Entprellung, Fokus nach dem Entfernen (DESIGN.md 13), i18n-Vollständigkeit (bestehender Test). E2E-Spec `content.e2e.ts` gegen `hengst-mock`: suchen, mit Abhängigkeit installieren, deaktivieren, entfernen (Papierkorb im E2E-Datenordner), Update finden und einspielen, CurseForge ohne Key zeigt den Hinweis. Die Spec wird hier nur geschrieben und typgeprüft, gelaufen wird sie im Block W.

**Gates:** Rust- und Frontend-Gates.

---

### Task 9: Oberfläche `.mrpack`-Import

**Files:**
- Modify: `DESIGN.md` (11.1 Kopfzeile der Instanzen bekommt die Zweitaktion "Modpack importieren", 11.16 Import-Dialog mit Vorschau, Warnung "n Dateien ohne Plattform-Herkunft", Fortschritt, Fehler), `src/features/instances/InstancesView.tsx`, `src/i18n/{de,en}.json`
- Create: `src/features/packs/{ImportPackDialog.tsx,packStore.ts}` mit Tests, `e2e/specs/pack.e2e.ts`

**Verhalten:** "Modpack importieren" öffnet den Dateidialog (Backend), danach den Dialog mit Name, Spielversion, Loader, Dateizahl und Größe, optionalen und übersprungenen Dateien, Warnung bei Override-Jars; "Importieren" mit Fortschritt und Abbrechen; danach ist die neue Instanz gewählt und der Fokus auf ihrer Zeile.

**Tests zuerst:** Vitest für Vorschau, Warnung, Abbruch, Doppelklick, Fehler je Code. E2E-Spec `pack.e2e.ts` (Pack aus dem Mock über `e2e-pick.txt`, Instanz erscheint und startet mit `fake-java`), nur geschrieben und typgeprüft.

**Gates:** Rust- und Frontend-Gates.

---

### Block W: Fenster- und Echtprüfungen (läuft, sobald der Rechner frei ist)

Kein letzter Schritt: W1 kann laufen, sobald Task 8 committet ist, W2 nach Task 9, W3 nach Task 5 und 8. Ein Lauf braucht den freigegebenen Rechner (Inhaberfreigabe), nie während einer anderen Messung. Ein Spiel zur Zeit.

- **W1 E2E-Suite:** E2E-Build (`--features e2e,dev-offline`), alle Spec-Dateien (die elf aus Phase 4 und `content`, ab Task 9 `pack`) dreimal hintereinander grün; Ablauf wie Task 22 Teil 2b der Phase 4 (normaler Desktop des freigegebenen Rechners, eigene Temp-Daten). Spec-Fehler werden in den Specs behoben, Produktfehler bekommen einen Test und einen Fix-Commit.
- **W2 Sicht- und Funktionsprüfung mit agentfenster** (Agent-Desktop, Debug-Build mit `dev-offline`, eigener Datenordner): "Inhalte" und Import-Dialog in hell und dunkel, Deutsch und Englisch, bei 960 × 600 und 1366 × 768, mit langen Projektnamen und 50 Ergebnissen; Belege unter `.superpowers/sdd/2026-11-28-phase-5-content/evidence/`.
- **W3 Echte Dienste und echte Spiele** (Debug-Build mit `dev-offline`, Entwicklungskonto, Ton aus): auf Fabric 1.21.11 echte Modrinth-Suche nach "Sodium", Installation mit Abhängigkeiten (Sodium, dazu was die API verlangt), Spiel startet bis zu den geladenen Texturen und das Log nennt die Mods; deaktivieren, Spiel startet ohne sie; ein bekanntes kleines `.mrpack` von Modrinth (z. B. eines für Fabric 1.21.x) importieren und starten. CurseForge nur, wenn ein Key vorliegt. Ergebnis in PLAN.md "Stand Phase 5".

---

### Carries aus Phase 4 (Gruppe C)

Nur, was billig ist oder von Phase 5 ohnehin berührt wird.

- **C1 Dateisperre für `accounts.json` über Prozesse hinweg** (PLAN 8 nennt Phase 5). **Sicherheitsprüfung: ja** (Konten und Token-Ablage); der Reviewer prüft: Lesen-Ändern-Schreiben aller Pfade (Desktop-Anmeldung, Abmelden, Erneuern, CLI `login`, `logout`, `accounts use`) läuft unter derselben Sperre, der feste Temp-Name `accounts.json.tmp` wird durch `unique_temp` ersetzt, eine hängende Sperre endet mit `LockTimeout` statt Verlust. Files: `crates/hengst-core/src/auth/store.rs`, Aufrufer in `apps/desktop/src-tauri/src/accounts.rs`, `apps/cli/src/main.rs`. Test zuerst: `two_processes_writing_accounts_keep_both_changes` (zwei Kindprozesse über das Testkit), `stale_lock_times_out`. PLAN 8 danach anpassen.
- **C2 Übersetzungsschlüssel für Kernhinweise** (DESIGN.md 12 und 10.12 nennen Phase 5): `Progress::Notice { message }` wird `Notice { kind: NoticeKey, params }` (heute ein Emitter, die Forge-Sperrwartezeit in `loaders/forge/mod.rs`; Phase 5 fügt Inhalts-Hinweise hinzu); Desktop bildet auf i18n ab, die CLI druckt den englischen Text. DESIGN.md 10.12 und 12 ohne die Ausnahme. Files: `progress.rs`, `loaders/forge/mod.rs`, `apps/cli/src/main.rs`, Desktop-DTO und `ProgressPanel`. Test zuerst: `every_notice_key_has_de_and_en`.
- **C3 `#[cfg(windows)]` in `crates/hengst-core/tests/launch_e2e.rs`** (M5 der Phase-4-Review): Plattformschalter so setzen, dass der Test auf Nicht-Windows sauber übersprungen wird. Gate: Rust-Gates.
- **C4 `errorOf` vereinheitlichen**: die neun Kopien (`useSignIn.ts`, `CreateInstanceDialog.tsx`, `DeleteInstanceDialog.tsx`, `InstancesView.tsx`, `logStore.ts`, `PlayView.tsx`, `QuitDialog.tsx`, `SettingsView.tsx`, `stores/app.ts`) auf einen Helfer in `src/ipc/errors.ts`, den Task 8 und 9 nutzen. Läuft vor Task 8. Test zuerst: ein Test für den Helfer, alle bestehenden Tests grün.
- **C5 `HelpLine`-Rollenwechsel** in `SettingsView.tsx` (Sprache, Design, Minimieren): eine feste Live-Region statt Wechsel von `role` an einem Knoten. Test zuerst in `SettingsSections`-Tests.
- **C6 Zeitweise roter Kern-Test** (Name unbekannt): jeder Task-Bericht nennt bei einem roten Lauf den Testnamen; tritt er auf, eigener Fix-Commit mit Test. Kein eigener Task.

**Zurückgestellt (mit Grund):** A4 eigener Code `accountChanged` (nicht klein, betrifft Login-Fluss, nicht Phase 5); `clearJavaRefusal` nicht an das Start-Token gebunden (Spielstart, nicht Phase 5); abgeschnittene Texte ohne Volltext in ProgressPanel, Umschalter, Starttitel (eigene Designrunde; neue Texte der Phase 5 bekommen den Volltext gleich); einheitlicher Mechanismus für Doppelklick-Sperren (Umbau quer durch die App); Tests, die Klassennamen prüfen (Testumbau ohne Nutzerwirkung); Bundle-Schnitte außer der lazy geladenen neuen Ansicht (nur aktive Sprache laden, lazy Settings/Quit/AccountDialogs, Startseite ohne Log-Store); Speichern der Erneuerung auf einem Blocking-Thread (Login-Fluss); Anzeige "läuft woanders" (braucht Erkennung fremder Spielprozesse); Sprache des Infobereichs ohne gesetzte Sprache (Tray, nicht Phase 5); zwei `aria-label` aus B4 samt E2E-Selektoren (Spec-Umbau, erst nach W1 sinnvoll); Lücke im Reihenfolgetest von `tray.rs` (Tray, nicht Phase 5); Rest von Task 22 Teil 2 (Tray-Symbol, 125 %, Zoom 150 %, Tastensperre im Release, Titelleiste, echtes Microsoft-Token: braucht Inhaber oder Freigabe).

---

### Task D: Doku und Version

**Files:** `docs/PLAN.md` (Abschnitt 11 "Stand Phase 5" mit Umgesetzt, Wie geprüft, Offen; Abschnitt 8 um CurseForge-Key, Herkunftswarnung, `.mrpack`-Grenzen ergänzt; Abschnitt 4 unverändert), `README.md` (Inhalte und `.mrpack`, nur was W belegt), Version `0.2.0` in `Cargo.toml` (`[workspace.package]`), `apps/desktop/src-tauri/tauri.conf.json`, `apps/desktop/package.json`.

**Gates:** Rust- und Frontend-Gates (Version steckt im `USER_AGENT` und in `AppInfo`; Tests, die die Version prüfen, nachziehen).

---

## Reihenfolge und Parallelität

1. Task 1 (allein; legt alle Fehlervarianten an).
2. Gruppe A parallel: Task 2 (`content/curseforge.rs`, Testkit `curseforge.rs`, `ci.yml`) und Task 3 (`content/book.rs`, `content/install.rs`, `download.rs`, `progress.rs`). Beide berühren `content/mod.rs` nur mit je einer `mod`-Zeile; der zweite Merge löst das von Hand.
3. Gruppe B parallel: Task 4 (`content/update.rs`, Ergänzungen in `modrinth.rs`/`curseforge.rs`) und Task 5 (`content/mrpack.rs`). Nebenher C1 (`auth/store.rs`, Aufrufer) und C3 (`tests/launch_e2e.rs`), die keine Datei mit 4 oder 5 teilen.
4. Task 6, dann Task 7 (beide ändern `command_list.rs`, `capabilities/main.json`, `client.ts`, `error.rs`, `state.rs`: nicht parallel).
5. C4 und C5 (Frontend, vor Task 8, nacheinander: C4 berührt `SettingsView.tsx` wie C5).
6. Task 8, dann Task 9 (beide ändern `i18n/{de,en}.json` und `DESIGN.md`: nicht parallel). C2 nach Task 9 (berührt `ProgressPanel`, i18n und DESIGN.md).
7. Block W, sobald die Voraussetzungen stehen und der Rechner frei ist (W1 nach Task 8 und erneut nach Task 9, W3 nach Task 5 und 8).
8. Task D zuletzt, danach Push, PR, Merge bei grüner CI (Freigabe laut Inhaber-Notiz).

Sicherheitsprüfung (frischer Reviewer, ein Durchgang): Tasks 2, 3, 4, 5, 6, 7 und C1. Alle übrigen: nur Tests und Gates.

## Braucht den Inhaber

- CurseForge-API-Key (Overwolf-Antrag aus Phase 0): Stand klären; liegt er vor, als GitHub-Secret `HENGST_CURSEFORGE_API_KEY` anlegen und für lokale Echtprüfung bereitstellen (über `secret-drop`, nie im Chat). Ohne Key bleibt CurseForge in v0.2 "nicht verfügbar", Code und Tests laufen gegen den Mock.
- Freigabe des Rechners für Block W (E2E auf dem normalen Desktop, echte Spielstarts mit Downloads von Modrinth, rund 2 GB).
- Weiter offen aus Phase 4: Mojang-Freigabe der Azure-App, Redirect-URI `http://localhost`, echtes Microsoft-Token für die Schwärzungsprüfung, Logo, Code-Signing.

## Offene Fragen an den Inhaber

1. Sollen Resourcepacks und Shaderpacks schon in v0.2 mit (Suche und Ordner sind fast gleich), oder wie geplant erst mit den Priorität-1-Punkten?
2. Sollen Modpacks direkt aus der Modrinth-Suche installierbar sein (gleiche `.mrpack`-Logik), oder in v0.2 nur der Import einer Datei?
3. Braucht die CLI in Phase 5 Befehle für Inhalte (`hengst content search|install|update`, `hengst pack install`), oder bleibt das bei "CLI mit gleichen Funktionen" (Priorität 1)?
4. Optionale Dateien eines `.mrpack` (`env.client: optional`): standardmäßig installieren (Plan) oder im Import-Dialog abwählbar?
