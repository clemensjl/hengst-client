# Hengst Client: Gesamtplan

Repo `clemensjl/hengst-client`, Logo macht Clemens. Stand: 31.10.2026, Status: freigegeben.

## 1. Ziel

Eine offene Alternative zu Lunar Client: ein Launcher, der jede Minecraft-Java-Version startet, auf jeder Version das Maximum an FPS herausholt, Mods und Modpacks von Modrinth und CurseForge installiert und dabei aufgeräumt bleibt. Keine Werbung, keine Telemetrie, kein Pflicht-Account außer dem Microsoft-Login.

Abgrenzung zu bestehenden Projekten:

| Projekt | Offen | Lunar-artige In-Game-Features | Ein-Klick-FPS über alle Versionen | Modrinth + CurseForge |
|---|---|---|---|---|
| Lunar Client (inkl. Badlion) | nein | ja | ja, nur eigene Versionen | nur Modrinth-Import |
| Modrinth App | ja (GPL-3) | nein | nein | nur Modrinth |
| Prism Launcher | ja (GPL-3) | nein | nein | ja |
| **Wir** | ja | ja (gebündelt) | ja (kuratierte Profile) | ja |

Die Lücke ist das Gesamtpaket: Prism-Funktionsumfang, Lunar-Komfort, offen.

## 2. Leitprinzipien

1. **Clean:** Eine Startseite mit großem Play-Knopf. Expertenoptionen hinter "Erweitert". Keine Werbung, kein Shop im Launcher.
2. **FPS zuerst:** Jede Instanz startet standardmäßig mit dem besten Performance-Profil für ihre Version. Abschaltbar.
3. **Offen und ehrlich:** GPL-Lizenz, reproduzierbare Builds, keine Telemetrie. Crash-Upload nur nach Klick.
4. **Respekt vor Mod-Autoren:** CurseForge-Weitergabesperren werden eingehalten, Downloads kommen immer von der Originalquelle.
5. **Regelkonform:** Kein Offline-Modus ohne gekauftes Konto, keine Cheats, Einhaltung der Minecraft-Nutzungsrichtlinien (kein "Minecraft" im Produktnamen).

## 3. Architektur

### Stack (Empfehlung)

- **Tauri 2 + Rust** für Kern und Fenster: kleine Installationsdatei (rund 10 MB statt 150 MB bei Electron), wenig RAM, während Minecraft läuft. Erfahrung aus KernLight vorhanden.
- **React + TypeScript + Tailwind + shadcn/ui** für die Oberfläche.
- **Java-Teil** nur für die optionale In-Game-Begleitmod (siehe 6).

### Monorepo-Aufbau

```
crates/
  launcher-core/   Versionsliste, Downloads, Assets, Libraries, Natives, Startargumente
  auth/            Microsoft-Login (Device Code + Auth Code mit PKCE), Token-Refresh, Ablage im Windows-Anmeldeinformationsspeicher
  java/            Java-Laufzeiten finden, herunterladen (Mojang-Runtime-Manifest, Fallback Adoptium), pro Version zuordnen
  loaders/         Fabric, Quilt, Legacy Fabric, Ornithe, Forge, NeoForge (inkl. Installer-Prozessoren)
  content/         Modrinth- und CurseForge-Anbieter hinter einer gemeinsamen Schnittstelle, Abhängigkeiten, Updates
  packs/           .mrpack, CurseForge-Zip, Prism/MultiMC-Import, Export
  perf/            Performance-Profile, JVM-Flags, Hardware-Erkennung
  instances/       Instanzen anlegen, kopieren, sichern, sperren
apps/
  desktop/         Tauri-App mit React-Oberfläche
  cli/             Kommandozeile (gleicher Kern, für Tests und Power-User)
mod/               optionale Begleitmod (Java, Fabric, mehrere Versionen)
data/              kuratierte Profile als JSON (per PR erweiterbar)
docs/
```

### Datenfluss beim Start

1. Instanz gewählt → Version + Loader + Mods aus `instance.json`.
2. `launcher-core` prüft Dateien gegen SHA1/SHA512, lädt fehlende parallel (begrenzt, mit Wiederholung, Mirror-Fallback).
3. `java` liefert die passende Laufzeit (8 / 16 / 17 / 21 / 25).
4. `perf` baut JVM-Flags und Speichergröße.
5. `auth` liefert gültiges Token (Refresh im Hintergrund).
6. Prozess startet, Log wird live gestreamt, bei Absturz läuft die Crash-Analyse.

### Speicherorte

`%APPDATA%\HengstClient\` mit `instances/`, `cache/` (geteilte Libraries und Assets, Duplikate per Hardlink), `java/`, `logs/`. Portabler Modus über eine Datei `portable.txt` neben der Exe.

## 4. Versionsabdeckung

"Alle Versionen" heißt: alles, was in Mojangs Versionsliste steht, ist startbar. Das schließt Classic, Alpha, Beta, alle Releases, Snapshots und die neuen Jahresversionen (26.x) ein. Wie viel FPS-Gewinn möglich ist, hängt von der Version ab:

| Bereich | Java | Loader | FPS-Profil (Kern) |
|---|---|---|---|
| 26.x | 25 | Fabric, NeoForge | Sodium, Lithium, FerriteCore, ImmediatelyFast, EntityCulling, ModernFix, Dynamic FPS, MoreCulling |
| 1.20.5 bis 1.21.11 | 21 | Fabric, Quilt, NeoForge, Forge | wie oben, dazu ScalableLux, Krypton |
| 1.18 bis 1.20.4 | 17 | Fabric, Quilt, Forge, NeoForge (ab 1.20.1) | Sodium/Embeddium, Lithium, FerriteCore, Starlight, EntityCulling |
| 1.17 | 16 | Fabric, Forge | Sodium, Lithium, Starlight |
| 1.13 bis 1.16.5 | 8 | Fabric (ab 1.14), Forge | Sodium (ab 1.16), Lithium, Phosphor/Starlight, FerriteCore |
| 1.12.2 | 8 | Forge, Legacy Fabric, Cleanroom | Celeritas/Vintagium, FoamFix, VanillaFix |
| 1.8.9 | 8 | Forge, Legacy Fabric, Ornithe | Patcher, Celeritas (prüfen), EntityCulling-Port; OptiFine nur per Hand (nicht weiterverteilbar) |
| 1.7.10 | 8 | Forge | Angelica (Sodium-Port mit Shadern), Hodgepodge, ArchaicFix |
| Classic bis 1.6 | 8 | keiner | nur JVM-Tuning; Fixes für tote Skin-/Sound-Server (lokaler Proxy wie bei Betacraft) |

Stand Phase 3: Der Launcher setzt heute Fabric, Quilt, Legacy Fabric, Forge und NeoForge um; Ornithe und Cleanroom fehlen noch.

Konkrete Mod-Versionen werden nicht hart codiert, sondern beim Anlegen über die Modrinth-/CurseForge-API zur Version aufgelöst. Die Profile in `data/` beschreiben nur "welche Projekte für welchen Bereich", plus bekannte Unverträglichkeiten.

Stand Phase 6: Der Katalog ist `data/fps-profiles.json` (Revision 03.12.2026, aus Modrinth-Abfragen; CurseForge-Ids fehlen, solange kein Key da ist). Rückfallregel: Hat ein Profilplatz für die Spielversion und den Loader der Instanz keine passende Version, wird er übersprungen und als „nicht verfügbar“ gemeldet; der Rest des Profils wird installiert. Abweichungen von der Tabelle oben: ModernFix steht in keinem Bereich (keine Version an der oberen Grenze eines Bereichs); in 1.13 bis 1.16.5 ist „Max FPS“ gleich „Ausgewogen“; Celeritas und Vintagium (1.12.2) sind nicht auf Modrinth und bleiben ohne CurseForge-Key immer „nicht verfügbar“; auf Legacy Fabric 1.8.9 und 1.12.2 gibt es keinen Profilplatz mit Mod (die Mods dort gibt es auf Modrinth nur für Forge), alle drei Profile sind dort dieselben Dateien.

## 5. FPS-Strategie

Drei Ebenen, jede einzeln abschaltbar:

1. **Mod-Profile** (größter Hebel; erwartet waren 2x bis 5x je nach Version, die Messungen der Phase 6 bestätigen das nicht, siehe 11): siehe Tabelle oben. Varianten "Max FPS", "Ausgewogen", "Vanilla" (nichts). Shader-Variante mit Iris/Angelica (noch nicht umgesetzt).
2. **JVM-Tuning:**
   - Speicher automatisch aus RAM und Mod-Anzahl (seit Phase 6: 0 aktivierte Mods 2048 MB, 1 bis 40 3072 MB, 41 bis 120 4096 MB, 121 bis 200 6144 MB, darüber 8192 MB; höchstens der halbe RAM, nie unter 1024 MB). Zu viel RAM wird bewusst vermieden.
   - Java 21+: Generational ZGC oder abgestimmtes G1, A/B gemessen (Phase 6, Fabric 1.21.11): ZGC verfehlte die Regel (1 %-Low nur 3,7 % statt mindestens 5 % über G1), Standard bleibt abgestimmtes G1. ZGC ist wählbar.
   - Java 8: G1 mit Client-tauglichen Flags.
   - Optional GraalVM als Laufzeit (Experten, noch nicht umgesetzt).
3. **System:**
   - Windows-Grafikvorgabe "Hohe Leistung" für die Java-Exe setzen (verhindert iGPU-Start auf Laptops). Seit Phase 6 als Schalter, standardmäßig aus (siehe 8).
   - Prozesspriorität "Höher als normal" optional (seit Phase 6).
   - Launcher geht während des Spiels in den Tray. Speicher gibt er dabei nicht frei: Ein Versuch in Phase 6 (WebView2 auf niedrige Speicherstufe) brachte keinen messbaren Rückgang der Private Bytes und wurde zurückgenommen.

**Messbar machen:** Benchmark-Modus startet eine feste Szene (eigene Testwelt, festes Kameraskript über die Begleitmod) und misst Durchschnitt, 1%-Low und Frametime. Ergebnis pro Profil, damit "meiste FPS" belegt und nicht behauptet wird. Seit Phase 6 über `hengst bench` (CLI) mit dem Messmodus der Begleitmod (`docs/begleitmod-spec.md`, 13), noch nicht in der App.

## 6. In-Game-Ebene (was Lunar ausmacht)

HUD-Module: FPS, CPS, Keystrokes, Rüstungsanzeige, Trankeffekte, Koordinaten, Richtung, Ping, Uhr, Server-Adresse, Speicher.
Komfort: Zoom, Freelook, Toggle Sprint/Sneak, Fullbright, Fadenkreuz-Editor, Trefferfarbe, Motion Blur, Chat-Verbesserungen (Zeitstempel, Stapeln, Suche), Nametag-Optionen, Screenshot-Manager, Waypoints (nur wo Server es erlauben).

Entscheidung 20.11.2026: eigene Begleitmod mit 50 Funktionen für 1.8.9, 1.21.11 und 26.3, von Grund auf geschrieben, kein Code aus geschlossenen Clients. Details und Fahrplan M0 bis M8 in `docs/begleitmod-spec.md`.

Server-Anti-Cheats (Hypixel etc.) erlauben HUD-Mods dieser Art; keine Funktion darf Spielvorteile über Vanilla-Info hinaus geben.

## 7. Launcher-Funktionen (Gesamtliste)

Priorität: **M** = MVP (v0.1), **1** = v1.0, **S** = später.

### Konten
- M: Microsoft-Login, mehrere Konten, schneller Wechsel
- 1: Skin hochladen/wechseln, Cape wählen (offizielle Mojang-API), Skin-Vorschau 3D
- 1: Offline-Konto nur, wenn mindestens ein gekauftes Konto angemeldet ist (wie Prism)

### Instanzen
- M: Anlegen mit Version + Loader + Profil, Starten, Log-Fenster (Profil seit Phase 6)
- M: Versionsfilter (Release, Snapshot, Beta, Alpha)
- 1: Kopieren, Gruppen, Symbole, Notizen, Spielzeit-Zähler
- 1: Desktop-Verknüpfung pro Instanz, Start direkt ohne Launcher-Fenster
- 1: Instanz-Backup und Wiederherstellung, Welt-Backups mit Zeitplan
- 1: Ordner-Import aus Prism, MultiMC, CurseForge-App, Modrinth App, offiziellem Launcher
- S: Instanz per Code teilen (Exportdatei + optional Link)

### Inhalte
- M: Gemeinsame Suche über Modrinth und CurseForge mit Filtern (Version, Loader, Kategorie)
- M: Installieren mit Abhängigkeiten, Aktivieren/Deaktivieren, Entfernen
- 1: Updates prüfen und gesammelt einspielen, Rollback auf vorige Version
- 1: Konflikterkennung (bekannte Unverträglichkeiten aus `data/`, doppelte Mods, falscher Loader)
- 1: Resourcepacks, Shaderpacks, Datapacks pro Welt
- 1: Hinweisdialog für CurseForge-Mods mit Weitergabesperre (Browser öffnet, Download wird erkannt und einsortiert)
- S: Lokaler Mod-Cache über Instanzen hinweg (Hardlinks, spart Platz)

### Modpacks
- M: .mrpack installieren
- 1: CurseForge-Modpacks installieren, Updates, Export als .mrpack und CF-Zip
- S: Eigene Packs mit Changelog veröffentlichen

### Server
- 1: Serverliste mit Ping und Spielerzahl, Quick-Join, Favoriten
- S: Empfohlene Server pro Version (nur wenn ohne Bezahlung)

### Diagnose
- M: Live-Log mit Filter
- 1: Crash-Analyse (bekannte Muster: falsche Java-Version, fehlende Abhängigkeit, Mixin-Konflikt) mit Klartext-Lösung
- 1: Log-Upload zu mclo.gs auf Knopfdruck
- 1: Benchmark-Modus (siehe 5; seit Phase 6 in der CLI, `hengst bench`)

### Komfort
- 1: Discord Rich Presence (abschaltbar)
- 1: Deep Links (`modrinth://`, eigenes Schema) zum Installieren aus dem Browser
- 1: Sprache Deutsch und Englisch, weitere per Crowdin/Weblate
- 1: Hell/Dunkel, Akzentfarbe
- 1: Auto-Update des Launchers (signiert, Tauri-Updater)
- 1: CLI mit gleichen Funktionen
- S: Screenshot-Galerie mit Teilen
- S: Instanz-Sync zwischen PCs (eigener Ordner oder Git, kein eigener Server)

### Plattformen
- M: Windows 10/11 x64
- 1: Linux (AppImage, Flatpak), macOS (Apple Silicon + Intel)
- S: Windows ARM

## 8. Sicherheit und Datenschutz

- Tokens nur im Betriebssystem-Schlüsselspeicher, nie in Klartextdateien oder Logs.
- Alle Downloads mit Hash-Prüfung. Mods nur von Modrinth/CurseForge/Maven-Quellen der Loader.
- Malware-Lage: 2023 gab es den "fractureiser"-Wurm über CurseForge-Mods. Gegenmaßnahme: Hash-Abgleich mit Plattformdaten, Warnung bei Mods ohne Plattform-Herkunft, optionaler Scan-Hinweis.
- Keine Telemetrie. Absturzberichte nur manuell.
- CurseForge-API-Key wird nicht im Klartext ins Repo gelegt (Build-Secret in GitHub Actions); Forks müssen eigenen Key beantragen. Ein Build ohne Key bietet nur Modrinth an und sagt das in der Ansicht „Inhalte“.
- Inhalte (seit Phase 5): Der `.mrpack`-Import zeigt vor dem Installieren eine Warnung, wenn das Pack Mod-Dateien ohne Plattform-Herkunft mitbringt (Mods in seinen Overrides). Grenzen der Downloads und des Imports siehe 11, Stand Phase 5.
- Grafikvorgabe (seit Phase 6, Schalter in den Einstellungen, standardmäßig aus): Ist er an, schreibt der Launcher direkt vor jedem Start für genau die Java-Datei, die er startet, unter `HKCU\Software\Microsoft\DirectX\UserGpuPreferences` einen Wert mit dem vollen Pfad der `java.exe` bzw. `javaw.exe` als Namen und `GpuPreference=2;` als Daten (pro Benutzer, ohne Adminrechte). Nur absolute Pfade zu `java.exe`/`javaw.exe` werden geschrieben. Einen vorhandenen Wert, den nicht Hengst geschrieben hat, ändert er nie. Was er schreibt, notiert er vorher in `gpu-preferences.json` im Datenordner; Ausschalten entfernt jeden notierten Wert, der noch genau das enthält, was Hengst geschrieben hat, ein inzwischen vom Nutzer geänderter Wert bleibt. Schlägt das Schreiben fehl, startet das Spiel trotzdem, mit einem Hinweis.

### Spielausgabe und Schwärzung (Phase 4)

Der Kern (`game.rs`) liest stdout und stderr des Spiels zeilenweise und schwärzt jede Zeile, bevor sie den Lesethread verlässt, also bevor sie Live-Log, Launcher-Logdatei (`logs/game/<Instanz>-<Zeitstempel>.log`) oder Fehlermeldungen erreicht. Geheim ist nur das Minecraft-Zugriffstoken des Microsoft-Kontos.

- Erfasst: das Token im Klartext, JSON-maskiert (auch mit `\/` und in Gsons HTML-sicherer Form wie `\u003d`) und prozentkodiert (Hex in Groß- und Kleinbuchstaben), auch wenn es über zwei Lesevorgänge verteilt ankommt. Zerbricht ein Zeilenumbruch das Token, werden ein Präfix am Zeilenende, ein Suffix am Zeilenanfang und eine Zeile, die nur aus einem Innenstück besteht, ab 8 Byte geschwärzt; je Zeilenumbruch können höchstens 7 Byte auf jeder Seite stehen bleiben. Zeilen über 8 KiB werden erst geschwärzt, dann gekürzt, nie mitten im Token.
- Als XML-Entitäten (`&#x41;`) geschriebene Token in log4j-Ereignissen: der Parser entschlüsselt Nachricht und Attribute, danach wird der entschlüsselte Text ein zweites Mal geschwärzt, bevor er Live-Log oder Logdatei erreicht.
- Nicht erfasst: das Token in Base64, als XML-Entitäten in einfachen Textzeilen (dort wird nichts entschlüsselt, die Entitäten bleiben stehen), Teilstücke mitten in einer Zeile, ein Token, das in viele Stücke unter 8 Byte umbrochen ist, und Zeilenenden nur aus `\r` (sie gelten für die Bruchprüfung nicht als Zeilengrenze).
- Die XUID steht im Klartext in Live-Log und Logdateien (sie ist eine Kennung, kein Zugangsschlüssel, wie UUID und Spielername). Wer Logs an Fehlerberichte hängt, gibt sie damit preis.
- Das Spiel erbt die Umgebungsvariablen des Launchers ungeschwärzt.
- Die CLI (`hengst launch`) schwärzt nichts: Das Spiel schreibt dort direkt in die Konsole, seine Ausgabe geht ungeschwärzt hindurch. Geschwärzt werden nur die Zeilen, die die Desktop-App liest (Live-Log und Launcher-Logdatei). Wer Konsolenausgabe der CLI weitergibt, kann damit das Token weitergeben.
- Live-Log (Desktop-App): Im Speicher liegen nur die schon geschwärzten Zeilen des aktuellen und des vorigen Laufs, je Lauf höchstens 10.000 Zeilen und 16 MiB (die ältesten fallen zuerst weg; ein log4j-Ereignis kann bis 512 KiB groß sein), zusammen also rund 32 MiB. Die Web-Ansicht bekommt Bündel, deren JSON unter 8 KiB bleibt (also höchstens rund 46 Zeilen); eine längere Zeile kommt in Teilen. Tauri 2.12.7 gibt solche Nachrichten sofort an die Seite weiter und legt nichts in seiner Warteschlange ab, deshalb bleibt auch bei beliebig vielen Neuladungen nichts liegen. Jedes Bündel muss bestätigt werden; höchstens 16 sind unbestätigt unterwegs (zusammen also unter 128 KiB). Liest die Seite nicht mehr, bekommt sie nichts mehr, und was inzwischen aus dem Puffer fällt, meldet das nächste Bündel als ausgelassen. Ein Bündel, das voll war, zieht das nächste sofort nach; ein nicht volles wartet 100 ms. „Kopieren“ läuft einzeln (ein zweites gleichzeitiges wird abgelehnt), liefert höchstens 4 MiB, dann die neuesten Zeilen, mit den Uhrzeiten wie in der Launcher-Logdatei (Zeitzonenversatz vom Start des Laufs).
- Das Spiel läuft in einem eigenen Job-Objekt ohne kill-on-close und überlebt das Schließen des Launchers. Läuft der Launcher selbst in einem äußeren Job mit kill-on-close (etwa in manchen Terminals), endet das Spiel trotzdem mit dem Launcher.
- Schließen und Beenden, während ein Start gerade den Spielprozess anlegt (zwischen dem Festschreiben des Starts und dem Zustand „läuft“, der Prozess ist dabei noch angehalten), warten auf das Ergebnis: Läuft das Spiel danach, gilt das Übliche (Schließen versteckt das Fenster im Infobereich, Beenden fragt nach); scheitert der Start, schließt bzw. beendet sich die App. Nicht abzudecken ist ein hartes Ende des Launchers genau in diesem Moment (Absturz, Task-Manager): Dann kann der angehaltene Spielprozess in seinem Job liegen bleiben, nie laufen und die Laufsperre seiner Instanz halten, bis er von Hand beendet wird oder der PC neu startet.
- Desktop-App und CLI sperren `accounts.json` gegeneinander (seit Phase 5): Jedes Lesen-Ändern-Schreiben (Anmelden, Abmelden, Erneuern, Standardkonto wählen, „Neu anmelden nötig“ markieren) läuft unter der Dateisperre `accounts.json.lock` neben der Datei, geschrieben wird über eine Temp-Datei mit eindeutigem Namen. Stirbt der Prozess mit der Sperre, gibt das Betriebssystem sie sofort frei; hängt er, bricht der andere nach 10 s mit einem Sperrfehler ab, statt dessen Änderung zu überschreiben.
- Spiel aus einer früheren Sitzung: Stürzt der Launcher ab oder wird er beendet, läuft das Spiel weiter. Es hält die Run-Lock-Datei seiner Instanz (`<Datenordner>/tmp/run-<Instanz>.lock`): Der Launcher öffnet sie ohne Freigabe für andere und gibt das Handle an den Java-Prozess weiter, bevor dieser seinen ersten Befehl ausführt; sein eigenes Handle schließt er. Windows schließt das Handle des Spiels erst, wenn der Java-Prozess endet. Solange die Datei so geöffnet ist, lehnen Starten und Löschen dieser Instanz ab („Läuft gerade“), auch in einer neu gestarteten Launcher-Sitzung. Eine liegengebliebene Datei (etwa nach einem Neustart des PCs) sperrt nichts: Es zählt nur, ob sie geöffnet ist. Kindprozesse des Spiels erben das Handle nicht und halten die Sperre nicht.
- Auch `hengst launch` (CLI) nimmt die Run-Lock-Datei vor dem Start und gibt sie direkt nach dem Start an den Java-Prozess weiter; bis dahin hält sie die CLI selbst. Läuft ein Spiel der Instanz, bricht die CLI mit „the game of instance … is running; close it first“ ab.
- Weiterhin nicht abgedeckt: Die neue Sitzung zeigt ein solches Spiel nicht als laufend an (Startseite und Instanzliste zeigen „Bereit“, erst der Klick auf Spielen oder Löschen meldet es), und sie kann es weder beenden noch sein Log zeigen. Zeigt ein von Hand gesetzter Java-Pfad auf ein Startprogramm, das Java neu startet und sich selbst beendet, endet die Sperre mit diesem Startprogramm und damit zu früh: Das eigentliche Spiel läuft dann ohne Sperre.

## 9. Recht und Plattformregeln

- **Microsoft/Mojang:** Neue Azure-Apps brauchen die Freigabe für die Minecraft-API, sonst 403. Antrag dauert Tage bis Wochen, daher sofort stellen.
- **Markenrecht:** "Minecraft" darf nicht im Namen stehen. Hinweis "Not an official Minecraft product" in App und README.
- **CurseForge:** API-Antrag bei Overwolf; Bedingungen (Weitergabesperre achten, keine Massendownloads, Quelle nennen) einhalten.
- **Modrinth:** offene API, eindeutiger User-Agent mit Kontakt, Rate-Limits beachten.
- **OptiFine:** darf nicht weiterverteilt werden, nur Hilfe beim manuellen Einbinden.
- **Lizenz:** GPL-3.0 (Empfehlung, hält Forks offen) oder MIT.
- **Website/Impressum:** sobald es eine Projektseite gibt, Impressum und Datenschutz nach österreichischem Recht (legal-at).

## 10. Qualität und Tests

- Rust: Unit-Tests pro Crate, Integrationstests mit aufgezeichneten API-Antworten (keine Live-Calls in CI).
- Launch-Matrix in CI (Windows-Runner, headless mit Mesa/llvmpipe): je eine Version aus jedem Bereich der Tabelle in 4 startet bis Titelbildschirm, Log wird auf Fehler geprüft.
- Oberfläche: Komponententests, Sicht- und Funktionsprüfung mit Agentfenster.
- Benchmark-Läufe vor jedem Release mit Ergebnistabelle im Release-Text.
- Das Testkit `hengst-testkit` und sein Programm `hengst-mock` sind reine Testwerkzeuge und gehören nie in ein Release: Release-Workflows packen nach ausdrücklichem Artefaktnamen (`hengst`, `hengst-desktop`), nie per Platzhalter über `target/release`.
- Code-Review pro PR (code-review-Skill), Security-Review vor v1.0.

## 11. Fahrplan

Stand 20.11.2026: Phase 0 und 1 erledigt (PR #1), Phase 2 (Login) umgesetzt (Microsoft-Login per Device Code, Mehrfachkonten, Refresh, Offline-Sperre im Kern) und gegen gemockte Dienstantworten getestet; eine echte Anmeldung wurde noch nicht geprüft. Sie bleibt offen, bis Mojang die Azure-App freigibt; bis dahin antworten die Minecraft-Dienste mit 403, Client-ID alternativ per HENGST_MS_CLIENT_ID.

Stand 21.11.2026: Phase 3 (Loader) umgesetzt: `hengst launch --loader` und `hengst loaders` für Fabric, Quilt, Legacy Fabric, Forge (ab 1.7.10, beide Installer-Formate) und NeoForge (ab 1.20.1). Echt gestartet auf Windows 11 (Loader meldet sich im Log, Texturen geladen, 15 s am Leben, kein Crash-Report; Offline-Entwicklungskonto, Ton aus): Fabric 1.21.11 und 26.3, Quilt 1.21.11, Legacy Fabric 1.8.9 und 1.12.2, Forge 1.7.10, 1.8.9, 1.12.2 (zwei Installer-Formate), 1.16.5, 1.20.1 und 26.3, NeoForge 1.20.1, 1.21.1 und 26.3. Nicht geprüft: Spielen, Mods, Serverbeitritt, alle übrigen Spielversionen. Forge vor 1.7.10 wird bewusst abgelehnt.

### Stand Phase 4 (28.11.2026)

**Umgesetzt** (Desktop-App mit Tauri 2 und React unter `apps/desktop`, Windows x64): Konten (Microsoft-Anmeldung im Browser mit PKCE oder per Code, mehrere Konten, Wechsel, Abmelden; Entwicklungskonto nur in Entwicklungs-Builds), Instanzen (Anlegen mit und ohne Loader, Liste, Löschen in den Papierkorb), Startseite (Spielen mit Fortschritt, Abbrechen, Beenden, Beenden erzwingen, Hinweis bei unerwartetem Ende), Infobereich (Fenster schließen versteckt es, solange ein Spiel läuft; Beenden fragt nach), Laufsperre gegen einen zweiten Start derselben Instanz, auch über einen Neustart der App und die CLI hinweg, Live-Log (Suche, Stufenfilter, die letzten zwei Läufe, Kopieren, Logdatei öffnen; Token schon im Kern geschwärzt), Einstellungen (Sprache, Design, Arbeitsspeicher, eigenes Java mit Pfadprüfung, Minimieren beim Start, Datenordner), Über-Bereich mit Drittlizenzen. Dazu `hengst launch --resolve-only` und eine CI mit Frontend-Tests und Debug-Build der App.

**Wie geprüft:**

- Automatisch: Rust-Tests des Workspace (870 mit allen Features, Dienste gemockt, `fake-java` statt Java), 881 Frontend-Tests (Vitest), Clippy und Formatprüfung. Das sind Tests gegen Mocks, keine Prüfung am echten Fenster.
- E2E über WebDriver gegen die echte App mit `hengst-mock`: die fünf Spec-Dateien der Phase 4a (16 Tests, Konten, Anmeldung, Instanzen) liefen am 23.11. grün, auf dem Stand vor 4b.
- In der echten App auf dem unsichtbaren Agent-Desktop angesehen: Anmeldeabläufe gegen den Mock, Instanzen anlegen, Startseite in ihren Ruhezuständen, Logansicht leer, Öffnen einer Logdatei.
- Echte Spielstarts aus der App (Task 22 Teil 2, 28.11.2026): Debug-Build mit `dev-offline` und echten Diensten, Entwicklungskonto, eigener Datenordner, Ton aus, alles auf dem Agent-Desktop. Vanilla 1.21.11 (erster Start mit allen Downloads etwa 75 s bis zu den geladenen Texturen), Fabric 1.21.11 (Loader 0.20.1, etwa 60 s) und Forge 1.20.1 (47.4.28, mit Installer-Schritten etwa 2 min) erreichten jeweils das Spielfenster mit geladenen Texturen, ohne Crash-Report; zusammen 1,47 GB Daten. Gesehen: Live-Log mit Zeilen während des Laufs; „Beenden“ schließt das Spiel über die Fensteranfrage (im Spiel-Log „Stopping!“, kein Prozess bleibt), Startseite „Das Spiel wurde beendet.“; ein von außen beendetes Spiel zeigt „Das Spiel wurde unerwartet beendet“ und im Log „Das Spiel wurde mit Code 1 beendet.“; Schließen des Fensters während das Spiel läuft versteckt es (Prozess lebt, kein sichtbares Fenster), nach dem Spielende kommt es zurück; Schließen kurz nach „Spielen“ (Vorbereitung) bricht ab und beendet die App ohne Spiel; Laufsperre: `hengst launch` (echt und mit `--dry-run`) lehnt ab, solange das Spiel aus der App läuft („the game of instance 1.21.11 is running; close it first“), nach dem Beenden nur des Launcher-Prozesses läuft das Spiel weiter, eine neue App-Sitzung meldet „Läuft gerade / Beende zuerst das Spiel.“, nach dem Spielende startet die Instanz wieder; es blieben keine WebView2-Prozesse zurück. Eigenes Java über den Windows-Dateidialog gewählt (die heruntergeladene Laufzeit, angezeigt als „Java 21.0.7“); ein gespeicherter Pfad zu einer gelöschten Datei: „Spielen“ meldet sofort „Java lässt sich nicht verwenden“, „Einstellungen öffnen“ zeigt „Erweitert“ schon offen mit „Diese Datei gibt es nicht mehr.“ und „Zurücksetzen“. Darstellung bei 1366 × 768 und in Mindestgröße 960 × 600 (100 % Skalierung des Agent-Desktops), Deutsch und Englisch: Startseite, Instanzliste, Anlegen-Dialog, Logansicht (auch mit einem Instanznamen aus 64 Zeichen), Einstellungen ohne abgeschnittene Texte oder überlappende Bedienelemente.
- Schwärzung an echter Ausgabe nur eingeschränkt geprüft: Das Entwicklungskonto hat das Token „0“, es gibt also kein echtes Geheimnis im Log; Forge maskiert das Token in seinen Argumentzeilen selbst. Die Schwärzung eines echten Microsoft-Tokens kennen weiter nur die Tests.
- E2E (Task 22 Teil 2b, 28.11.2026, auf dem normalen Desktop des freigegebenen Rechners, eigene Temp-Daten, WebView2 und msedgedriver 158.0.4370.45): alle elf Spec-Dateien mit 39 Tests (die 16 der Phase 4a und 23 neue: Spielen mit `fake-java`, Live-Log unter Last, Einstellungen mit Neustart, Infobereich und Beenden über die Anfragedatei, Laufsperre nach einem beendeten Launcher, Java auf einer Netzwerkfreigabe) liefen dreimal hintereinander grün, je etwa 2 min. Der erste Lauf hatte vier rote Spec-Dateien (`log`, `play`, `run-lock`, `tray`), alle Fehler lagen in den Specs: gewollte Klicks kamen innerhalb der 600 ms der Klicksperre und wurden zu Recht ignoriert; die Fenstersichtbarkeit wurde über `MainWindowHandle` gelesen, das beim Debug-Build das Konsolenfenster ist; Namen mit Bidi-Isolierung; Home, bevor die neu aufgebaute Liste stillstand; Zeilen außerhalb der gezeichneten Zeilen; eine Suche nach einem 7-Zeichen-Stück des Tokens, das die Schwärzung laut 8 bewusst stehen lässt. Wächterläufe: normal (Exit 0), Port 4444 belegt (Exit 1, „something already listens on port 4444“, kein Fenster), Wächter erzwungen (Exit 1, „e2e run stopped: forced“, alle späteren Dateien brechen vor dem Start ab, nichts bleibt zurück). Die Klicksperren-Tests in `play` und `tray` siehe „Offen“.
- Gefundener Produktfehler aus Teil 2: Nach „Zurücksetzen“ oder dem Ersatz eines unbrauchbaren Java zeigte die Startseite weiter „Java lässt sich nicht verwenden“. Jetzt löscht ein gespeicherter Java-Wert diesen einen Startfehler (`javaInvalid`), andere Startfehler bleiben bis zum nächsten Start.

**Offen:**

- Klicksperre in den E2E-Tests: `play` (zweiter Klick auf „Spielen“ nach dem Abbrechen) und `tray` (zweiter Klick auf „Sofort beenden und schließen“) waren in allen Läufen nach den Spec-Korrekturen grün (Zahlen im Bericht task-22-part2-report.md, Teil 2b). Ein grüner Lauf zeigt, dass der zweite Klick nichts ausgelöst hat; ob ihn die Sperre verworfen hat oder ob er nie ankam, ist über WebDriver nicht zu unterscheiden.
- Rest von Task 22 Teil 2: das Infobereich-Symbol selbst, sein Menü, wie Windows es zeichnet, und „Beenden“ ohne laufendes Spiel (die E2E-Tests rufen dieselben Handler über die Anfragedatei auf); Schließen genau im Moment des Festschreibens eines Starts (Zeitfenster zu kurz für einen Handgriff); Darstellung bei 125 % Skalierung, Zoom 150 % und unter 880 CSS-Pixeln (Zoom-Tasten erreichen die WebView2 über agentfenster nicht, die Mindestgröße 960 × 600 liegt über der Schmal-Grenze); Tastensperre (F5, Strg+R, F12 …) im Release-Build; Titelleiste im Systemdesign; Schwärzung mit einem echten Microsoft-Token.
- Beim Projektinhaber: Redirect-URI `http://localhost` unter "Mobile and desktop applications" in der Azure-App eintragen; Mojang-Freigabe der App-ID (bis dahin ist keine echte Anmeldung geprüft); endgültiges Logo statt des Platzhalters `apps/desktop/brand/mark.svg`; Code-Signing (nicht in Phase 4, ungesignierte Builds lösen SmartScreen-Warnungen aus, siehe 12); Entscheidung über Push und Merge der Phase-Branches; Papierkorb-Sonderfälle (Netzlaufwerk, FAT32, Richtlinien) an Testvolumes.

### Stand Phase 5 (03.12.2026)

Version 0.2.0 (Desktop-App und Rust-Crates; der Begleitmod bleibt unverändert). Kein Release und kein Tag.

**Umgesetzt** (Kern `crates/hengst-core`, Desktop-App `apps/desktop`):

- Suche nach Mods auf Modrinth und CurseForge (Filter nach Spielversion und Loader der Instanz, Kategorie, „Mehr laden“).
- Installieren mit Abhängigkeiten über einen Installationsplan (Dateien, Größen, Abhängigkeiten), mit Fortschritt und Abbrechen.
- Aktivieren und Deaktivieren, Entfernen (in den Papierkorb).
- Updates suchen und gesammelt einspielen.
- `.mrpack`-Import aus einer lokalen Datei mit Vorschau, Warnung vor Dateien ohne Plattform-Herkunft und Fortschritt.
- Oberfläche: Ansicht „Inhalte“ („Installiert“ und „Entdecken“) und Import-Dialog „Modpack importieren“ in der Instanzliste.
- Dateisperre für `accounts.json` zwischen Desktop-App und CLI (siehe 8).
- Hinweise des Kerns im Fortschrittsfeld sind jetzt Übersetzungsschlüssel und erscheinen in der Sprache der Oberfläche; die CLI druckt weiter Englisch.

**Wie geprüft:**

- Automatisch: Rust-Tests des Workspace (997 mit allen Features, 21 ignoriert; Dienste gemockt über `hengst-mock` und wiremock), 936 Frontend-Tests (Vitest), Clippy und Formatprüfung. Das sind Tests gegen Mocks.
- E2E über WebDriver gegen die echte App mit `hengst-mock` (auf dem normalen Desktop des freigegebenen Rechners, eigene Temp-Daten): alle 13 Spec-Dateien (die elf der Phase 4 plus `content.e2e.ts` und `pack.e2e.ts`) mit 49 Tests liefen auf dem Endstand der Phase dreimal hintereinander grün, je etwa 2 min 20 s. Der erste Lauf der neuen Specs fand zwei Produktfehler (siehe unten), die übrigen Fehler lagen in Specs und Testhilfen.
- Echt gegen Modrinth (03.12.2026, Debug-Build mit `dev-offline`, Entwicklungskonto, eigener Datenordner, Ton aus, unsichtbarer Agent-Desktop), Instanz Fabric 1.21.11 mit Fabric Loader 0.20.1:
  - Suche in „Inhalte“ > „Entdecken“ mit echten Treffern, „Mehr laden“ („20 von 137 angezeigt“ für „mod menu“).
  - Installationsplan für Mod Menu mit zwei Abhängigkeiten (Placeholder API, Fabric API), Dateien und Größen; Installieren legte die drei Dateien in `mods` ab, die Liste zeigte sie mit Herkunft „Modrinth“.
  - Deaktivieren und Aktivieren (Datei wird zu `.jar.disabled` und zurück), Updates suchen („Alle Mods sind aktuell.“).
  - Spielstart mit den Mods: Fabric lud 50 Mods samt Mod Menu, Placeholder API und Fabric API, Texturen geladen, kein Crash-Report, sauber beendet.
  - `.mrpack`-Import von Fabulously Optimized 12.3.0 für 1.21.11: Auswahl im Windows-Dateidialog, Vorschau (Name, Pack-Version, Spielversion, Loader Fabric 0.19.3, 50 Dateien, 45,9 MB), neue Instanz mit 48 Mods, Spielstart mit 149 geladenen Mods ohne Crash-Report.
  - Abbrechen direkt nach „Importieren“: Dialog zu, kein Instanzordner, keine halben Dateien.
  - CurseForge ohne Key zeigt „CurseForge ist in diesem Build nicht verfügbar“.
- Sicht am echten Fenster: „Installiert“ mit 500 Mods (davon ein Titel aus 200 Zeichen) bei 1366 × 768 Deutsch hell und 960 × 600 Englisch dunkel, Installationsplan bei 960 × 600 Englisch dunkel: nichts abgeschnitten, Spalten bleiben stehen, die Liste ist virtualisiert.
- Gefundene und behobene Produktfehler: Entfernen lehnte jede einzelne Mod-Datei ab (die Papierkorb-Vorprüfung konnte nur Ordner messen); die Logansicht blieb nach dem Wechsel des Laufs über dem Ende stehen; die Versionsauswahl im Installationsplan war leer; „Inhalte“ zeigte nach dem Import und Start eines Modpacks weiter die vorige Instanz (die Ansicht folgt jetzt der Auswahl der App, sobald sich diese ändert); von Hand hinzugefügte Mods zeigten ihren Dateinamen doppelt.

**Nicht geprüft:**

- Entfernen einer Mod in der echten App gegen echte Daten (nur der E2E-Test gegen den Mock).
- Ein Forge- oder NeoForge-Modpack.
- Der Warnbereich des Imports mit einem echten Pack (Fabulously Optimized bringt keine Dateien ohne Plattform-Herkunft mit; abgedeckt nur durch `pack.e2e.ts`).
- CurseForge mit einem Key.
- Tastaturreihenfolge, sichtbarer Fokus und Live-Regionen von Hand; Scrollen der Liste mit 500 Mods von Hand.
- Ein Update von Anfang bis Ende gegen echte Daten (nur Updates suchen, ohne Treffer).

**Bekannte Grenzen:**

- Abhängigkeiten werden mit ihrem Versionsnamen statt mit dem Projekttitel benannt (etwa „2.8.2+1.21.10“ für Placeholder API), im Installationsplan und in der Liste. Seit Phase 6 für neue Installationen behoben (siehe Stand Phase 6).

- Weiterleitungen eines Downloads werden nur für die erste URL gegen die erlaubten Hosts geprüft; der Hash legt den Inhalt fest.
- Updates prüfen nicht, ob die gefundene Version neuer ist als die installierte. Seit Phase 6 für Mods behoben, die ab Phase 6 installiert wurden (siehe Stand Phase 6).
- `replace_file` versucht es bis zu 3,2 s erneut und blockiert in dieser Zeit einen Arbeitsthread.
- Keine Symbole aus dem Netz (die CSP erlaubt keine fremden Bildquellen).
- CurseForge nur mit einem API-Key, der beim Bauen eingebunden wird; ohne Key gibt es nur Modrinth.
- Legacy Fabric hat keine CurseForge-Suche.
- Nur Mods, keine Resourcepacks und Shaderpacks.
- Modpacks nur aus einer lokalen `.mrpack`-Datei, nicht aus der Suche und nicht von CurseForge.

### Stand Phase 6 (05.12.2026)

Version 0.3.0 (Desktop-App und Rust-Crates; der Begleitmod bleibt unverändert). Kein Release und kein Tag.

**Umgesetzt:**

- Leistungsprofile „Vanilla“, „Ausgewogen“ und „Max FPS“ aus dem Katalog `data/fps-profiles.json` (siehe 4), aufgelöst über Modrinth mit allen Abhängigkeiten in einem gemeinsamen Plan. Release vor Beta vor Alpha; wird eine Vorabversion genommen, sagt der Plan das. Nicht verfügbare Plätze werden übersprungen und genannt. Unverträgliche Mods (etwa Sodium neben OptiFine) werden nicht nebeneinander installiert. Ein Profil fügt nur hinzu, installierte Mods bleiben, wie sie sind. Das zuletzt angewendete Profil steht in `instance.json`.
- Erneutes Anwenden eines Profils plant fehlende Pflicht-Abhängigkeiten schon installierter Mods nach (etwa nach einer abgebrochenen Installation). Liegt eine Datei gleichen Namens schon vor (im Buch unter einer anderen Plattform oder von Hand in `mods/`, auch deaktiviert), wird sie nicht doppelt geplant.
- Automatischer Arbeitsspeicher aus RAM und Zahl der aktivierten Mods (Tabelle in 5), in der App ein Schalter, standardmäßig an; ein früher bewusst gewählter Wert bleibt bei der Umstellung wirksam.
- Speicherbereinigung: Automatisch (abgestimmtes G1), G1, ZGC (ab Java 21; mit älterem oder eigenem Java bleibt G1, mit Hinweis), Keine Vorgabe. Bringt die Spielversion eigene GC-Flags mit, setzt der Launcher keine. Regel für ZGC als Standard und Ergebnis siehe Messwerte.
- Prozesspriorität „Höher als normal“ als Schalter.
- Grafikvorgabe „Hohe Leistung“ für die gestartete Java-Datei als Schalter, standardmäßig aus (was geschrieben wird: 8).
- Messmodus der Begleitmod (`docs/begleitmod-spec.md`, 13) und `hengst bench`: je Profil eine eigene Messinstanz, ein erster Lauf legt die Welt an und zählt nicht, danach die Läufe abwechselnd, nur Läufe mit vollem Fokusanteil zählen, am Ende eine Tabelle mit Medianen.
- Desktop-App: Profilwahl im Anlegen-Dialog (mit Loader ist „Max FPS“ vorausgewählt, ohne Loader sind die Profile gesperrt mit Begründung), danach der Plan mit Hinweisen und „Profil installieren“; in „Inhalte“ die Profilzeile und „Profil anwenden“; in den Einstellungen unter „Leistung“ Speicherautomatik, Speicherbereinigung, Priorität und Grafikvorgabe mit Statuszeile.
- CLI: `hengst profile list|apply`, `hengst bench`, bei `hengst launch` `--memory`, `--gc`, `--priority`.
- Updates werden nur noch für später veröffentlichte Versionen angeboten (gilt für Mods, die ab jetzt installiert werden; ältere Einträge ohne Datum verhalten sich wie bisher).
- Abhängigkeiten tragen im Plan und in der Liste ihren Projekttitel statt des Versionsnamens (für neue Installationen; fehlt der Titel, bleibt der Versionsname).
- Einblendungen (Toasts) nehmen keine Klicks an, solange ein modaler Dialog offen ist; ein Klick auf den Dialog darunter kommt an.

**Wie geprüft:**

- Automatisch: Rust-Tests des Workspace (1134 mit allen Features, 21 ignoriert; Dienste gemockt), 984 Frontend-Tests (Vitest), Clippy und Formatprüfung. Das sind Tests gegen Mocks.
- E2E über WebDriver gegen die echte App mit `hengst-mock`: alle 15 Spec-Dateien liefen auf dem Endstand dreimal hintereinander grün (je rund 2 min 40 s bis 3 min 10 s). Ein vorheriger Lauf unter fremder Last (12 min) hatte zwei rote Spec-Dateien (`play`, `tray`) mit Zeitrennen in den Specs; ohne Änderung danach grün.
- Profile echt gegen Modrinth über die CLI (Debug-Build mit `dev-offline`, Fabric Loader 0.20.1): Fabric 1.21.11 und 26.3 „Max FPS“ installierten je neun Profil-Mods plus Fabric API und Cloth Config API als Abhängigkeiten (auf 26.3 mit dem Hinweis, dass ScalableLux nur als Alpha vorliegt), Fabric 1.21.11 „Ausgewogen“ vier Mods, Legacy Fabric 1.8.9 nichts (alle Plätze nicht verfügbar). Spielstarts mit diesen Instanzen ohne Crash-Report.
- In der echten App (Debug-Build mit `dev-offline`, unsichtbarer Agent-Desktop): Anlegen mit Profil (Fabric 1.21.11, „Max FPS“: 11 Dateien, 8,9 MB, installiert), Profilzeile und „Profil anwenden“ mit Wechsel auf „Ausgewogen“ und zurück, die Leistungs-Einstellungen in Deutsch dunkel bei 960 × 600 und Englisch hell bei 1366 × 768. Zwei Spielstarts aus der App: Java-Prozess als Kind der App mit Priorität „Höher als normal“, `-Xmx3072M -Xms512M` (automatisch, 11 Mods) und den G1-Flags.
- Grafikvorgabe in der App einmal echt geschrieben und zurückgenommen: Statuszeile „Wird beim nächsten Spielstart eingetragen.“, nach dem Start „Für 1 Java-Datei eingetragen.“, nach dem Ausschalten „Nicht eingetragen.“. Eine Wirkung auf die Bildrate ist auf diesem Rechner mit einer Grafikkarte nicht messbar.
- Speicher der Web-Ansicht bei laufendem Spiel (Summe der Private Bytes der WebView2-Prozesse der App): mit verstecktem Fenster und niedriger Speicherstufe 194,6 MB, mit sichtbarem Fenster 195,8 MB (Rückgang 0,6 %); der Arbeitssatz fiel von 356 auf 42 MB. Verglichen wurde mit einem sichtbaren Fenster, nicht mit einem versteckten ohne Speicherstufe (dieser Start ließ sich auf dem Agent-Desktop nicht herstellen). Die Änderung wurde zurückgenommen (Schwelle war 10 % Private Bytes).
- Messungen mit `hengst bench`: siehe unten.
- Gefundene und behobene Fehler in den echten Läufen: `hengst bench` fand die API-Mod nicht (Slug statt Modrinth-Id); der AFK-Begrenzer des Spiels drosselte die unberührte Messwelt (jetzt `inactivityFpsLimit:"minimized"`, dazu `onboardAccessibility:false`); die API-Mod wurde zweimal geplant, die Installation brach mittendrin ab, und erneutes Anwenden holte die fehlende Abhängigkeit nicht nach (beides behoben); der Fokus-Test des Messmodus auf 26.3 meldete Fokus ohne Tastaturfokus (behoben, siehe unten). Bei der Durchsicht gefunden und behoben: Beim erneuten Anwenden wurde der Dateiname einer Abhängigkeit vor seiner Prüfung auf der Platte gesucht; ein absoluter oder UNC-Name aus einer Plattformantwort führte damit aus `mods/` hinaus. Jetzt wird nur ein geprüfter Name gesucht, ein unsicherer lehnt den Plan ab.

**Messwerte** (ein Rechner, eine NVIDIA-Grafikkarte, Treiber 621.01 laut Log von ImmediatelyFast, Modell von Prozessor und Grafikkarte nicht festgehalten; Messung in der Nacht vom 04. auf den 05.12.2026, 1.8.9 am 05.12.2026). Einstellungen aller Läufe: Fenster 854 × 480, Sichtweite 12, VSync aus, Bildratenbegrenzung aus (260), Ton 0, Welt `hengst-bench` mit Seed 20261203, Kreativ, friedlich, Mittag, klares Wetter, Tages- und Wetterzyklus und Mob-Spawning aus, Kamera dreht 6° je Sekunde bei Nickwinkel 0, 30 s Vorlauf, 60 s Messung, Speicher automatisch (3072 MB), G1. Je Profil ein erster Lauf, der die Welt anlegt und nicht zählt; danach abwechselnd. Avg FPS und 1 %-Low sind der Median der gezählten Läufe (bei zwei Läufen deren Mittel). Mods: geladene Mods der obersten Ebene ohne Spiel, Java und Loader, mit API-Mod und Begleitmod.

Fabric 1.21.11 (Java 21.0.13.1):

| Profil | Gezählte Läufe | Avg FPS | 1 %-Low FPS | Median Frame ms | p99 Frame ms | Mods |
|---|---|---|---|---|---|---|
| Vanilla | 2 | 913,6 | 366,6 | 1,03 | 2,17 | 3 |
| Ausgewogen | 3 | 1048,4 | 481,9 | 0,89 | 1,73 | 7 |
| Max FPS | 3 | 1060,7 | 407,6 | 0,83 | 1,98 | 13 |

Alle Läufe: Vanilla 858,9 / 968,3 (ein dritter Lauf ungültig, Fenster verlor den Fokus), Ausgewogen 1092,1 / 980,2 / 1048,4, Max FPS 1161,2 / 1057,5 / 1060,7; erste Läufe 988,1 / 1060,1 / 1130,4. Beide Profile liegen über Vanilla. Die Streuung zwischen den Läufen eines Profils (Vanilla 859 bis 968, Max FPS 1058 bis 1161) ist so groß wie der Abstand zwischen „Ausgewogen“ und „Max FPS“: Eine Reihenfolge zwischen diesen beiden belegen die Zahlen nicht.

Fabric 26.3 (Java 25.0.5.1):

| Profil | Gezählte Läufe | Avg FPS | 1 %-Low FPS | Median Frame ms | p99 Frame ms | Mods |
|---|---|---|---|---|---|---|
| Vanilla | 3 | 1031,7 | 377,8 | 0,88 | 2,05 | 3 |
| Ausgewogen | 3 | 1100,4 | 339,6 | 0,79 | 2,21 | 7 |
| Max FPS | 0 | – | – | – | – | 13 |

Alle Läufe: Vanilla 773,9 / 1038,5 / 1031,7, Ausgewogen 942,8 / 1100,4 / 1173,1; erste Läufe 948,2 / 1088,5. Für „Max FPS“ gibt es keine gezählte Reihe. Die erste Reihe ergab dreimal 59,9 FPS: Dynamic FPS begrenzt ein Fenster ohne Tastaturfokus, über dem der Mauszeiger steht, auf 60 FPS, und der Fokus-Test des Messmodus auf 26.3 meldete Fokus, obwohl das Fenster nie den Tastaturfokus hatte (das Spiel setzt seinen Fokus-Zustand beim Start auf „ja“ und ändert ihn nur bei Fokus-Ereignissen). Der Test liest auf 26.x jetzt den echten Tastaturfokus des Fensters. Danach wurden die weiteren Läufe richtig als ohne Fokus verworfen, weil Windows in dieser Sitzung das Fenster eines neu gestarteten Spiels nicht nach vorn holte. Ein nicht gezählter erster Lauf mit dem Fenster vorn ergab 1424,8 FPS (1 %-Low 629,4), ein weiterer im Versuch mit geänderter Dynamic-FPS-Einstellung 1310,4 FPS. Folge für die übrigen Reihen: Vanilla und Ausgewogen auf 26.3 liefen vor dieser Korrektur. Sie haben keine Bildratenbegrenzung für ein Fenster im Hintergrund, ihre Zahlen sind davon also nicht gedrückt; dass das Fenster während der ganzen Messung vorn war, ist für sie aber nicht belegt.

Legacy Fabric 1.8.9 (Java 1.8.0_51):

| Profil | Gezählte Läufe | Avg FPS | 1 %-Low FPS | Median Frame ms | p99 Frame ms | Mods |
|---|---|---|---|---|---|---|
| Vanilla | 3 | 550,7 | 195,6 | 1,61 | 4,08 | 3 |

Alle Läufe: 550,7 / 582,3 / 516,2; erster Lauf 531,7. Nur Vanilla gemessen: Für Legacy Fabric 1.8.9 gibt es auf Modrinth keine Profil-Mod, alle drei Profile sind dort dieselben Dateien. Das Spielfenster war in keiner Stichprobe vorn, trotzdem zählten alle Läufe als mit Fokus (der Fokus-Test auf 1.8.9 ist kein Beleg für Fokus). Vanilla 1.8.9 hat für ein Fenster im Hintergrund keine Bildratenbegrenzung, die Zahlen sind davon nicht gedrückt; dass das Fenster vorn war, ist nicht belegt.

G1 gegen ZGC (Fabric 1.21.11, „Max FPS“, je 3 gezählte Läufe, zwei Aufrufe direkt nacheinander, nicht abwechselnd):

| GC | Avg FPS je Lauf | Median Avg FPS | 1 %-Low je Lauf | Median 1 %-Low |
|---|---|---|---|---|
| G1 (abgestimmte Flags) | 1068,0 / 1058,2 / 1134,6 | 1068,0 | 427,2 / 423,6 / 492,9 | 427,2 |
| ZGC (generational) | 1088,4 / 1090,5 / 1079,5 | 1088,4 | 443,0 / 487,1 / 436,7 | 443,0 |

Regel: ZGC wird Standard nur, wenn sein Median der Avg FPS nicht unter G1 liegt und sein Median des 1 %-Low auf beiden Versionen (1.21.11 und 26.3) mindestens 5 % über G1 liegt. Auf 1.21.11: Avg FPS +1,9 % (erfüllt), 1 %-Low +3,7 % (nicht erfüllt). Die Regel scheitert damit schon an 1.21.11; „Automatisch“ bleibt G1. Das Paar auf 26.3 wurde nicht gemessen.

Einordnung: Das sind Zahlen von einem Rechner, in einem sehr kleinen Fenster und bei sehr hohen Bildraten in einer leichten Szene. Sie zeigen, dass die Profile hier keine Bildrate kosten und etwas gewinnen (1.21.11 rund 15 %, 26.3 rund 7 % für „Ausgewogen“ gegenüber Vanilla), nicht, was ein Spieler in einer schweren Szene gewinnt. Der in 5 erwartete Faktor 2 bis 5 ist damit nicht belegt.

**Nicht geprüft:**

- Eine gezählte Messreihe „Max FPS“ auf 26.3 und das G1/ZGC-Paar auf 26.3.
- Dass das Spielfenster bei den Reihen Vanilla und Ausgewogen auf 26.3 und Vanilla auf 1.8.9 die ganze Messung vorn war (siehe oben).
- Messungen in einer schweren Szene, bei größerer Fenstergröße oder auf einem zweiten Rechner.
- Die Grafikvorgabe auf einem Laptop mit zwei Grafikkarten (Wirkung auf die Bildrate).
- Profile mit NeoForge, Forge oder Quilt; alle Spielversionen außer Fabric 1.21.11, Fabric 26.3 und Legacy Fabric 1.8.9.
- CurseForge als Quelle für Profil-Mods (kein Key).
- Ein Messlauf aus der App (es gibt ihn nur in der CLI).
- Umbruch der GC-Segmente bei kleiner Fenstergröße (in der echten App nicht sichtbar, die Ansicht ließ sich nicht scrollen); Fokus nach dem Schließen des Anlegen-Dialogs.
- Der Speicher der Web-Ansicht mit verstecktem Fenster ohne niedrige Speicherstufe.
- Rest aus Phase 4 und 5 (siehe dort), soweit oben nicht genannt.

**Bekannte Grenzen:**

- Lücken im Katalog: keine ModernFix-Version in irgendeinem Bereich; „Max FPS“ gleich „Ausgewogen“ in 1.13 bis 1.16.5; in 1.18 bis 1.20.4 fehlen ImmediatelyFast und Krypton, in 1.17 ImmediatelyFast und More Culling; 1.12.2 Celeritas und Vintagium nie verfügbar ohne CurseForge-Key; Legacy Fabric 1.8.9 und 1.12.2 ohne Profil-Mod; Celeritas für 1.8.9 nicht aufgenommen (kein Beleg).
- Ohne CurseForge-Key lösen Profile nur über Modrinth auf.
- Eine Abhängigkeit, die schon unter einem anderen Dateinamen von der anderen Plattform installiert ist, wird beim erneuten Anwenden noch einmal geplant (der Katalog kennt keine Zuordnung zwischen den Plattformen).
- „Profil anwenden“ mit einem kleineren Profil entfernt keine Mods des früheren Profils; die App sagt, dass sie unter „Installiert“ zu entfernen sind.
- `hengst bench` kann das Spielfenster nicht selbst nach vorn holen; ohne Vordergrund werden Läufe auf 1.21.11 und 26.3 als ohne Fokus verworfen. Auf 1.8.9 erkennt der Messmodus fehlenden Fokus nicht.
- Dynamic FPS (in „Max FPS“) begrenzt ein Spielfenster im Hintergrund, über dem der Mauszeiger steht, auf 60 FPS, ohne Mauszeiger stärker. Das ist der Zweck der Mod, für Messungen aber eine Falle.
- Anlegen-Dialog bei 1366 × 768: Die Fehlerzeile zu einem zu langen Namen liegt unter dem sichtbaren Bereich des Dialogs (nur ihr roter Rand ist zu sehen).
- Die Profile wurden nur mit Fabric echt installiert und gestartet.
- Messmodus in der App erst mit der Auslieferung der Begleitmod (Phase 7).

| Phase | Inhalt | Ergebnis |
|---|---|---|
| 0 Vorbereitung | Name, Repo, Lizenz, Azure-Antrag, CurseForge-Antrag, CI-Gerüst | Leeres Repo mit Build und Test-Pipeline |
| 1 Kern | Versionsliste, Downloads, Java-Verwaltung, Vanilla-Start aller Bereiche (zuerst Offline-Test intern mit Dev-Token) | CLI startet jede Version |
| 2 Login | Microsoft-Login mit freigegebener App, Mehrfachkonten | Start mit echtem Konto |
| 3 Loader | Fabric, Quilt, NeoForge, Forge, Legacy Fabric | Modded-Start |
| 4 Oberfläche MVP | Startseite, Instanzen, Log, Einstellungen | **v0.1 MVP** (Windows) |
| 5 Inhalte | Modrinth- und CurseForge-Suche, Install, Updates, .mrpack | v0.2 |
| 6 FPS | Profile, JVM-Tuning, Benchmark | v0.3 mit Messwerten |
| 7 In-Game | Begleitmod M0 bis M8 (docs/begleitmod-spec.md), Auslieferung über den Launcher | v0.4 |
| 8 Ausbau | Server, Crash-Analyse, Backups, Skins, Import, Deep Links, i18n | v0.9 Beta |
| 9 Release | Linux/macOS, Signatur, Auto-Update, Website, Security-Review | **v1.0** |

Phasen 1 und 5 können parallel laufen (unabhängige Crates), ebenso 6 und 7.

## 12. Risiken

| Risiko | Folge | Gegenmittel |
|---|---|---|
| Azure-Freigabe dauert oder wird abgelehnt | Kein Login für Nutzer | Sofort beantragen; Entwicklung läuft mit eigenem Test-Token weiter |
| CurseForge-Key abgelehnt | Nur Modrinth | Modrinth-first bauen, CF als Anbieter-Modul nachrüsten |
| Forge-Installer ändern sich | Modded-Start bricht | Installer-Prozessoren generisch ausführen wie Prism, Tests pro Version |
| Performance-Mods hinken neuen Versionen hinterher | Weniger FPS direkt nach Updates | Profil fällt automatisch auf "was verfügbar ist" zurück, Hinweis in der UI |
| Umfang zu groß | Nie fertig | MVP strikt, Rest nach Priorität |
| Code-Signing fehlt | SmartScreen-Warnung | Später SignPath (gratis für OSS) beantragen |

## 13. Offene Entscheidungen

1. Name und GitHub-Ort: `clemensjl`, öffentlich. Name "Hengst Client" (31.10., "Swift Launcher" wegen Namenskollision verworfen)
2. Entschieden 31.10.: Eigenbau mit Tauri 2 und Rust
3. Entschieden 20.11.2026 (ersetzt 31.10.): eigene Begleitmod statt AxolotlClient, siehe docs/begleitmod-spec.md
4. Entschieden 31.10.: GPL-3.0
5. ~~Plattformen im MVP~~ Entschieden 31.10.: nur Windows im MVP, Linux/macOS zu v1.0
6. Entschieden 31.10.: Cosmetics mit eigenem Backend ja. Kommt nach v0.4 als eigene Phase (Cape/Hut-Server, Darstellung über Begleitmod, nur für Nutzer des Launchers sichtbar, kein Pay-to-win)
7. Entschieden 31.10.: vorerst nur Clemens
