# Begleitmod: Spezifikation

Stand 22.11.2026 (M1a). Ersetzt PLAN.md Entscheidung 13.3 ("AxolotlClient bündeln"): Hengst Client bekommt eine eigene Client-Mod mit 50 Funktionen, von Grund auf geschrieben, gleichzeitig für die Spielversionen **1.8.9, 1.21.11 und 26.3**. Ort im Repo: `mod/`. Lizenz wie das Repo: GPL-3.0-or-later.

Alle Fakten zur Toolchain unten sind am 20.11.2026 gegen Primärquellen geprüft (Quelle steht daneben). Was nicht prüfbar war, steht als **ungeprüft** da.

## 1. Ziele

1. 50 Funktionen (Liste in Abschnitt 7) auf drei Spielversionen, mit einer gemeinsamen Codebasis für alles, was nicht vom Spiel abhängt.
2. Korrekt: Verhalten jeder Funktion ist auf allen Versionen gleich, wo die Version es zulässt, und in der Matrix (Abschnitt 7) ausdrücklich anders, wo nicht.
3. Billig zur Laufzeit: keine Allokation pro Frame im HUD-Pfad, keine Reflection in heißen Pfaden, Mixins so schmal wie möglich, abgeschaltete Funktionen kosten nichts (Regeln in Abschnitt 8).
4. Regelkonform: keine Funktion gibt einen Vorteil über Vanilla-Information hinaus. Funktionen, die Server teils verbieten, lassen sich je Server abschalten und werden über eine mitgelieferte Sperrliste automatisch gesperrt (Abschnitt 9).
5. Testbar: Kernlogik läuft in JUnit ohne Spiel; jede Version hat eine konkrete Prüfung im echten Spiel.

## 2. Nicht-Ziele

- Kein Code aus geschlossenen Clients (Lunar, Feather, Badlion), auch keine dekompilierten Teile oder Assets daraus. Funktionsideen sind frei, Umsetzung ist eigen.
- Keine weiteren Spielversionen in dieser Spezifikation (neue Version = eigener Plan, siehe 4.4).
- Keine Forge-/NeoForge-/Quilt-Varianten der Mod. Quilt Loader lädt Fabric-Mods ohnehin, wird aber nicht getestet.
- Keine Cosmetics (eigene Phase laut PLAN.md 13.6), keine Server-Anbindung, kein Netzwerkverkehr der Mod (Ausnahme später: optionales Server-Signal zum Abschalten, Abschnitt 9.4).
- Keine Entity-Radar-, X-Ray-, Höhlen-Minimap-, Auto-Klick- oder Hilfsfunktionen, die über Vanilla-Information hinausgehen.
- Keine eigene Benchmark-Szene mit Kameraflug. Der Messmodus von Phase 6 (Drehteller am Spawn, nur mit Systemeigenschaft) steht in Abschnitt 13; Kameraflüge kommen frühestens mit M4.

## 3. Toolchain je Version (geprüft 20.11.2026)

| | 1.8.9 | 1.21.11 | 26.3 |
|---|---|---|---|
| Loader | Legacy Fabric (Fabric Loader 0.20.1, Intermediary `net.legacyfabric:intermediary:1.8.9`) [1] | Fabric Loader 0.20.1 (stabil) [2] | Fabric Loader 0.20.1 [2] |
| Gradle-Plugin | `net.fabricmc.fabric-loom-remap` 1.16.x + `legacy-looming` 1.16.1 ("Version must be the same as fabric-loom's") [3][4] | `net.fabricmc.fabric-loom-remap` 1.19.4 [5][6] | `net.fabricmc.fabric-loom` 1.19.4 (nicht remappend) [5][6] |
| Mappings | Legacy Yarn `1.8.9+build.604` [7] | Mojang (`loom.officialMojangMappings()`), Laufzeit Intermediary [8] | keine: das Spiel ist unverschleiert, Mojang-Namen sind die echten Namen; `intermediary` ist `0.0.0`, Yarn für 26.3 ist leer, die Versions-JSON hat keine `client_mappings` [2][9][10] |
| API | Legacy Fabric API `1.13.5+1.8.9` (letzte für den Loader `legacy-fabric`, 31.05.2026) [11][12] | Fabric API `0.141.6+1.21.11` [13] | Fabric API `0.166.2+26.3` [13] |
| Java bauen | Gradle-JVM JDK 25, `options.release = 8` (wie im Legacy-Fabric-Beispiel) [3] | JDK 25, `release = 21` [8] | JDK 25, `release = 25` [6] |
| Java Ziel (Laufzeit des Spiels) | 8 (`jre-legacy`) [9] | 21 (`java-runtime-delta`) [9] | 25 (`java-runtime-epsilon`) [9] |
| Gradle | 9.8.2 (Wrapper der offiziellen Beispiel-Mods 1.21.11 und 26.3) [8]; Legacy-Beispiel nutzt 9.4.0, Loom 1.16 verlangt mindestens 9.4 [3][14] | 9.8.2 | 9.8.2 |
| Mod-Abhängigkeit in `fabric.mod.json` | `legacy-fabric-api` | `fabric-api` | `fabric-api` (die Mod-ID `fabric` gibt es ab 26.1 nicht mehr) [15] |

Aktuelle Gradle-Version ist 9.9.2 [16]; wir pinnen 9.8.2, weil die Fabric-Beispiele genau damit gebaut werden. Loom 1.19 ist das aktuelle Release (Tag 23.10.2026, 1.19.4 auf dem Maven), 1.20 ist Alpha [5][6].

**Was "unverschleiert" für uns heißt** [10][15]:
- 26.3 baut mit dem Plugin `net.fabricmc.fabric-loom`; `mappings` entfällt, `modImplementation` wird `implementation`, `remapJar` wird `jar`.
- Mixin-Ziele sind die echten Mojang-Namen. Es gibt keine Refmap für 26.3 und keine Übersetzung zur Laufzeit.
- 1.21.11 baut mit Mojang-Mappings und wird beim Packen nach Intermediary remappt. Loom 1.19 schreibt dabei die Mixin-Ziele direkt in die Annotationen um, eine Refmap gibt es nicht und braucht es nicht (geprüft 2026-11-21: die Jar läuft über den Launcher im Intermediary-Spiel). Weil beide Versionen im Quelltext Mojang-Namen nutzen, ist geteilter Quelltext möglich; die Unterschiede sind echte Umbenennungen von Mojang (Beispiele unten).
- Keine Mod für 1.21.11 oder älter läuft ohne Neukompilierung auf 26.x [15].

**Belegte Umbenennungen 1.21.11 → 26.3** (aus dem Quelltext der Fabric API, Zweige `1.21.11` und `26.3`) [17]:
- HUD: `HudElement.render(GuiGraphics, DeltaTracker)` → `HudElement.extractRenderState(GuiGraphicsExtractor, DeltaTracker)`.
- Zeichnen: `GuiGraphics.drawString(Font, String, int, int, int)` → `GuiGraphicsExtractor.text(Font, String, int, int, int)`; `fill`, `guiWidth()`, `guiHeight()`, `pose().pushMatrix()/scale()/popMatrix()` gibt es in beiden.
- Tasten: `KeyBindingHelper.registerKeyBinding(KeyMapping)` (Paket `client.keybinding.v1`) → `KeyMappingHelper.registerKeyMapping(KeyMapping)` (Paket `client.keymapping.v1`).
- Welt-Rendern: `WorldRenderEvents` (Paket `rendering.v1.world`) → `LevelRenderEvents` (Paket `rendering.v1.level`); `ClientWorldEvents` → `ClientLevelEvents`.
- In-Game-HUD-Klasse: `Gui` (1.21.11) → `Hud` (26.3). In 26.3 ist `Gui` die Bildschirmverwaltung mit `setScreen`; in 1.21.11 liegt `setScreen` auf `Minecraft`.
- `VanillaHudElements.STATUS_EFFECTS` → `MOB_EFFECTS`; `INFO_BAR_FOREGROUND` neu in 26.3.
- Eingabe: 26.3 nutzt SDL3 (`org.lwjgl:lwjgl-sdl:3.4.3` in der Versions-JSON [9], Klasse `com.mojang.blaze3d.platform.SDLEventHandler` [17]); `MouseHandler.onButton(long, MouseButtonInfo, int)` und `KeyboardHandler.keyPress(long, int, KeyEvent)` existieren in beiden Versionen [17].
- In den 26.3-Mixins der Fabric API taucht `VulkanGpuSurfaceMixin` auf [17]: 26.3 hat ein neues Render-Backend. Funktionen mit eigenem Shader oder Framebuffer-Zugriff (Motion Blur, Menü-Blur auf 1.8.9-Art, Glint) sind auf 26.3 die riskantesten.

### 3.1 1.8.9: Legacy Fabric statt Ornithe

**Entscheidung: Legacy Fabric.** Gründe:
1. Der Launcher unterstützt in Phase 3 Fabric, Quilt, Legacy Fabric, Forge und NeoForge, nicht Ornithe (Phase-3-Plan `docs/superpowers/plans/2026-11-20-phase-3-loader.md`). Mit Ornithe könnte der Launcher die Mod auf 1.8.9 nicht starten.
2. Legacy Fabric ist auf der Fabric-Meta-Ebene aktuell: Loader 0.20.1 für 1.8.9 [1], Legacy Looming 1.16.1 [4], Legacy Yarn build.604 [7], Legacy Fabric API 1.13.5+1.8.9 mit HUD-Callback, Tick-Events und Tastenregistrierung [11][18].

**Risiko, das der Mensch kennen muss:** Die Legacy-Fabric-API wird seit 01.11.2026 nur noch für den Loader `ornithe` veröffentlicht (Modrinth: 1.22.0 vom 01.11. bis 1.24.0 vom 20.11.2026 haben `loaders: ["ornithe"]`; die letzte Version für `legacy-fabric` ist 1.13.5 vom 31.05.2026) [12]. Der Standardzweig des API-Repos heißt `port/ornithe-gen-2` und baut auf Ornithe Feather, Calamus-Intermediary gen2 und OSL [18][19]. Legacy Fabric läuft also weiter, wird aber offenbar zu Ornithe hin verschoben. Folgen:
- Die 1.8.9-Variante bleibt auf Legacy Fabric API 1.13.5 eingefroren, bis der Launcher Ornithe kann.
- Der 1.8.9-Adapter ist so dünn, dass ein Wechsel auf Ornithe nur `mod/legacy/` betrifft (andere Klassennamen, z. B. Yarn `MinecraftClient` vs. Feather `Minecraft` [18]), nicht `common`.
- Empfehlung an den Menschen: Ornithe als Loader im Launcher nach Phase 3 einplanen (PLAN.md 3 und 4 führen ihn schon) und vor M3 neu entscheiden.

## 4. Architektur

```
mod/common   reines Java, Ziel Java 8, keine Spiel-Abhängigkeit
             Modul-Registry, Konfiguration und Profile (JSON), HUD-Layout-Modell,
             HUD-Editor-Logik, Einstellungs-UI-Modell, CPS/Combo/Timer/Speed-Logik,
             Server-Sperrlogik. JUnit 5.
mod/modern   Fabric, Stonecutter-Knoten 1.21.11 und 26.3, ein Quellbaum
             dünne Adapter: Rendern, Eingabe, Events, Mixins
mod/legacy   Legacy Fabric 1.8.9, eigener Quellbaum
             dünne Adapter wie oben
```

Die Adapter rufen `common` über eine kleine Fassade auf (`HengstCore`) und stellen ihm Plattform-Schnittstellen bereit (4.3). `common` kennt keine Minecraft-Klasse.

### 4.1 Mehrversions-Werkzeug

**1.21.11 und 26.3 teilen sich einen Quellbaum über Stonecutter 0.10** (Maven `dev.kikugie:stonecutter`, Release 0.10 vom 10.11.2026) [20]. Belegt aus dem Stonecutter-Quelltext (Zweig `0.10`): `stonecutter { create(rootProject) { versions("1.21.11", "26.3"); vcsVersion = "26.3" } }` [21]; Bedingungen per Kommentar (`//? if >=26.1 {`), Ersetzungen (`//~ if >=26.1 'GuiGraphics' -> 'GuiGraphicsExtractor'`, Beispiel steht so im README) [21]. Das Beispiel im Stonecutter-README ist genau unsere Umbenennung, das spricht für den Weg. Ein öffentliches Projekt nutzt Stonecutter bereits mit 26.2, 26.1.2 (unverschleiert) und 1.21.11 (verschleiert) in einem Baum [22].

Die zwei Loom-Varianten kommen aus demselben Artefakt `net.fabricmc:fabric-loom` (beide Plugin-Marker zeigen auf `fabric-loom:1.19.4`) [23]. Das Build-Skript lädt Loom einmal und wendet je Knoten `net.fabricmc.fabric-loom` (26.3) oder `net.fabricmc.fabric-loom-remap` (1.21.11) an. Abhängigkeiten werden mit `add(remap ? "modImplementation" : "implementation", ...)` gesetzt, der Ergebnis-Task ist `remapJar` bzw. `jar`. Ein Zusatz-Plugin (loom-back-compat [22]) ist nicht nötig.

**1.8.9 kann nicht in denselben Baum:** andere Loom-Version (1.16 statt 1.19, Legacy Looming hängt fest an 1.16) [3][4], anderes Java-Ziel (8), andere Namen (Legacy Yarn statt Mojang), andere API. 1.8.9 ist deshalb ein eigener Gradle-Build `mod/legacy`. Gemeinsam ist nur `common`.

**Ungeprüft:** ob zwei Loom-Versionen (1.19.4 und 1.16.x) in einem Composite-Build nebeneinander laufen. Gradle lädt die Skripte jedes eingebundenen Builds in einem eigenen Classloader; der Plan prüft das in Task 1 und fällt sonst auf getrennte Aufrufe (`gradlew -p legacy build`) zurück.

### 4.2 Gradle-Layout unter `mod/`

```
mod/
  settings.gradle            Composite-Wurzel: includeBuild("common"), ("modern"), ("legacy")
  build.gradle               Sammel-Task buildAll (alle drei Jars nach mod/dist/)
  gradle.properties          mod_version, maven_group
  gradlew, gradlew.bat, gradle/wrapper/  Gradle 9.8.2
  common/
    settings.gradle, build.gradle         java-library, release 8, JUnit 5
    src/main/java/io/github/clemensjl/hengst/mod/common/...
    src/main/resources/hengst/server-restrictions.json   (ab M4)
    src/test/java/...
  modern/
    settings.gradle          pluginManagement (Fabric-Maven), Stonecutter 0.10, versions 1.21.11 + 26.3
    stonecutter.gradle       Stonecutter-Controller, aktive Version 26.3
    build.gradle             je Knoten Loom-Variante, Java-Release, Abhängigkeiten
    versions/1.21.11/gradle.properties   minecraft_version, fabric_api_version, java_release=21, loom_remap=true
    versions/26.3/gradle.properties      minecraft_version, fabric_api_version, java_release=25, loom_remap=false
    src/main/java/io/github/clemensjl/hengst/mod/modern/...
    src/main/resources/fabric.mod.json, hengst.mixins.json, assets/hengst/lang/*.json
  legacy/
    settings.gradle, build.gradle, gradle.properties     Loom-remap 1.16.x + legacy-looming 1.16.1
    src/main/java/io/github/clemensjl/hengst/mod/legacy/...
    src/main/resources/fabric.mod.json, hengst.mixins.json, assets/hengst/lang/*.lang
  dist/                      Build-Ergebnis, in .gitignore
```

- Mod-ID `hengst`, Name "Hengst", Paket `io.github.clemensjl.hengst.mod`. Jar-Namen `hengst-mod-<mod_version>+<mc>.jar`.
- `common` wird in jede Mod-Jar per Loom `include` (Jar-in-Jar) eingebettet. Es hat keine Laufzeitabhängigkeiten.
- JSON: `common` bringt einen eigenen kleinen JSON-Leser/-Schreiber mit. Grund: 1.8.9 liefert Gson 2.2.4, 1.21.11 Gson 2.13.2, 26.3 Gson 2.14.0 [9]; eine Gson-API, die in allen dreien gleich ist, wäre eine Wette, ein eigenes Gson in der Jar gibt Klassenkonflikte.
- Übersetzungen: `en_us` und `de_de`. Alle Texte der Mod-Oberfläche liegen als `hengst/lang/<code>.json` in `common` und werden von `common` selbst geladen (Sprache über `Platform.languageCode()`). Auflösung eines Sprachcodes: der Code wird klein geschrieben und muss 2 bis 16 Zeichen aus `a-z`, `0-9` und `_` haben, sonst gilt er als nicht unterstützt (Englisch) und erreicht nie den Klassenlader. Dann die Datei mit genau diesem Code, sonst die erste mitgelieferte Datei derselben Sprache (`de_at` und `de_ch` lesen `de_de`), sonst `en_us`. Fehlt in der gewählten Sprache ein Schlüssel, gilt der englische Text, fehlt er auch dort, wird der Schlüssel selbst gezeigt. Nur die Namen der Tastenbelegungen, die das Spiel im Steuerungsmenü selbst übersetzt, stehen zusätzlich in den Sprachdateien der Adapter (modern `.json`, 1.8.9 `.lang`).

### 4.3 Adapter-Schnittstellen (Java 8, Paket `io.github.clemensjl.hengst.mod.common.platform`)

```java
public enum GameVersion {
    V1_8_9("1.8.9"), V1_21_11("1.21.11"), V26_3("26.3");
    public String id();
}

/** Zeichenfläche für einen Frame. Koordinaten in skalierten GUI-Pixeln. */
public interface Canvas {
    int width();
    int height();
    int fontHeight();
    int textWidth(String text);
    void fill(int x1, int y1, int x2, int y2, int argb);
    void text(String text, int x, int y, int argb, boolean shadow);
    void pushTransform(float translateX, float translateY, float scale);
    void popTransform();
}

/** Lesender Blick auf den Spielzustand. Aufruf nur im Client-Thread. */
public interface GameView {
    boolean inWorld();
    double playerX();
    double playerY();
    double playerZ();
    float playerYaw();
    boolean hudHidden();          // F1
    boolean debugOverlayOpen();   // F3
    boolean screenOpen();         // irgendein Bildschirm offen (Chat, Inventar, Menü)
    String serverAddress();       // null: Einzelspieler, Hauptmenü oder noch keine Welt; sonst die Adresse, wie sie eingetragen wurde
    int pingMillis();             // vom Server gemeldete Latenz in ms; -1 im Einzelspieler, ohne Verbindung oder ohne eigenen Listeneintrag
    Object worldIdentity();       // Weltinstanz, nur per Referenz vergleichen und nicht behalten; null ohne Welt; neu bei Beitritt und Dimensionswechsel
    boolean reducedDebugInfo();   // Server oder Option verlangt reduzierte Debug-Infos (F3 ohne Position und Blickrichtung); false ohne Welt (9.1)
    default long memoryUsedBytes();   // belegter Heap der JVM (Runtime), ohne Allokation
    default long memoryMaxBytes();    // größtmöglicher Heap; Long.MAX_VALUE ohne Grenze
}

public enum GameKey { FORWARD, BACK, LEFT, RIGHT, JUMP, SNEAK, SPRINT, ATTACK, USE }

public interface InputView {
    boolean isDown(GameKey key);
    String keyLabel(GameKey key);   // Anzeigename der aktuellen Belegung, z. B. "W"
}

public enum UiKey { ESCAPE, ENTER, BACKSPACE, DELETE, TAB, LEFT, RIGHT, UP, DOWN, OTHER }

/** Ein Bildschirm, den common zeichnet; der Adapter stellt nur die Hülle. */
public interface UiScreen {
    void render(Canvas canvas, int mouseX, int mouseY, float partialTick);
    boolean mouseClicked(int mouseX, int mouseY, int button);
    boolean mouseReleased(int mouseX, int mouseY, int button);
    boolean mouseDragged(int mouseX, int mouseY, int button);
    boolean mouseScrolled(int mouseX, int mouseY, double amount);
    boolean keyPressed(UiKey key, boolean shift, boolean control);
    void closed();
}

public interface Platform {
    GameVersion version();
    GameView game();
    InputView input();
    java.nio.file.Path configDir();       // <Spielordner>/config
    String languageCode();                // aktuelle Spielsprache, z. B. "de_de" (1.8.9 meldet "de_DE"); null, solange das Spiel sie noch nicht geladen hat
    void logWarning(String message);
    void openScreen(UiScreen screen);     // ersetzt den aktuellen Bildschirm
    void closeScreen();
}

public interface TimeSource {
    long nanoTime();
    TimeSource SYSTEM = System::nanoTime;
}

/** Die Wanduhr hinter Uhr-artigen HUD-Modulen; für Tests ersetzbar. Beide Methoden sind für den Tick, nicht für den Frame. */
public interface WallClock {
    WallClock SYSTEM = ...;
    long currentTimeMillis();            // Millisekunden seit der Epoche, UTC
    int offsetMillis(long utcMillis);    // Versatz der lokalen Zeitzone zu UTC zu diesem Zeitpunkt, Sommerzeit eingeschlossen
}
```

Einstiegspunkte von den Adaptern in `common` (Klasse `io.github.clemensjl.hengst.mod.common.HengstCore`):

```java
public static HengstCore start(Platform platform, TimeSource time);
public void onClientTick();                               // Ende jedes Client-Ticks, 20 Hz
public void onFrame();                                     // genau einmal pro gerendertem Frame, auch unter F1 und bei offenen Bildschirmen (FPS-Zähler)
public void onHudRender(Canvas canvas, float partialTick); // aus dem HUD-Hook der Version; zählt keine Frames
public void onMouseButton(int button, boolean pressed);    // 0 links, 1 rechts, 2 Mitte
public void onOpenSettingsKey();
public void onOpenHudEditorKey();
public void onFeatureKey(int index, boolean down);         // jede Zustandsänderung einer Tastenbelegung aus keySpecs(), nach Index
public List<KeySpec> keySpecs();                           // die Belegungen, die die Adapter registrieren, in Indexfolge
public void shutdown();                                    // speichert offene Änderungen
```

**Tasten.** Jede Belegung ist ein `KeySpec(String id, DefaultKey defaultKey, KeySpec.Mode mode)` mit `Mode` `HOLD` (Funktion bekommt Drücken und Loslassen) oder `PRESS` (nur Drücken); `translationKey()` ist `"key.hengst." + id`, der Name, unter dem das Spiel die Belegung speichert. `DefaultKey` kennt `NONE` (unbelegt) und `RIGHT_SHIFT`; jeder Adapter bildet ihn auf seine Tastencodes ab. `FeatureCatalog.keys(GameVersion)` liefert die Liste: Index 0 `settings` (Standard Rechte Umschalttaste), Index 1 `hud_editor` (unbelegt), danach die Tasten der Funktionen, die diese Version unterstützt, in Nummernfolge (M1a: Index 2 `stopwatch.toggle`, 3 `stopwatch.reset`, beide unbelegt). Die Adapter registrieren genau diese Liste und melden je Tick und Belegung zuerst `onFeatureKey(i, true)`, wenn seit dem letzten Tick mindestens ein Klick gezählt wurde, dann `onFeatureKey(i, false)`, wenn die Taste nicht mehr gedrückt ist. Der Kern führt den Haltezustand: Ein Drücken zählt nur in einer Welt ohne offenen Bildschirm und nur, solange `FeatureState.on(<Nummer der Funktion>)` wahr ist; danach braucht es ein echtes Loslassen vor dem nächsten Drücken (Tastenwiederholung zählt einmal). Ein Loslassen geht nur an `HOLD`-Belegungen, deren Drücken zugestellt wurde, auch nach dem Abschalten der Funktion; öffnet sich ein Bildschirm oder verlässt der Spieler die Welt, gibt der Kern gehaltene `HOLD`-Tasten selbst frei, bei Fokusverlust des Fensters der Adapter. `onOpenSettingsKey()` und `onOpenHudEditorKey()` bleiben bestehen; die Adapter melden die beiden Kerntasten über `onFeatureKey(0, ...)` und `onFeatureKey(1, ...)`, damit dieselben Regeln gelten (also öffnen auch sie nur in einer Welt ohne offenen Bildschirm).

**Funktionszustand für Mixins.** `FeatureState.on(int nummer)` (Paket `...common.feature`) sagt für jede Funktionsnummer aus Abschnitt 7, ob sie jetzt läuft: eingeschaltet, auf dieser Version unterstützt und nicht gesperrt (`FeatureGate`, `RestrictionPolicy.restricted(Feature, String server)`; bis M4 ist die Richtlinie `RestrictionPolicy.NONE`). Unbekannte und negative Nummern liefern `false`. Der Zustand ist ein `volatile`-Feld mit einem Array, das der Kern bei jeder Konfigurationsänderung neu baut und mit einer Zuweisung veröffentlicht; Leser (Mixins auf dem Server-, Netzwerk- oder Mesh-Thread) sehen den alten oder den neuen Zustand, nie einen halben, und das Lesen allokiert nicht. Mixins späterer Funktionen prüfen als Erstes `FeatureState.on(<nummer>)`. Eine Funktion, deren `onConfigChanged` eine Ausnahme wirft, gilt in diesem Durchgang als aus. `Feature` hat dafür `onConfigChanged(ModuleConfig)`, `keys()`, `onKey(int, boolean, long)` und `hintKey()` (Schlüssel eines kurzen Hinweistexts, den die Einstellungen über den Optionen der Funktion zeigen).

**Gemeinsame Helfer der Adapter** (in `common`, Paket `...common` und `...common.platform`): `AdapterGuard` (Fehlerabschottung: ein Fehler beim Start lässt die Mod inaktiv, statt das Spiel zu beenden; ein Fehler in einem Hook wird je Hook-Stelle und Ausnahmeklasse einmal protokolliert, ein `LinkageError` schaltet die Mod ab), `ScrollAccumulator` (sammelt Mausradeinheiten zu ganzen Zeilen) und `FeatureCatalog` (alle Funktionen in Nummernfolge, an einer Stelle).

Spätere Meilensteine ergänzen Einstiegspunkte (`onServerJoin(String)`, `onDisconnect()`, `onChatMessage(...)`, `onAttack(...)`) und Schnittstellen (`WorldView`, `ItemView`), jeweils im Plan des Meilensteins mit genauer Signatur.

### 4.4 Neue Spielversion

Eine neue 26.x-Version wird ein weiterer Stonecutter-Knoten in `modern`. Fällt sie zu weit ab, wird der älteste modern-Knoten fallen gelassen. 1.8.9 bleibt eigener Build. Jede neue Version ist ein eigener Plan mit dem Prüfschritt aus M0 Task 13.

## 5. Kernlogik in `common`

- **Modul-Registry:** jedes Feature ist ein `Feature` mit ID (`fps`, `cps`, ...), Nummer aus Abschnitt 7 und `supports(GameVersion)` aus der Matrix. HUD-Funktionen sind `HudModule` (Unterklasse). Nicht unterstützte Features erscheinen in der UI nicht. `FeatureCatalog` (Paket `...common`) listet alle Funktionen in Nummernfolge an einer einzigen Stelle und liefert die Tastenliste je Version (4.3).
- **Konfiguration:** `<config>/hengst/settings.json` (aktives Profil, globale Schalter) und `<config>/hengst/profiles/<name>.json` (pro Modul: an/aus, Anker, Versatz, Skalierung, Stil, Moduloptionen). Format mit `"schema": 1`. Schreiben atomar (Temp-Datei, dann Umbenennen), höchstens alle 2 s und beim Schließen eines Bildschirms und bei `shutdown`. Kaputte Datei: Sicherung als `<name>.json.broken-<yyyyMMdd-HHmmss>`, dann Standardwerte. Unbekannte Module bleiben beim Speichern erhalten. Grenze zuerst: Ein schon ausgelieferter M0-Build verwirft beim Speichern unbekannte Wurzelschlüssel eines Profils, unbekannte Schlüssel in den Einträgen seiner vier Module und unbekannte Schlüssel in `settings.json`; er behält nur unbekannte Module und unbekannte Schlüssel in `options`. Das lässt sich nicht nachträglich beheben. Außerdem normalisiert er beim Schreiben eines Profils die Einträge seiner vier Module (cps, fps, keystrokes, coordinates), sobald er sie benutzt hat: `scale` wird auf 0,5 bis 3,0 begrenzt, ein ungültiger `anchor` wird zurückgesetzt, `x` und `y` müssen Ganzzahlen im `int`-Bereich sein, falsche Typen werden durch Standardwerte ersetzt, ein `options`, das kein Objekt ist, wird `{}`. Daraus folgt: spätere Versionen dürfen Bedeutung oder Wertebereich dieser bestehenden Felder nicht an Ort und Stelle erweitern; ein größerer Bereich braucht einen neuen Optionsschlüssel. Optionswerte, die `null` sind, verwirft M0 beim Lesen und beim Schreiben, nicht endliche Zahlen nur beim Schreiben; der JSON-Leser weist nicht endliche Zahlen ab, eine Datei mit einer solchen lässt sich nicht laden (und wird dann nie überschrieben). Deshalb schreibt der Mod ab M1a nie `null` oder nicht endliche Werte als Option, ein fehlender Schlüssel bedeutet den Standardwert. Darum gilt für neue persistierte Daten, solange M0-Builds in Gebrauch sind: nur als eigener Moduleintrag oder innerhalb von `options` eines Moduls, nichts Neues an der Wurzel eines Profils, nichts Neues direkt in einem Moduleintrag, nichts Neues in `settings.json`, dessen Verlust ein Spieler bemerken würde. Tastenbelegungen liegen in der `options.txt` des Spiels; das Spiel selbst verwirft nach einem M0-Lauf unbekannte Tastenzeilen (bekannte Einschränkung). Mit dieser Grenze gilt ab M1a: Unbekannte Schlüssel bleiben auf allen drei Ebenen erhalten (Wurzel eines Profils, Moduleintrag, `settings.json`), damit eine neuere Version nichts verliert, was eine noch neuere schrieb; wo ein M0-Build dazwischen lief, gilt nur, was oben als erhalten genannt ist. Die Schemanummer bleibt 1 bei additiven Änderungen (neue Module, neue Optionen; neue Felder nur innerhalb von `options` oder in einem eigenen Moduleintrag) und steigt nur bei inkompatiblen (ein bestehendes Feld ändert Bedeutung oder Namen); Dateien mit höherem Schema werden weiter nie überschrieben. Zahlen in unbekannten Daten laufen durch den eigenen JSON-Leser: Ganzzahlen im Bereich von `long` bleiben exakt, alles andere (Dezimalschreibweise, Exponent, Ganzzahl über `long`) wird zu `double` und kann Stellen über etwa 17 Ziffern verlieren; `1.0` bleibt `1.0`, `1` bleibt `1`, `1e2` wird zu `100.0`.
- **Erster Start und neue Module:** Beim ersten Start sind nur die vier M0-Module (fps, cps, keystrokes, coordinates) an, im Speicher; geschrieben wird erst bei der ersten Änderung. Jedes weitere HUD-Modul ohne Eintrag im geladenen Profil bekommt einen Eintrag an seinem Standardplatz, ausgeschaltet (Speicher, geschrieben beim nächsten Speichern). Eine defekte Datei, die als Sicherung beiseitegelegt wurde, zählt als erster Start; eine unlesbare oder eine mit höherem Schema nicht (dort wird nichts überschrieben und nichts eingeschaltet). Die Optionen eines Moduls stehen als `options` im Moduleintrag; die Zugriffe sind typisiert (Schalter, Ganzzahl mit Bereich, Dezimalzahl mit Bereich und Schrittweite, Auswahl aus festen Werten): ein fehlender Schlüssel, ein falscher Typ, NaN oder ein unbekannter Auswahlwert ergibt den Standardwert; eine Ganzzahl wird gerundet, eine Dezimalzahl auf ihre Schrittweite gerastet, beide auf den Bereich begrenzt.
- **Was die Funktionen von M1a speichern:** nur Moduleinträge und deren `options` (Schlüssel in 7.1). Die Stoppuhr speichert nichts: ihr Zustand (läuft, Zeit) lebt nur für die Sitzung im Speicher. Die Tastenbelegungen liegen in der `options.txt` des Spiels, nicht in `settings.json`.
- **Profile:** Name passt auf `[A-Za-z0-9 _-]{1,32}`; `default` gibt es immer und lässt sich nicht löschen. Neue Profile entstehen als Kopie ("Profil 2", "Profil 3", ...), ohne Texteingabe.
- **HUD-Layout:** Position = Anker (9 Punkte) + Versatz in GUI-Pixeln + Skalierung 0,5 bis 3,0. So bleibt ein Modul bei anderer GUI-Skalierung und Fenstergröße an seiner Ecke. Nach dem Ziehen wählt der Editor den Anker aus dem Bildschirmdrittel, in dem die Modulmitte liegt, und rechnet den Versatz um.
- **HUD-Editor:** Auswahl per Klick (oberstes Modul gewinnt), Ziehen, Einrasten an Bildschirmrand, Bildschirmmitte und Kanten anderer Module (4 px), Mausrad skaliert (±0,1), Pfeiltasten verschieben 1 px (mit Umschalt 10 px), Entf blendet aus, Esc schließt und speichert. Module bleiben immer vollständig im Bild.
- **Einstellungs-UI-Modell:** Liste der Features links mit Schalter, Optionen des gewählten Features rechts (Schalter, Schieber, Auswahl, Knopf), oben Profilwahl, Knopf "HUD bearbeiten". Gezeichnet über `Canvas`, damit alle drei Versionen dieselbe Oberfläche haben.
- **Zähllogik:** CPS über Ringpuffer (`long[64]`) je Maustaste, Fenster 1000 ms; FPS über Frame-Zähler mit Sekundenfenster; Geschwindigkeit, Uhr, Speicher und Stoppuhr seit M1a (7.1); Combo und Reichweite ab ihren Meilensteinen.
- **Server-Sperren:** Abschnitt 9.

## 6. Einstellungs-UI

- Taste (Standard Rechte Umschalttaste) öffnet die Einstellungen, eigene Taste (nicht belegt) öffnet direkt den HUD-Editor. Beide als normale Tastenbelegung in den Vanilla-Steuerungsoptionen, Kategorie "Hengst"; die Tasten öffnen die Bildschirme nur in einer Welt und ohne offenen Bildschirm (4.3). Funktionen mit eigenen Tasten tragen sie in derselben Kategorie (M1a: "Stoppuhr Start/Stopp" und "Stoppuhr zurücksetzen" der Stoppuhr, englisch "Stopwatch start/stop" und "Stopwatch reset", beide unbelegt; die Namen stehen in den Sprachdateien der Adapter).
- Ein Bildschirm, kein Fenster-im-Fenster. Links Features nach Gruppe (HUD, Optik, Komfort), jede Gruppe mit einer Überschrift; ist die Liste höher als der Platz, scrollt sie mit dem Mausrad (eine Zeile je Rastung) und zeigt rechts eine reine Bildlaufanzeige. Suche ab M6 (braucht Texteingabe).
- Rechts die Optionen der gewählten Funktion. Die Stil-Zeilen (Hintergrund, Schatten, Farbe) erscheinen für jedes HUD-Modul, unabhängig von seiner Gruppe (die Stoppuhr steht in der Gruppe Komfort und hat sie trotzdem). Hat eine Funktion einen Hinweis (`Feature.hintKey()`), steht er gedämpft und umbrochen über den Optionen: bei der Stoppuhr "Tasten unter Optionen > Steuerung belegen", weil ihre Tasten unbelegt sind.
- Texte der Oberfläche zeigen sich in der Spielsprache und wechseln spätestens eine Sekunde nach einem Sprachwechsel ohne Neustart; ein schon geöffneter Mod-Bildschirm behält seine Texte, bis er neu geöffnet wird.
- Gesperrte Features (Abschnitt 9) erscheinen ausgegraut mit Grund ("Auf diesem Server gesperrt: <host>").
- Kein eigener Look, der das Spiel imitiert oder ersetzt: dunkle Fläche, Vanilla-Schrift, Akzentfarbe aus den Einstellungen.

## 7. Feature × Version

Legende: **ja** / **nein** / **teils** (mit Grund). Hook-Angaben: **[B]** belegt aus dem Fabric-API-Quelltext des jeweiligen Zweigs [17] bzw. Legacy Yarn build.604 [7] oder Legacy-Fabric-API-Quelltext [18]; **[K]** Kandidat, vor dem Plan des Meilensteins per `genSources` am echten Spiel prüfen. "common" heißt: reine Logik ohne eigenen Hook, Daten über `GameView`/`InputView`, Anzeige über den gemeinsamen HUD-Hook.

Gemeinsame Hooks:
- **HUD:** 1.8.9 Mixin in `InGameHud.render(F)V` am ersten `GlStateManager.enableBlend()` zwischen `ClientWorld.getScoreboard()` und `ChatHud.render(I)V`, also nach Scoreboard-Seitenleiste und vor Chat und Spielerliste; gezeichnet wird mit abgeschaltetem Tiefentest, sonst verdecken Gegenstände in der Hotbar die Module [B, im Spiel geprüft 2026-11-21]. `HudRenderCallback` der Legacy Fabric API 1.13.5 wird nicht genutzt: es läuft erst nach Chat und Spielerliste und würde über beide zeichnen. 1.21.11 `HudElementRegistry.attachElementBefore(VanillaHudElements.CHAT, id, HudElement)` mit `render(GuiGraphics, DeltaTracker)` [B]; 26.3 dasselbe mit `extractRenderState(GuiGraphicsExtractor, DeltaTracker)` [B]. Ein einziges registriertes Element ruft `HengstCore.onHudRender`. Der Kern zeichnet nichts, wenn das HUD ausgeblendet ist (F1), der Spieler nicht in einer Welt ist, das Debug-Overlay (F3) offen ist oder einer der eigenen Bildschirme offen ist.
- **Tick:** `ClientTickEvents.END_CLIENT_TICK` in allen drei APIs [B].
- **Tasten:** 1.8.9 `KeyBindingHelper.registerKeyBinding(KeyBinding)` [B]; 1.21.11 `KeyBindingHelper.registerKeyBinding(KeyMapping)` [B]; 26.3 `KeyMappingHelper.registerKeyMapping(KeyMapping)` [B]. Welche Belegungen es gibt, bestimmt `FeatureCatalog.keys(GameVersion)` (4.3); die Adapter registrieren die Liste in einer Schleife und lesen je Tick `KeyMapping.consumeClick()`/`isDown()` bzw. `KeyBinding.wasPressed()`/`isPressed()`.
- **Frames:** `HengstCore.onFrame()` kommt aus einem Hook, der in jedem gerenderten Frame läuft, auch unter F1 und bei offenen Bildschirmen: 1.8.9 Mixin `MinecraftClient.runGameLoop()V` HEAD; 1.21.11 Mixin `GameRenderer.render(DeltaTracker, boolean)` HEAD; 26.3 Mixin `GameRenderer.render()` HEAD [B, im Spiel geprüft 2026-11-21]. Die HUD-Hooks der Versionen laufen unter F1 nicht, deshalb zählt `onHudRender` keine Frames.
- **Klicks:** 1.8.9 zwei Mixins, weil das Spiel die Mausereignisse in zwei Schleifen abholt: ohne offenen Bildschirm `KeyBinding.setKeyPressed(IZ)V` HEAD (statisch, Legacy-Yarn-Name; `setKeyBindState` ist der MCP-Name; Drücken und Loslassen, Maustasten kommen als `button - 100` an, Tastaturcodes werden verworfen), bei offenem Bildschirm `Screen.handleInput()V` am Aufruf von `handleMouse()`, denn diese Schleife leert die LWJGL-Warteschlange selbst. `KeyBinding.onKeyPressed(I)V` taugt nicht, es feuert nur beim Drücken [B, Semantik im Spiel geprüft 2026-11-21]. Modern Mixin `MouseHandler.onButton(JLnet/minecraft/client/input/MouseButtonInfo;I)V` HEAD; 26.3 liefert SDL-Tastennummern (1 links, 2 Mitte, 3 rechts), 1.21.11 GLFW-Nummern (0, 1, 2), beide über `InputConstants` abgebildet [B, im Spiel geprüft 2026-11-21].
- **Bildschirm öffnen:** 1.8.9 `MinecraftClient.setScreen(Screen)` [B]; 1.21.11 `Minecraft.setScreen(Screen)` [B]; 26.3 `Gui.setScreen(Screen)` [B].
- **Bildschirm zeichnen:** 1.8.9 `Screen.render(IIF)V`; 1.21.11 `Screen.render(GuiGraphics, int, int, float)` und `renderBackground(...)`; 26.3 `Screen.extractRenderState(GuiGraphicsExtractor, int, int, float)` und `extractBackground(...)` [B, geprüft 2026-11-21].
- **Text mit Schatten:** 1.8.9 `TextRenderer.draw(String, float, float, int, boolean)`; 1.21.11 `GuiGraphics.drawString(Font, String, int, int, int, boolean)`; 26.3 `GuiGraphicsExtractor.text(Font, String, int, int, int, boolean)` [B, geprüft 2026-11-21].
- **Tastenkategorie:** 1.21.11 und 26.3 `KeyMapping.Category.register(Identifier)` mit Beschriftung `key.category.hengst.main`; 1.8.9 Kategorie-Schlüssel `key.categories.hengst` im Konstruktor `KeyBinding(String, int, String)` [B, geprüft 2026-11-21].
- **Welt-Rendern:** 1.8.9 Mixin `GameRenderer.renderWorld(IFJ)V` [B]; 1.21.11 `WorldRenderEvents` [B]; 26.3 `LevelRenderEvents` [B].
- **Chat empfangen:** modern `ClientReceiveMessageEvents` [B]; 1.8.9 Mixin `ChatHud.addMessage(Text, int)` [B Name].

| Nr | Feature | 1.8.9 | 1.21.11 | 26.3 | Hook / Hinweis |
|---|---|---|---|---|---|
| 1 | FPS | ja | ja | ja | common: Frame-Zähler über `onFrame()`, Text einmal pro Sekunde |
| 2 | CPS | ja | ja | ja | Klick-Hook (oben); links/rechts getrennt |
| 3 | Keystrokes (WASD, Maus, Leertaste) | ja | ja | ja | `InputView.isDown` pro Frame: 1.8.9 `GameOptions.forwardKey ... attackKey/useKey/jumpKey` + `KeyBinding.isPressed()` [B]; modern `KeyMapping.isDown()` [B, geprüft 2026-11-21] |
| 4 | Rüstung mit Haltbarkeit | ja | ja | ja | Tick liest Rüstungsplätze: 1.8.9 `PlayerInventory.armor` (Index 3 Kopf bis 0 Füße), Hand `getMainHandStack()` [B]; modern `getItemBySlot(EquipmentSlot)`, `getMainHandItem()` [B]; Item-Icon: 1.8.9 `ItemRenderer.renderInGuiWithOverrides` [B], 1.21.11 `GuiGraphics.renderItem` [B], 26.3 `GuiGraphicsExtractor.item` [B]; alle im Spiel geprüft 2026-12-06; Einzelheiten 7.4 |
| 5 | Trankeffekte | ja | ja | ja | 1.8.9 `getStatusEffectInstances()`, Symbol aus `textures/gui/container/inventory.png` [B]; modern `getActiveEffects()`, Symbol über `getMobEffectSprite` (1.21.11 `Gui`, 26.3 `Hud`) mit `blitSprite` [B]; Vanilla-Anzeige ausblenden: `VanillaHudElements.STATUS_EFFECTS` (1.21.11) / `MOB_EFFECTS` (26.3) über `replaceElement` [B]; 1.8.9 hat keine Vanilla-HUD-Anzeige; alle im Spiel geprüft 2026-12-06; Einzelheiten 7.4 |
| 6 | Koordinaten | ja | ja | ja | 1.8.9 Felder `Entity.x/y/z` [B]; modern `getX()/getY()/getZ()` [B, geprüft 2026-11-21]; Text im Tick |
| 7 | Richtung/Kompass | ja | ja | ja | `GameView.playerYaw()`: 1.8.9 Feld `ClientPlayerEntity.yaw` (`Entity.yaw`) [B, geprüft 2026-11-21]; modern `LocalPlayer.getYRot()` [B, geprüft 2026-11-21]; Beschreibung in 7.1 |
| 8 | Ping | ja | ja | ja | vom Server gemeldete Latenz des eigenen Listeneintrags (`GameView.pingMillis()`, -1 im Einzelspieler und ohne Eintrag): 1.8.9 `ClientPlayNetworkHandler.getPlayerListEntry(UUID)` und `PlayerListEntry.getLatency()` [B, geprüft 2026-11-21]; modern `ClientPacketListener.getPlayerInfo(UUID)` und `PlayerInfo.getLatency()` [B, geprüft 2026-11-21]; beide sind eine Tabellenabfrage und ein Feldlesen ohne Allokation; nicht an einem echten Server ausgeführt (7.3); ein Wert von 0 gilt als unbekannt und wird als „? ms“ gezeigt, weil ein Server die Latenz des eigenen Eintrags bis zur ersten Messung mit 0 meldet |
| 9 | Uhr | ja | ja | ja | common: `WallClock` (4.3), kein Spiel-Hook; Beschreibung in 7.1 |
| 10 | Server-Adresse | ja | ja | ja | `GameView.serverAddress()`: 1.8.9 `MinecraftClient.getCurrentServerEntry()` (`ServerInfo.address`) [B, geprüft 2026-11-21]; modern `Minecraft.getCurrentServer()` (`ServerData.ip`) [B, geprüft 2026-11-21]; null im Einzelspieler (`isInSingleplayer()` bzw. `hasSingleplayerServer()`) und ohne Welt; nicht an einem echten Server ausgeführt (7.3) |
| 11 | Speicher | ja | ja | ja | common (`GameView.memoryUsedBytes()`/`memoryMaxBytes()` über `Runtime`), gelesen alle 20 Ticks; Beschreibung in 7.1 |
| 12 | Combo-Zähler | ja | ja | ja | gesendete Angriffe auf ein Ziel ohne eigenen Schaden: 1.8.9 Mixin `ClientPlayerInteractionManager.attackEntity` HEAD [B]; modern Fabric `AttackEntityCallback`, gefiltert auf `level.isClientSide()` [B]; eigener Schaden über `LivingEntity.hurtTime` [B]; **sperrbar** (seit M4); nicht im Spiel gelaufen; Einzelheiten 7.6 |
| 13 | Reichweite | ja | ja | ja | Abstand Auge zu Trefferpunkt beim Angriff: 1.8.9 im Angriffs-Mixin von 12 mit `MinecraftClient.result` [B]; modern `AttackEntityCallback` (nur Client-Seite) mit `Minecraft.hitResult` [B]; **sperrbar**; nicht im Spiel gelaufen; Einzelheiten 7.7 |
| 14 | Item-Zähler (Pfeile, Tränke, Totems) | teils | ja | ja | Inventar-Scan alle 10 Ticks über `ItemView`; modern Pfeile über `ItemTags.ARROWS`, Totem `Items.TOTEM_OF_UNDYING`, Inventar und Nebenhand [B]; Totem gibt es erst ab 1.11, auf 1.8.9 nur Pfeile und Tränke, ohne Nebenhand; nicht im Spiel gelaufen; Einzelheiten 7.6 |
| 15 | Geschwindigkeit | ja | ja | ja | common aus der Positionsänderung je Tick (`GameView.playerX/Y/Z()`) und der Weltinstanz (`worldIdentity()`: 1.8.9 `MinecraftClient.world`, modern `Minecraft.level`; neue Instanz bei Dimensionswechsel) [B, geprüft 2026-11-21]; Beschreibung in 7.1 |
| 16 | Resourcepack-Anzeige | ja | ja | ja | 1.8.9 `getResourcePackLoader().getSelectedResourcePacks()`, Neuladen über Mixin am Ende von `MinecraftClient.reloadResources()V` [B]; modern `getResourcePackRepository().getSelectedPacks()`, neue Generation, wenn das Spiel die Liste ersetzt [B]; im Spiel geprüft 2026-12-06 (ohne Server-Paket); Einzelheiten 7.4 |
| 17 | Scoreboard anpassen | ja | ja | ja | Größe/Lage: 1.8.9 Mixin `InGameHud.renderScoreboardObjective` [B]; modern `HudElementRegistry.replaceElement(VanillaHudElements.SCOREBOARD, ...)` mit Pose-Transform [B]; Zahlen ausblenden: 1.21.11 `Gui.displayScoreboardSidebar`, 26.3 `Hud.displayScoreboardSidebar` (dritter Textaufruf) [B]; im Spiel geprüft 2026-12-06; Einzelheiten 7.5 |
| 18 | Bossbar anpassen | ja | ja | ja | 1.8.9 `InGameHud.renderBossBar()V` [B]; modern `replaceElement(BOSS_BAR)` [B]; im Spiel geprüft 2026-12-06 |
| 19 | Tabliste mit Ping-Zahlen | ja | ja | ja | 1.8.9 `PlayerListHud.renderLatencyIcon` [B]; modern `PlayerTabOverlay.renderPingIcon` (1.21.11) / `extractPingIcon` (26.3) [B]; Spalte breiter über die Konstante 13 in `render`/`extractRenderState` [B]; im Spiel nur ohne Server geprüft (7.5) |
| 20 | Sättigung/Hunger-Details | ja | ja | ja | Sättigung schickt der Server in allen Versionen mit; 1.8.9 `HungerManager.getSaturationLevel()`, Anzeige am Ende von `InGameHud.renderStatusBars` [B]; modern `FoodData.getSaturationLevel()` [B]; Anzeige `attachElementAfter(FOOD_BAR)` [B]; im Spiel geprüft 2026-12-06 |
| 21 | Stoppuhr/Timer | ja | ja | ja | common; zwei Tasten über `KeySpec` (4.3), beide unbelegt; Gruppe Komfort; Beschreibung in 7.1 |
| 22 | Cooldowns (Enderperle, Items) | nein | ja | ja | Item-Cooldowns gibt es erst ab 1.9; modern `Player.getCooldowns()` mit Accessor-Mixins auf `ItemCooldowns` und `ItemCooldowns$CooldownInstance` [B]; **sperrbar** (seit M4); nicht im Spiel gelaufen; Einzelheiten 7.6 |
| 23 | Zoom | ja | ja | ja | 1.8.9 `GameRenderer.getFov(FZ)F` RETURN bei `true` [B]; 1.21.11 `GameRenderer.getFov` RETURN bei `useFovSetting` [B], 26.3 `Camera.calculateFov` RETURN [B]; Maus beim Zoom: 1.8.9 die zwei `increaseTransforms`-Aufrufe in `GameRenderer.render(FJ)V` [B], modern `LocalPlayer.turn` in `MouseHandler.turnPlayer` [B]; nicht im Spiel gelaufen; Einzelheiten 7.7 |
| 24 | Freelook | ja | ja | ja | 1.8.9 Lesezugriffe auf `yaw`, `pitch`, `prevYaw`, `prevPitch` in `GameRenderer.transformCamera(F)V` [B], Maus wie 23 [B]; modern `getViewYRot`/`getViewXRot` in `Camera.setup` (1.21.11) bzw. `Camera.alignWithEntity` (26.3) [B], Maus wie 23 [B]; **sperrbar**; nicht im Spiel gelaufen; Einzelheiten 7.7 |
| 25 | Fullbright | ja | ja | ja | Nachtsicht-Faktor der Lightmap: 1.8.9 `hasStatusEffect` und `getNightVisionStrength` in `GameRenderer.updateLightmap(F)V` [B]; 1.21.11 vierter `Std140Builder.putFloat` in `LightTexture.updateLightTexture(F)V` [B]; 26.3 dritter `putFloat` in `Lightmap.render(LightmapRenderState)` [B]; nicht im Spiel gelaufen; Einzelheiten 7.8 |
| 26 | Fadenkreuz-Editor | ja | ja | ja | 1.8.9 `@WrapWithCondition` auf das erste `InGameHud.drawTexture` nach `showCrosshair()Z` in `render(F)V` [B] → eigenes Zeichnen; modern `@WrapWithCondition` auf `blitSprite` mit dem Sprite `hud/crosshair` in `Gui.renderCrosshair` (1.21.11) / `Hud.extractCrosshair` (26.3) [B] statt `replaceElement(CROSSHAIR)`; im Spiel geprüft 2026-12-06; Einzelheiten 7.5 |
| 27 | Trefferfarbe | ja | ja | ja | Overlay-Farbe beim Treffer: 1.8.9 `LivingEntityRenderer.method_10252`, die vier `FloatBuffer.put` der Schadenstönung [B]; modern die Schadenszeilen der `OverlayTexture` (Accessor auf ihre `DynamicTexture`) neu befüllt [B]; **sperrbar** (seit M4); nicht im Spiel gelaufen; Einzelheiten 7.6 |
| 28 | Motion Blur | ja | ja | ja | 1.8.9 eigener Framebuffer mit dem vorigen Bild, nach `renderWorld(FJ)V` in `GameRenderer.render(FJ)V` überblendet [B]; modern ein Post-Effekt je Stärke mit dauerhaftem Ziel (`persistent`): 1.21.11 nach `LevelRenderer.doEntityOutline()` in `GameRenderer.render` wie der Zuschauer-Effekt [B], 26.3 in `GameRenderer.update` an `requestedPostEffects` angehängt [B]; standardmäßig aus; nicht im Spiel gelaufen; Einzelheiten 7.10 |
| 29 | Block-Umrandung (ohne Füllung) | ja | ja | ja | Farbe und Deckkraft der Linie: 1.8.9 erstes `GlStateManager.color` in `WorldRenderer.drawBlockOutline` [B]; 1.21.11 Farbe des zweiten `renderHitOutline` in `LevelRenderer.renderBlockOutline` [B]; 26.3 Farbe des zweiten `submitHitOutline` in `LevelRenderer.submitBlockOutline` [B]; eine Füllung (Overlay) gibt es nicht, modern fehlt dafür ein Pfad im Spiel; nicht im Spiel gelaufen; Einzelheiten 7.8 |
| 30 | Alte Animationen (1.7) | ja | nein | nein | nur 1.8.9: `HeldItemRenderer.renderArmHoldingItem`, Schwung an `applyEquipAndSwingOffset(FF)V` in der Blockhaltung [B]; ab 1.9 fehlt Schwert-Blocken im Spiel, ein Nachbau wäre eine Fälschung des Zustands; **sperrbar** (seit M4); nicht im Spiel gelaufen; Einzelheiten 7.6 |
| 31 | Item-Physik | ja | ja | ja | 1.8.9 `MathHelper.sin`, erstes und zweites `translate`, `rotate` in `ItemEntityRenderer.method_10221` [B]; modern `Mth.sin`, `getSpin`, erstes `translate` und die Drehung (1.21.11 `mulPose`, 26.3 `rotate(Axis, F)`) in `ItemEntityRenderer.submit` [B]; nicht im Spiel gelaufen; Einzelheiten 7.8 |
| 32 | Partikel-Steuerung | ja | ja | ja | nur dämpfen oder abschalten: 1.8.9 `ParticleManager.addParticle(Particle)` HEAD [B]; modern `ParticleEngine.add(Particle)` HEAD [B]; die Aufsammel-Animation bleibt; nicht im Spiel gelaufen; Einzelheiten 7.8 |
| 33 | Zeit ändern (nur Client) | ja | ja | ja | 1.8.9 `LevelProperties.getTimeOfDay()` in `World.getSkyAngle(F)F`, nur Client-Welt [B]; 1.21.11 `Level.getDayTime()` RETURN, nur `ClientLevel` [B]; 26.3 `ClockInstance.totalTicks()` in `AttributeTrackSampler.applyTimeBased`, nur Überwelt-Uhr des `ClientClockManager` [B]; nicht im Spiel gelaufen; Einzelheiten 7.8 |
| 34 | Wetter ändern (nur Client) | ja | ja | ja | 1.8.9 `World.getRainGradient(F)F` und `getThunderGradient(F)F` RETURN, nur Client-Welt [B]; modern `Level.getRainLevel(F)F` und `getThunderLevel(F)F` RETURN, nur `ClientLevel` [B]; nicht im Spiel gelaufen; Einzelheiten 7.8 |
| 35 | Nametag-Optionen (eigener Name in F5) | ja | ja | ja | 1.8.9 `LivingEntityRenderer.hasLabel(LivingEntity)` [B]; modern `LivingEntityRenderer.shouldShowName(LivingEntity, double)` [B]; nicht im Spiel gelaufen; Einzelheiten 7.9 |
| 36 | Hitbox-Optionen | ja | ja | ja | Vanilla-Hitboxen (F3+B) einfärben/filtern: 1.8.9 `EntityRenderDispatcher.renderHitbox` und sein Aufruf in `method_6913` [B]; modern `EntityHitboxDebugRenderer.showHitboxes` und sein Aufruf in `emitGizmos` [B]; **sperrbar**; nicht im Spiel gelaufen; Einzelheiten 7.7 |
| 37 | TNT-Countdown | ja | ja | ja | Zündzeit ist Vanilla-synchronisiert; 1.8.9 eigenes Label am Ende von `TntEntityRenderer.render(TntEntity, DDDFF)` mit `TntEntity.fuseTimer` [B]; modern Namensschild aus `PrimedTnt.getFuse()` am Ende von `TntRenderer.extractRenderState` [B]; nie durch Blöcke sichtbar; nicht im Spiel gelaufen; Einzelheiten 7.8 |
| 38 | Feuer, Schild, Kürbis niedriger/aus | teils | ja | ja | Schild gibt es erst ab 1.9; 1.8.9 Feuer `HeldItemRenderer.renderFireOverlay` [B], Kürbis `InGameHud.renderPumpkinBlur` [B]; 1.21.11 Feuer `ScreenEffectRenderer.renderScreenEffect` → `renderFire` [B], Kürbis `Gui.renderCameraOverlays` → `renderTextureOverlay` mit `textures/misc/pumpkinblur.png` [B], Schild `ItemInHandRenderer.renderArmWithItem` → `renderItem` [B]; 26.3 Feuer `ScreenEffectRenderer.submit` → `submitFire` [B], Kürbis `Hud.extractCameraOverlays` → `extractTextureOverlay` [B], Schild `FirstPersonHandsAndItemsRenderer.submitArmWithItem` → `ItemStackRenderState.submit` [B]; alle im Spiel geprüft 2026-12-06; Einzelheiten 7.5 |
| 39 | Statisches FOV | ja | ja | ja | 1.8.9 `getSpeed()F` in `GameRenderer.updateMovementFovMultiplier` [B]; modern `AbstractClientPlayer.getFieldOfViewModifier` in `tickFov` (1.21.11 `GameRenderer`, 26.3 `Camera`) [B], Fernrohr ausgenommen; nicht im Spiel gelaufen; Einzelheiten 7.7 |
| 40 | Glint-Farbe | ja | ja | nein | 1.8.9 Farbkonstante -8372020 in `ItemRenderer.renderGlint(BakedModel)` und zweites `GlStateManager.color` in `ArmorFeatureRenderer.renderGlint` [B]; 1.21.11 Farbmodulator von `RenderType.draw` für `RenderPipelines.GLINT` [B]; 26.3 zeichnet den Glanz in `item.fsh`/`entity.fsh` ohne Farbeingang, daher nicht gebaut; nicht im Spiel gelaufen; Einzelheiten 7.10 |
| 41 | Toggle Sprint/Sneak | ja | ja | ja | eigene Umsetzung auf allen drei: die Mod hält die Spieltaste zu Tickbeginn selbst, 1.8.9 Accessor auf `KeyBinding.pressed` [B], modern Accessor auf `KeyMapping.isDown` [B]; HUD-Zeile mit Zustand; **sperrbar** (seit M4); nicht im Spiel gelaufen; Einzelheiten 7.6 |
| 42 | Chat (Zeitstempel, Stapeln, Suche, lange Historie) | ja | ja | ja | 1.8.9 `ChatHud.addMessage(Text, int)` und privat `addMessage(Text, int, int, boolean)` [B]; modern `ChatComponent.addMessage` (1.21.11 öffentlich, 26.3 privat mit `GuiMessageSource`), `addMessageToQueue`, `addMessageToDisplayQueue`, `refreshTrimmedMessages` [B]; Historienlänge: Konstante 100 per `@ModifyConstant` [B]; Suche als Leiste über `ChatScreen` (modern `ScreenEvents` [B], 1.8.9 Mixin an `ChatScreen` [B]); nicht im Spiel gelaufen; Einzelheiten 7.9 |
| 43 | Screenshot-Manager | ja | ja | ja | 1.8.9 `ScreenshotUtils.saveScreenshot` [K]; modern `Screenshot.grab` [K]; Galerie als `UiScreen` in common, Vorschaubilder als Textur je Version [K] |
| 44 | Waypoints | ja | ja | ja | Welt-Render-Hook (oben); Ablage je Server/Welt; nur selbst gesetzte Punkte, keine automatische Todesposition anderer; **sperrbar** |
| 45 | Minimap | ja | ja | ja | Farben aus geladenen Chunks (`MapColor` [K]), dynamische Textur [K]; keine Entities, kein Höhlenmodus; **sperrbar** |
| 46 | AutoGG / Auto-Text-Tasten | ja | ja | ja | Zeilen vom Server: modern Fabric `ClientReceiveMessageEvents.GAME` ohne Aktionsleiste [B], 1.8.9 `ClientPlayNetworkHandler.onChatMessage` vor `ChatHud.addMessage(Text)` [B]; Senden: 1.8.9 `ClientPlayerEntity.sendChatMessage(String)` [B]; modern `ClientPacketListener.sendChat(String)` [B]; Auslöser je Server aus Datei, höchstens 1 Nachricht pro 3 s; **sperrbar**; nicht im Spiel gelaufen; Einzelheiten 7.9 |
| 47 | Nick-Hider | ja | ja | ja | eigener Name in Chat, Tab, Nametag ersetzen; modern Chat über `ChatComponent.addMessage` [B], Tab `PlayerTabOverlay.getNameForDisplay` [B], Nametag `EntityRenderer.getNameTag` [B]; 1.8.9 Chat `ChatHud.addMessage(Text, int)` [B], Tab `PlayerListHud.getPlayerName` [B], Nametag `asFormattedString` in `LivingEntityRenderer.method_10256` [B]; Kosten im Spiel noch nicht gemessen; nicht im Spiel gelaufen; Einzelheiten 7.9 |
| 48 | Menü-Blur und GUI-Skalierung | ja | teils | teils | modern Schnellzugriff auf die Vanilla-Werte: `Options.getMenuBackgroundBlurriness()` RETURN [B] und die Option in `Window.calculateScale(IZ)I` in `Minecraft.resizeDisplay` (1.21.11) bzw. `resizeGui` (26.3) [B]; 1.8.9 eigener Blur mit dem Spiel-Shader `shaders/post/blur.json` am Anfang von `Screen.renderBackground(I)V` [B], Skalierung über `GameOptions.guiScale` im Konstruktor von `Window` [B]; nicht im Spiel gelaufen; Einzelheiten 7.10 |
| 49 | Chunk-Grenzen | ja | ja | ja | eigene Taste; modern schaltet sie den Debug-Eintrag des Spiels (`Minecraft.debugEntries.toggleStatus(DebugScreenEntries.CHUNK_BORDERS)`, wie F3+G) [B]; 1.8.9 hat kein F3+G (`MinecraftClient` wertet F3 + G nicht aus, ein Chunk-Grenzen-Renderer fehlt) [B], daher eigene Linien vor der Hand in `GameRenderer.renderWorld(IFJ)V` [B]; mit reduzierten Debug-Infos verweigert; nicht im Spiel gelaufen; Einzelheiten 7.8 |
| 50 | HUD-Editor (Ziehen, Profile) | ja | ja | ja | common + Bildschirm-Hülle je Version |

Belegte Bildschirm-Hüllen: 1.8.9 `Screen.render(IIF)V`, `mouseClicked(III)V`, `mouseReleased(III)V`, `mouseDragged(IIIJ)V`, `keyPressed(CI)V`, `handleMouse()V` (Mausrad) [B]. 1.21.11 `mouseClicked(MouseButtonEvent, boolean)`, `mouseReleased(MouseButtonEvent)`, `mouseDragged(MouseButtonEvent, double, double)`, `mouseScrolled(double, double, double, double)` [B]; Render-Methode [K]. 26.3 Render über `extractRenderState(GuiGraphicsExtractor, int, int, float)` [K, abgeleitet aus `Screen.extractRenderStateWithTooltipAndSubtitles(GuiGraphicsExtractor;IIF)V` B].

### 7.1 Die sieben Funktionen von M1a im Einzelnen

Alle sieben sind einzeilige Textmodule auf dem HUD, auf 1.8.9, 1.21.11 und 26.3, und beim ersten Start aus (nur die vier M0-Module sind dann an). Die Optionen stehen unter `options` im Moduleintrag. Der Standardplatz gilt für ein Profil ohne Eintrag des Moduls: Anker, Versatz x, Versatz y in GUI-Pixeln. Die rechte Spalte beginnt bei y 52, damit sie unter den Effekt-Symbolen der modernen Versionen und unter Toasts liegt.

| Nr | ID | Gruppe | Optionen (Schlüssel: Art, Standard, Bereich) | Standardplatz |
|---|---|---|---|---|
| 7 | `direction` | HUD | `style`: Auswahl `cardinal` / `cardinal_degrees` / `degrees`, Standard `cardinal_degrees` | TOP_LEFT, 2, 44 |
| 8 | `ping` | HUD | keine | TOP_RIGHT, -2, 52 |
| 9 | `clock` | HUD | `format`: Auswahl `24h` / `12h`, Standard `24h`; `seconds`: Schalter, aus | TOP_RIGHT, -2, 66 |
| 10 | `server_address` | HUD | `show_port`: Schalter, aus | TOP_RIGHT, -2, 80 |
| 11 | `memory` | HUD | `style`: Auswahl `percent` / `used_max` / `both`, Standard `both` | TOP_RIGHT, -2, 94 |
| 15 | `speed` | HUD | `include_vertical`: Schalter, aus; `decimals`: Ganzzahl 0 bis 2, Standard 1 | TOP_LEFT, 2, 58 |
| 21 | `stopwatch` | Komfort | `tenths`: Schalter, an | TOP_LEFT, 2, 72 |

Die vier M0-Module behalten ihre Plätze (fps TOP_LEFT 2, 2; cps TOP_LEFT 2, 16; coordinates TOP_LEFT 2, 30; keystrokes BOTTOM_LEFT 2, -2). Ein Test prüft, dass sich die Standardplätze aller elf Module bei 320 x 240 Pixeln und den längsten Texten nicht überdecken.

- **7 Richtung.** Zeigt die Blickrichtung als Kompasskurs wie die Zeile "Facing" der F3-Anzeige: Yaw 0 blickt nach Süden, 180 nach Norden. Kurs `h = ((yaw + 180) mod 360 + 360) mod 360`, gezeigt als `round(h) mod 360` Grad (eine halbe Stufe rundet auf) und als Buchstaben der Achtelrichtung. `style`: `cardinal` zeigt nur Buchstaben ("N"), `cardinal_degrees` beides ("N 0°"), `degrees` nur Grad ("0°"). Buchstaben englisch N, NE, E, SE, S, SW, W, NW, deutsch N, NO, O, SO, S, SW, W, NW. Leer außerhalb einer Welt, "?" bei einem Yaw, der keine endliche Zahl ist. Die 360 Texte des gewählten Stils und der Sprache entstehen einmal beim Wechsel von Stil oder Sprache; ein Tick wählt nur einen aus.
- **8 Ping.** Zeigt die vom Server gemeldete Latenz des eigenen Spielers, "42 ms", dieselbe Zahl wie die Spielerliste (Tab). Sichtbar nur in einer Welt mit Serveradresse, sonst leer und ohne Größe. Der Wert wird beim Sichtbarwerden und danach alle 20 Ticks gelesen. Ein Wert von 0 oder weniger (nicht gemeldet, vom Server verborgen, noch nicht gemessen) erscheint als "? ms", ein Wert über 9999 als "9999 ms". Keine Farbe nach Schwelle, die Zahl ist der einzige Träger.
- **9 Uhr.** Zeigt die lokale Systemzeit: "09:05", mit `seconds` "09:05:07"; mit `format` `12h` "9:05 AM" (Stunde ohne führende Null, AM/PM aus den Sprachdateien). Die Zeit kommt nur aus der `WallClock`, nicht aus dem Spiel. Ein Tick liest `currentTimeMillis()` und vergleicht; der Versatz zur UTC wird erst an der nächsten Minuten- bzw. Sekundengrenze neu gefragt. Eine zurückgestellte Systemuhr zeigt die Anzeige deshalb im nächsten Tick, eine Sommerzeitumstellung an der nächsten Grenze; Mitternacht rollt die Anzeige um.
- **10 Server-Adresse.** Zeigt die Adresse des verbundenen Servers, wie sie eingetragen wurde (Groß-/Kleinschreibung bleibt). Ohne `show_port` entfällt ein Port: aus "[v6]:port" wird "[v6]", eine Adresse mit genau einem ":" verliert alles ab dem Doppelpunkt, alles andere (etwa ein nackter IPv6-Literal) bleibt. Das Paragraphenzeichen (Formatcode der Spielschrift) wird entfernt, damit eine eingetragene Adresse den HUD-Text nicht umfärben kann. Ist der gezeigte Text länger als 40 Zeichen, bleiben die ersten 19, "..", die letzten 19 (nie innerhalb eines Surrogatpaars), also höchstens 40 Zeichen. Sichtbar nur in einer Welt mit Adresse, sonst leer. Die Adresse wird nur angezeigt: nie aufgelöst, nie gesendet, nie protokolliert, nie gespeichert. Es gibt keine Option zum Ausblenden der Adresse; das Modul ist beim ersten Start aus.
- **11 Speicher.** Zeigt den belegten Heap der JVM, wie die F3-Anzeige: Megabyte (Bytes um 20 Bit nach rechts, abgerundet) und Prozent des Maximums (abgerundet). `style`: `percent` "RAM 41%", `used_max` "RAM 1234/3000 MB", `both` "RAM 41% 1234/3000 MB". Ist das Maximum nicht positiv oder so groß, dass `belegt * 100` überlaufen könnte (über `Long.MAX_VALUE / 100`, das schließt "ohne Grenze" ein), steht nur "RAM <belegt> MB". Gelesen beim ersten Tick und dann alle 20 Ticks; nach jedem Anwenden der Konfiguration wird ab dem nächsten Tick neu gelesen, ein neuer Stil gilt also sofort.
- **15 Geschwindigkeit.** Zeigt Blöcke pro Sekunde, "5.6 m/s": der Abstand der Positionen zweier Ticks, gemittelt über die letzten bis zu 10 Ticks, mal 20. Horizontal, mit `include_vertical` einschließlich der Höhe. `decimals` 0 bis 2 Nachkommastellen (gerundet, halbe Stufe auf). Der Mittelwert beginnt neu (die Anzeige zeigt dann 0) nach einem Sprung von mehr als 5 Blöcken in einem Tick, bei einer neuen Weltinstanz (Dimensionswechsel, neue Welt), bei einer nicht endlichen Position und bei jedem Anwenden der Konfiguration. Leer außerhalb einer Welt. Der größte gezeigte Wert ist 100 m/s.
- **21 Stoppuhr.** Zeigt eine Stoppuhr, "0:00.0", "1:05.3", ab einer Stunde "1:00:00.0" (Stunden nicht begrenzt, Zehntel abgerundet); ohne `tenths` entfällt ".t". Zwei Tasten in der Kategorie "Hengst", beide unbelegt: `stopwatch.toggle` startet und stoppt (ein Stopp behält die Zeit, der nächste Start macht dort weiter), `stopwatch.reset` stoppt und setzt auf null. Beides sind Drücken-Tasten: Loslassen tut nichts; der Kern stellt sie nur zu, solange die Funktion an ist, in einer Welt und ohne offenen Bildschirm. Die Zeit kommt aus der monotonen `TimeSource`, nie aus der Wanduhr; ein Verstellen der Systemuhr ändert sie nicht. Es ist Echtzeit: das Pausenmenü im Einzelspieler und das Verlassen oder Wechseln einer Welt halten eine laufende Stoppuhr nicht an. Der Zustand wird nicht gespeichert und bleibt beim Profilwechsel und beim Schließen der Einstellungen erhalten, außer wenn im neuen Profil die Stoppuhr ausgeschaltet ist: dann hält sie an und behält ihren Wert. Nur das Ausschalten der Funktion hält eine laufende Stoppuhr an (die Zeit bleibt, der Stopp gilt zum letzten Tick, höchstens 50 ms vor dem Ausschalten).

Gemeinsames Verhalten der Textmodule: Ein Text entsteht nur, wenn sich ein gezeigter Wert geändert hat (ein String je Änderung, im eingeschwungenen Zustand nichts). Ist der Text breiter, als der Bildschirm bietet (Breite des Bildschirms geteilt durch die Skalierung des Moduls, minus Polster), wird er beim Zeichnen in der Mitte mit ".." gekürzt (`TextFit.middle`); das Ergebnis ist zwischengespeichert nach Textreferenz und verfügbarer Breite und kostet im Frame nichts. Bei der Server-Adresse greift zuerst die Kürzung auf 40 Zeichen. Nach einem Sprachwechsel verwerfen die Module ihre zwischengespeicherten Textbreiten.

### 7.2 Entscheidungen von M1a, die den Plan geändert haben

- **Ping 0 gilt als unbekannt.** Der Plan zeigte 0 als "0 ms". Ein Server meldet die Latenz des eigenen Eintrags bis zur ersten Aktualisierung mit 0 (nach dem Beitritt bis zu etwa 30 Sekunden); 0 ist also keine Messung. Eine echte 0 ms gibt es praktisch nur auf localhost. Deshalb zeigt das Modul "? ms".
- **Geschwindigkeit: Sprungschwelle 5 Blöcke je Tick, größter Wert 100 m/s.** Der Plan sah 10 Blöcke je Tick vor. Damit liefen Chorusfrucht, Enderperle und ein Respawn in der Nähe als bis zu 160 m/s durch. Die größte rechtmäßige Bewegung ist die Endgeschwindigkeit eines Falls mit 3,92 Blöcken je Tick; die Schwelle liegt darüber, und ein Mittelwert über Schritte von höchstens 5 Blöcken kann 100 m/s nicht überschreiten.
- **Stoppuhr-Tasten sind unbelegt, die Einstellungen weisen darauf hin.** Eine Standardtaste kann auf einer der drei Versionen mit einer Vanilla-Belegung kollidieren (L ist auf 1.21.11 und 26.3 "Fortschritte"). Damit die Tasten auffindbar sind, zeigt die Optionsliste der Stoppuhr den Hinweis "Tasten unter Optionen > Steuerung belegen" (`Feature.hintKey()`).
- **Beide Stoppuhr-Tasten auf derselben physischen Taste:** auf 1.21.11 und 26.3 feuern beide Belegungen im selben Tick in Katalogreihenfolge (Start/Stopp, dann Zurücksetzen), die Stoppuhr endet also gestoppt auf null. Auf 1.8.9 siehe 7.3.
- **Die Stoppuhr steht in der Gruppe Komfort, und die Stil-Zeilen erscheinen für jedes HUD-Modul.** Der Plan nannte die Gruppe Komfort schon, die Einstellungen zeigten Hintergrund, Schatten und Farbe aber nur für die Gruppe HUD; die Stoppuhr zeichnet mit diesem Stil, also gilt die Bedingung jetzt "Gruppe HUD oder HUD-Modul". Offen beim Projektinhaber, noch nicht bestätigt: die Gruppe Komfort der Stoppuhr und die deutschen Kompassbuchstaben N/NO/O/SO.
- **Textmodule passen ihren Text an die Bildschirmbreite an.** Der Renderer hatte keine Breitenbegrenzung: eine 40 Zeichen lange Adresse mit breiten Zeichen oder eine Skalierung ab 1,5 hätte einen 320 Pixel breiten Bildschirm verlassen. Jetzt kürzt `TextHudModule` zu breiten Text in der Mitte (7.1).
- **Server-Adresse: auf 40 Zeichen gekürzt (19, "..", 19) vor dem Anpassen an die Breite, Formatzeichen entfernt, nie aufgelöst, gesendet oder protokolliert, keine Option zum Ausblenden** (das Modul ist beim ersten Start aus).
- **Sprachauflösung mit Familienrückfall.** Der Plan fiel bei einem unbekannten Code gleich auf Englisch zurück; ein Spieler mit `de_at` sähe Englisch. Jetzt: genauer Code, dann eine mitgelieferte Datei derselben Sprache (`de_at` zu `de_de`), dann `en_us` (4.2). Das Ergebnis wird je Code zwischengespeichert (höchstens 64 Codes; darüber wird nicht mehr zwischengespeichert), jede Datei höchstens einmal gelesen.
- **Das Modulbudget misst Grenzkosten** (Abschnitt 8.8): geändert gegenüber der ersten Fassung des Plans; ebenso wird das Budget der vier M0-Module am Median der Läufe beurteilt. Beides sind Regeln des Koordinators vom 22.11.2026, vorbehaltlich Bestätigung durch den Projektinhaber.
- **Ein fehlgeschlagener Schritt der Konfiguration verhindert die übrigen nicht.** `HengstCore.applyConfig` baut das HUD, meldet jeder unterstützten Funktion ihre Konfiguration und veröffentlicht den Funktionszustand in drei getrennt abgesicherten Schritten, in dieser Reihenfolge (der Plan nannte Aufbau, Veröffentlichung, Meldung). Die Meldung steht vor der Veröffentlichung, damit die Felder einer Funktion gesetzt sind, bevor Hooks anderer Threads den neuen Zustand sehen. Eine Funktion, deren Meldung eine Ausnahme wirft, ist in diesem Durchgang im Funktionszustand aus; schlägt der Aufbau des HUD fehl, bleibt das vorherige HUD stehen.

### 7.3 Bekannte Grenzen von M1a

Diese Punkte sind bekannt und nicht behoben; wo es heißt "nicht geprüft", ist es nicht geprüft.

**Nicht am echten Server geprüft.**
- Ping und Server-Adresse wurden in den automatischen Spieltests nicht gegen einen echten Server geprüft: im Einzelspieler zeigen beide nach Entwurf nichts, und ein Mehrspielerlauf war nicht Teil der Tests (der mitgelieferte Testserver der modernen Versionen verlangt `eula=true` im Testbuild, also die Zustimmung zur Mojang-EULA; diese Entscheidung ist beim Projektinhaber offen). Ungeprüft sind damit ein nicht leerer Wert, "? ms" beim Beitritt, die Formen der Adresse und der Serverwechsel. Ihre Kosten je Frame auf einem Server sind nicht gemessen (die Messung in 8.8 überspringt sie, sie zählen dort 0).

**Geschwindigkeit.**
- Eine vom Server gesetzte Fluggeschwindigkeit im Kreativmodus über 100 m/s (Befehl `/flyspeed` eines Administrators) liest sich als Sprung und zeigt 0.
- Bei zwei Nachkommastellen kann ein Wert auf einer Rundungsgrenze zwischen zwei Anzeigen wechseln (Schleichen, etwa 1,295 m/s, flackert zwischen 1.29 und 1.30).
- Nach einem Wechsel des Profils oder der Einstellungen zeigt die Geschwindigkeit einen Tick lang 0, Ping und Server-Adresse sind einen Tick lang leer (jedes Anwenden der Konfiguration setzt ihren Zustand zurück).

**Tasten.**
- Auf 1.8.9 empfängt von zwei Belegungen auf derselben physischen Taste nur eine die Eingabe; das ist Verhalten des Spiels.
- Die Tastenbelegungen speichert das Spiel in seiner `options.txt`. Nach einem Start mit dem ausgelieferten M0-Build verwirft das Spiel die Zeilen von Belegungen, die es nicht kennt (`key_key.hengst.stopwatch.*`); die Stoppuhr-Tasten sind dann neu zu belegen.

**Konfiguration.** Was ein M0-Build an einer M1a-Datei verwirft, steht in Abschnitt 5.

**Sprache und Schrift.**
- Ändert ein Ressourcenpaket nur die Schrift, ohne dass sich die Sprache ändert, bleiben zwischengespeicherte Textbreiten bis zum nächsten Text- oder Sprachwechsel veraltet; dafür gibt es auf keiner Version ein Signal.
- Die Sprache wird auf den modernen Versionen erst im ersten Tick gelesen: bei der Initialisierung der Mod ist der Sprachverwalter noch nicht bereit (`languageCode()` gibt dann `null`). Bis dahin gilt Englisch.

**Uhr.**
- Die Uhr liest die Zeitzone des Systems einmal, wenn die Mod lädt. Ändert sich die Zeitzone des Betriebssystems während einer Sitzung, folgt die Uhr nicht; Sommerzeitwechsel folgt sie, weil der Versatz für den jeweiligen Augenblick abgefragt wird.

**Server.**
- Ein Proxy-Netz, das hinter einer Adresse den Backend-Server wechselt, wird nicht als Serverwechsel erkannt.
- Die Serveradresse wird so verglichen, wie sie getippt wurde, Groß- und Kleinschreibung unterschieden. Eine spätere Sperr-Richtlinie muss sie selbst normalisieren (Abschnitt 9.2).
- Eine Funktion, die eine Server-Sperre abschaltet, obwohl sie in der Konfiguration eingeschaltet ist, bekommt heute keine Benachrichtigung "abgeschaltet" (`onConfigChanged` meldet nur die Konfiguration, nicht den Zustand): eine laufende Stoppuhr liefe unsichtbar weiter. Das ist mit den echten Sperrregeln in M4 zu definieren.

**Messung.**
- Auf 1.8.9 lief der Messrechner bei der Wiederholung auf dem untätigen Rechner in drei von sechs Läufen (1, 5, 6) in einem Zustand, in dem die Fälle mit Modulen etwa 1,5- bis 2,6-mal so lange dauerten (der leere Hook nicht), bei unveränderten 120 Bildern pro Sekunde und ohne sichtbaren anderen Prozess (Lauf 1 ab dem Fall „alle elf“, Läufe 5 und 6 durchgehend; 8.8). Die Ursache ist nicht geklärt; die Werte zählen in der Beurteilung mit.
- Ein einzelner Aufruf der Tastenverteilung allokierte 1192 Byte, höchstens einmal je Spielstart gesehen (3 von 10 modernen Läufen vor der 90-s-Regel: 1.21.11 Läufe 1 bis 5, 26.3 Läufe 1 bis 5; auf 1.8.9 nie), etwa 67 bis 80 s nach dem Start; die Ursache ist nicht geklärt (8.8). Die Allokationsprüfung im Spieltest beginnt deshalb ihr geprüftes Fenster frühestens 90 s nach dem Start.

**Rückstand (bewusst angenommen).**
- `TextFit.middle` baut temporäre Strings, wenn sich ein zu breiter Text ändert (etwa 2 KB je Änderung bei einem langen Koordinatentext mit Skalierung 2). Das ist angenommen; eine Verbesserung wäre eine Messung mit Zeichenpositionen über die drei Adapter und steht im Rückstand.
- Feste Breite im ungünstigsten Fall für Module, deren Textbreite wechselt (Richtung): Rückstand; bis dahin ändert sich die Breite des Kastens mit dem Text.
- GL-Zustand auf 1.8.9 im HUD-Durchgang nur beim Wechsel zwischen Füllen und Text setzen (M1a-Plan, Task 17): nicht nötig, weil die vier M0-Module auf dem untätigen Rechner im Median der Läufe 19,2 µs kosten (Budget 50, 8.8); Kandidat, falls spätere Module das Budget auf 1.8.9 erreichen.

### 7.4 Die drei Funktionen von M1b

Drei HUD-Module mit Gegenständen und Symbolen, auf 1.8.9, 1.21.11 und 26.3, beim ersten Start aus. Gelesen wird über `ItemView` (4.3: undurchsichtige Griffe, gültig bis zum nächsten Tick, nur per Referenz verglichen), gezeichnet über `Canvas.item` (16 × 16) und `Canvas.effectIcon` (18 × 18). Optionen und Standardplatz wie in 7.1.

| Nr | ID | Gruppe | Optionen (Schlüssel: Art, Standard, Bereich) | Standardplatz |
|---|---|---|---|---|
| 4 | `armor` | HUD | `durability`: Auswahl `remaining` / `percent` / `remaining_max` / `none`, Standard `remaining`; `layout`: Auswahl `vertical` / `horizontal`, Standard `vertical`; `color_by_durability`: Schalter, an; `held_item`: Schalter, aus | BOTTOM_RIGHT, -2, -2 |
| 5 | `potion_effects` | HUD | `style`: Auswahl `full` / `compact`, Standard `full`; `hide_vanilla`: Schalter, an (nur 1.21.11 und 26.3) | MIDDLE_LEFT, 2, 17 |
| 16 | `resource_pack` | HUD | `show_count`: Schalter, an | TOP_RIGHT, -2, 108 |

- **4 Rüstung.** Eine Zeile je belegtem Platz in der Reihenfolge Kopf, Brust, Beine, Füße, mit `held_item` zusätzlich die Haupthand; leere Plätze haben keine Zeile, nichts angelegt heißt Größe 0. Zeile: Gegenstand, daneben der Text: `remaining` "123", `percent` "45%" (abgerundet), `remaining_max` "123/363", `none` kein Text. Ein nicht beschädigbarer Gegenstand zeigt seine Anzahl, wenn sie größer als 1 ist. `color_by_durability`: unter 50 % gelb, unter 25 % rot; die Zahl bleibt der Träger. Texte entstehen im Tick, nur wenn sich Griff, Schaden oder Anzahl eines Platzes ändern.
- **5 Trankeffekte.** Eine Zeile je Effekt, sortiert nach Restzeit aufsteigend, unbegrenzte zuletzt, gleiche Zeit nach Name. `full`: Symbol, Name mit Stufe, Restzeit; `compact`: Symbol und Restzeit. Stufe römisch ab II, über X als Zahl. Restzeit "m:ss", ab einer Stunde "h:mm:ss", unbegrenzt "∞" auf 1.21.11 und 26.3 und "**:**" auf 1.8.9 (wie das jeweilige Spiel). Name und Stufe entstehen nur bei geänderter Effektmenge, die Restzeit nur bei einer neuen Sekunde. `hide_vanilla` blendet die Vanilla-Effektsymbole oben rechts aus, solange das Modul läuft; ist das Modul aus, zeichnet das Spiel sie wie immer.
- **16 Resourcepack.** "Pack: Faithful", mit `show_count` "Pack: Faithful (+2)": oberstes aktives Paket ohne Standardpaket (modern ohne Pakete, die `isRequired()` und nicht fest positioniert sind, also ohne Vanilla und das Ressourcenpaket der Fabric-Mods). Formatzeichen entfernt, auf 40 Zeichen gekürzt (19, "..", 19). Kein Paket: leer, ohne Größe. Die Namen werden nur nach einem Neuladen der Ressourcen gelesen (`GameView.resourcePackGeneration()`), nie je Tick abgefragt.
- **Bekannter Konflikt bei 320 × 240.** Drei breiteste Effektzeilen und eine 40 Zeichen lange Paketzeile überdecken sich an ihren Standardplätzen; der Überdeckungstest führt das als geprüfte Ausnahme. Auf größeren Bildschirmen nicht.
- **1.8.9, Zeichnen von Gegenständen.** `LegacyCanvas.item` schaltet Licht und Tiefentest für den Gegenstand ein und stellt danach den Zustand des HUD-Durchgangs wieder her; wurde ein Gegenstand gezeichnet, löscht der Durchgang am Ende den Tiefenpuffer, damit Chat und Spielerliste nicht dahinter verschwinden.

*Im Spiel geprüft (Spieltests, 2026-12-06, Agent-Desktop):* 1.21.11 und 1.8.9 komplett grün, beide Phasen (Rüstung mit zwei Teilen, Haltbarkeitsfarbe und Prozentstil, Effekte mit Symbolen, Sortierung, unbegrenztem Effekt und Glyphe, `hide_vanilla` per Pixelvergleich auf 1.21.11, Paket "hengst-test" nach Neuladen und leer nach Abwahl, Allokation 0 Byte, Kosten). 26.3: alle Funktionsschritte grün; der Messlauf am Ende der ersten Phase und die Neustart-Phase liefen nicht, weil der Messmodus auf 26.3 auf den Eingabefokus des Fensters wartet (`SDL_WINDOW_INPUT_FOCUS`), den ein Fenster auf dem unsichtbaren Agent-Desktop nicht bekommt; sie brauchen den sichtbaren Desktop.

*Nicht geprüft:* dass die Paket-Generation auf 1.21.11 und 26.3 auch bei einem Sprachwechsel steigt (kein Testschritt); ein Server-Ressourcenpaket (braucht einen Server); die Effektsymbole auf 1.8.9 wurden per Pixel gezeichnet gesehen, aber nicht Zelle für Zelle gegen die Textur verglichen.

### 7.5 M2 im Einzelnen

Sechs Schalter über Elementen des Spiels, keine verschiebbaren HUD-Module (Basisklasse `VanillaTweak`, kein Layout, nicht im HUD-Editor). Alle beim ersten Start aus; ausgeschaltet zeichnet jedes ersetzte Element das Original, und jeder Mixin prüft zuerst `FeatureState.on(<nr>)` und kehrt unverändert zurück. Gesperrt (Abschnitt 9) liefert jede Abfrage die Werte des Spiels.

| Nr | ID | Gruppe | Optionen (Schlüssel: Art, Standard, Bereich) |
|---|---|---|---|
| 17 | `scoreboard` | HUD | `scale`: Zahl 0,5 bis 1,5, Schritt 0,05, Standard 1,0; `offset_y`: Ganzzahl -100 bis 100 GUI-Pixel, Standard 0; `hide_numbers`: Schalter, aus; `background`: Ganzzahl 0 bis 100 (Deckkraft in %), Standard 30 (= Vanilla) |
| 18 | `boss_bar` | HUD | `scale`: 0,5 bis 1,5, Standard 1,0; `hidden`: Schalter, aus; `offset_y`: 0 bis 100, Standard 0 |
| 19 | `tab_ping` | HUD | `colour`: Schalter, an |
| 20 | `saturation` | HUD | `style`: Auswahl `text` / `bar`, Standard `text` |
| 26 | `crosshair` | HUD | `shape`: Auswahl `cross` / `dot` / `cross_dot` / `circle`, Standard `cross`; `length`: 1 bis 10, Standard 4; `thickness`: 1 bis 4, Standard 1; `gap`: 0 bis 8, Standard 1; `colour`: Auswahl `white` / `yellow` / `lime` / `aqua` / `red` / `orange` / `gray` / `black`, Standard `white`; `outline`: Schalter, an |
| 38 | `overlays` | Optik | `fire_offset`: Zahl 0 bis 0,15, Schritt 0,05, Standard 0,1; `fire_hidden`: Schalter, aus; `pumpkin_hidden`: Schalter, an; `shield_offset`: Zahl 0 bis 0,05, Schritt 0,01, Standard 0,05 (nur 1.21.11 und 26.3) |

- **17 Scoreboard.** Lage bleibt am rechten Rand, Mitte (Vanilla-Anker), skaliert um diesen Anker und um `offset_y` verschoben. `hide_numbers` lässt die Punktzahlen weg, `background` ersetzt die Deckkraft des Hintergrunds.
- **18 Bossleiste.** Skaliert mit `scale` und um `offset_y` nach unten verschoben; `hidden` blendet sie aus (auf 1.8.9 zählt der Rückzähler der Leiste dabei weiter herunter wie im Spiel).
- **19 Tab-Ping.** Zahl in ms statt der Balken in der Spielerliste, so wie der Server sie meldet; mit `colour` grün unter 150, gelb unter 300, sonst rot, die Zahl bleibt der Träger. 0 oder weniger erscheint grau als "?", über 9999 als "9999+". Die Spalte wird breiter. Je Zahl entsteht höchstens einmal ein Text.
- **20 Sättigung.** `text`: "5.4" rechts neben der Hungerleiste; `bar`: dünner Balken über der Hungerleiste. Gezeichnet nur, wenn das Spiel selbst die Hungerleiste zeichnet; ausgeblendet, wenn die Gesundheit eines Reittiers sie ersetzt. Auf 1.8.9 lässt das Spiel die Hungerleiste in jedem Fahrzeug weg, also auch im Boot; dort keine Sättigung.
- **26 Fadenkreuz.** Parametrisch aus Rechtecken (`CrosshairModel`, neu nur bei Optionsänderung), gezeichnet mit `Canvas.fill`, mit Vorschau über den Optionen in den Einstellungen. Ersetzt wird nur der Zeichenaufruf des Vanilla-Kreuzes; wo das Spiel zeichnet (Ego-Sicht, nicht im Zuschauermodus, nicht als F3-Achsen), entscheidet weiter das Spiel. Die Angriffsanzeige des Spiels bleibt. 1.8.9 zeigt das Fadenkreuz wie Vanilla auch in F5. Kein Pixel-Editor.
- **38 Overlays.** Das Feuer wird um `fire_offset` tiefer gezeichnet (Quad-Einheiten, zum Vanilla-Wert addiert); der Bereich endet auf allen Versionen bei 0,15 (gespeicherte höhere Werte werden auf 0,15 begrenzt), weil das Feuer bei 0,2 auf 1.8.9 bei FOV 70 nur noch auf Höhe der Hotbar liegt und in einzelnen Flammen-Frames gar nicht sichtbar ist (auf 1.21.11 rutscht es ab 0,3 ganz aus dem Bild). `fire_hidden` blendet es nur aus, solange der Spieler Feuerresistenz hat, sonst bleibt es die Vanilla-Warnung vor eigenem Schaden. `pumpkin_hidden` entfernt die Kürbis-Abdeckung. `shield_offset` senkt den Schild in der Hand; bei 0,05 liegen noch 76 % seiner Fläche über der Hotbar (0,10: 51 %, 0,30: 0 %), deshalb ist 0,05 Standard und Höchstwert. Schild gibt es auf 1.8.9 nicht, die Option erscheint dort nicht.

*Im Spiel geprüft (Spieltests, 2026-12-06, Agent-Desktop):* 1.21.11 und 1.8.9 komplett grün: Seitenleiste mit `scale` 0,5, `offset_y` und `hide_numbers` (Pixelrechteck gegen die Basis), Bossleiste versteckt (modern `/bossbar`, 1.8.9 ein Wither ohne KI), Tab ohne Fehler, Sättigung als Text an der erwarteten Stelle, im Boot (modern) sichtbar und auf einem Pferd mit Gesundheitsanzeige nicht, Fadenkreuz `cross_dot` rot in der Bildmitte (modern auch: nichts in F5), Feuer tiefer bei 0,1 und noch sichtbar beim Höchstwert (seit der Begrenzung auf 0,15 in jedem Frame oberhalb der Hotbar gefordert), `fire_hidden` mit Feuerresistenz, Kürbis ausgeblendet, Schild bei 0,05 tiefer (modern). 26.3: alle diese Schritte grün, Messlauf und Neustart-Phase nicht (7.4).

*Nicht geprüft:* die Ping-Zahl selbst (im Einzelspieler zeigt das Spiel keine Spielerliste mit Einträgen; braucht einen Server); das Fadenkreuz bei offenem Chat (kein Testschritt; der Kern zeichnet dann nichts und unterdrückt das Vanilla-Kreuz); alle Mehrspieler-Prüfungen; eigene Grenzkosten für Fadenkreuz, Sättigung und Tab-Ping (der Spieltest misst HUD-Module, nicht diese Hooks; ausgeschaltet kostet jeder Hook ein `volatile`-Lesen).

### 7.6 M3 im Einzelnen

**Stand: gebaut und mit Unit-Tests geprüft, noch nie im Spiel gelaufen.** Die Spieltest-Schritte sind geschrieben und kompilieren auf allen drei Versionen; gelaufen sind sie nicht. Alles unten ist das beabsichtigte Verhalten, belegt nur durch die Unit-Tests von Kern und Adaptern. Alle sechs Funktionen sind beim ersten Start aus.

| Nr | ID | Art, Gruppe | Optionen (Schlüssel: Art, Standard, Bereich) | Standardplatz |
|---|---|---|---|---|
| 12 | `combo` | HUD-Modul, HUD | `hide_when_zero`: Schalter, an | TOP_RIGHT, -2, 122 |
| 14 | `item_counter` | HUD-Modul, HUD | `arrows`, `potions`, `totems` (Totems nur 1.21.11 und 26.3), `hide_zero`: Schalter, alle an | TOP_RIGHT, -2, 136 |
| 22 | `cooldowns` | HUD-Modul, HUD (nur 1.21.11 und 26.3) | keine | BOTTOM_CENTER, 0, -53 |
| 27 | `hit_color` | Schalter über dem Spiel, Optik | `colour`: Auswahl `red` / `orange` / `yellow` / `lime` / `aqua` / `blue` / `purple` / `white`, Standard `red`; `opacity`: Ganzzahl 0 bis 100, Standard 30 | – |
| 30 | `old_animations` | Schalter über dem Spiel, Optik (nur 1.8.9) | `block_hit`: Schalter, an | – |
| 41 | `toggle_sprint` | HUD-Modul, Komfort | `always_sprint`: Schalter, aus; zwei eigene Tasten (Sprint umschalten, Schleichen umschalten), beide unbelegt | TOP_LEFT, 2, 86 |

- **12 Combo.** Zählt die Angriffe, die der Client auf dasselbe Ziel sendet, nicht vom Server bestätigte Treffer. Ein anderes Ziel beginnt neu bei 1. Zurück auf 0 nach 3 s ohne Angriff, bei eigenem Schaden (`hurtTime` steigt), bei einem Weltwechsel und beim Ausschalten. Modern kommt der Angriff über `AttackEntityCallback`, der auch im integrierten Server feuert; gezählt wird nur die Client-Seite.
- **14 Item-Zähler.** Eine Zeile, z. B. "Arrows: 79  Potions: 3  Totems: 1"; eine Sorte mit 0 Stück entfällt mit `hide_zero`. Gelesen alle 10 Ticks und sofort nach einer Konfigurations-, Sprach-, Welt- oder Schalteränderung. 1.8.9 kennt nur Pfeile und Tränke und keine Nebenhand.
- **22 Cooldowns.** Eine Zeile je Abklinggruppe (zwei Stapel Enderperlen sind ein Eintrag) mit Gegenstandssymbol und Restsekunden, aus Hotbar und Nebenhand, höchstens 10 Einträge. Auf 1.8.9 nicht gebaut: dort gibt es keine Item-Cooldowns.
- **27 Trefferfarbe.** Farbe und Stärke der Schadenstönung getroffener Lebewesen; Standard ist die Farbe des Spiels (rot, 30 %). Zeitpunkt und Dauer der Tönung bleiben die des Spiels.
- **30 Alte Animationen.** Nur `block_hit`: der Schwung des Arms während des Blockens mit dem Schwert wie in 1.7. Nicht gebaut sind ein zusätzlicher Schwung beim Halten beider Maustasten und weitere 1.7-Animationen.
- **41 Toggle Sprint/Schleichen.** Ein Druck auf die eigene Taste hält die Sprint- bzw. Schleichtaste des Spiels, der nächste lässt sie los; `always_sprint` hält Sprint dauerhaft. Die Mod hält die Taste zu Beginn jedes Ticks selbst; das Spiel sprintet dann genau wie mit gehaltener Taste (also nicht hungrig, nicht im Wasser). Bei offenem Bildschirm (Chat, Inventar) und beim Ende lässt sie die Taste genau einmal los; eine Taste, die sie nie gehalten hat, fasst sie nicht an. HUD-Zeile "Sprinting", "Auto sprint" oder "Sneaking", sonst Größe 0. Der Hinweis in den Einstellungen nennt den Konflikt mit der eigenen Umschaltoption des Spiels.
- **Bekannte Grenze.** Schaltet sich die Mod nach einem Fehler in einem Hook selbst ab, bleiben eine gerade gehaltene Umschalttaste und eine geänderte Trefferfarbe bis zum nächsten Tastenereignis bzw. Neustart stehen.
- **Überdeckung bei 320 × 240.** Neue geprüfte Ausnahme im Überdeckungstest: Trankeffekte gegen Item-Zähler.

*Nicht geprüft (alles im Spiel):* Combo mit zwei Treffern (modern nicht doppelt trotz Server-Rückruf), Ablauf nach 3 s, Ende bei eigenem Schaden; Item-Zähler-Text; Cooldowns von Enderperlen; Trefferfarbe an Texel (modern) und getroffenem Tier (1.8.9); Blockschwung auf 1.8.9; Toggle-Sprint mit Chat auf und zu und beim Ausschalten; Konflikt mit der Umschaltoption des Spiels; Lage der neuen Module bei 320 × 240; Combo und Cooldowns auf einem echten Server; Kosten der neuen Module.

### 7.7 M4 im Einzelnen

**Stand: gebaut und mit Unit-Tests geprüft, noch nie im Spiel gelaufen.** Die Spieltest-Schritte für den Einzelspieler sind geschrieben und kompilieren auf allen drei Versionen; gelaufen sind sie nicht. Die Sperren selbst sind nur mit Unit-Tests geprüft (kein Server im Spieltest). Alle fünf Funktionen sind beim ersten Start aus; kein eigener Versionssprung (die Jars heißen weiter 0.2.0).

| Nr | ID | Art, Gruppe | Optionen (Schlüssel: Art, Standard, Bereich) | Standardplatz |
|---|---|---|---|---|
| 13 | `reach` | HUD-Modul, HUD | keine | TOP_CENTER, 0, 44 |
| 23 | `zoom` | Schalter über dem Spiel, Optik | `factor`: Ganzzahl 2 bis 10, Standard 4; `slow_mouse`: Schalter, an; eine eigene Halte-Taste, unbelegt | – |
| 24 | `freelook` | Schalter über dem Spiel, Optik | `third_person`: Schalter, an; eine eigene Halte-Taste, unbelegt | – |
| 36 | `hitboxes` | Schalter über dem Spiel, Optik | `colour`: Auswahl `game` / `white` / `red` / `orange` / `yellow` / `lime` / `aqua` / `blue` / `purple`, Standard `game`; `players`, `mobs`, `others`, `eye_height`, `look_line`: Schalter, alle an | – |
| 39 | `static_fov` | Schalter über dem Spiel, Optik | keine | – |

- **13 Reichweite.** "Reach: 3.14": Abstand in Blöcken von den Augen des Spielers zu dem Punkt, an dem das Fadenkreuz das angegriffene Wesen traf, für den letzten Angriff des Clients; 3 s danach ausgeblendet. Nur eine Anzeige. Der Kern nimmt nur endliche Werte von 0 bis 64 an. Modern zählt nur die Client-Seite des Rückrufs, und nur wenn `Minecraft.hitResult` das angegriffene Wesen trifft.
- **23 Zoom.** Solange die eigene Taste gehalten wird, wird das Sichtfeld der Welt durch `factor` geteilt (die Hand bleibt unverändert); mit `slow_mouse` dreht die Maus im selben Verhältnis langsamer. Loslassen, ein offener Bildschirm, das Verlassen der Welt, das Ausschalten oder eine Sperre beenden den Zoom.
- **24 Freelook.** Solange die eigene Taste gehalten wird, dreht die Maus nur die Kamera; Spieler und Laufrichtung bleiben. Start ist die Blickrichtung beim Drücken, die Neigung ist auf ±90° begrenzt. Mit `third_person` wechselt die Mod aus der ersten Person in die dritte Person (hinten) und beim Loslassen zurück; hat der Spieler die Ansicht dazwischen selbst geändert, bleibt seine. Folgt die Kamera einem anderen Wesen (Zuschauermodus), greift Freelook nicht.
- **36 Hitboxen.** Nur die Hitboxen des Spiels (F3+B): Farbe des Hauptrahmens (modern auch der Mittelpunkt; `game` lässt Weiß und das Grün der Server-Kopie), Filter nach Spielern, anderen Lebewesen ("mobs", auch Rüstungsständer) und allem übrigen, Augenhöhe und Blickrichtung ausblendbar. Modern bekommt die Blickrichtung dafür die Deckkraft 0, auf 1.8.9 einen Nullvektor (dort zeichnet das Spiel ohne Mischen, Deckkraft 0 würde nichts verbergen).
- **39 Statisches Sichtfeld.** Der Bewegungsfaktor des Sichtfelds (Sprinten, Geschwindigkeit, Fliegen, Bogen) bleibt 1. Das Fernrohr (modern) behält seine Vergrößerung.
- **Kosten.** Alle Hooks lesen zuerst `ENABLED` und `FeatureState`; Unit-Tests messen unter 2048 Byte für 20 000 Aufrufe aller Abfragen (0 Byte pro Aufruf). Die Hitbox-Hooks laufen nur mit F3+B.

**Sperren (Abschnitt 9).** Sperrbar sind 13, 24, 36, 44, 45 und die M3-Funktionen 12, 22, 27, 30, 41 (Entscheidung im Plan: was große Server öffentlich verbieten, ist sperrbar). Eine Sperre schaltet die Funktion über das Zustandstor ab; die Funktion bekommt `onGateChanged(false)` und lässt gehaltene Tasten, Combos, Zoom und Freelook los, die Stoppuhr hält an. Der Einstellungsbildschirm zeigt den Namen gesperrter Funktionen in der Hinweisfarbe und die Zeile "Auf diesem Server gesperrt: <Host>"; jede sperrbare Funktion hat auf einem Server zusätzlich den Schalter "Auf diesem Server aus" (eigene Sperre, gespeichert in `settings.json` unter `serverLocks`, je normalisiertem Host).

*Nicht geprüft (alles im Spiel):* Zoom, Mausgeschwindigkeit und Hand beim Zoom; Freelook mit echter Maus, dritte Person und Rückkehr, Zusammenspiel mit F5; Hitbox-Farbe, Filter, Augenhöhe und Blickrichtung an Pixeln (modern ob Deckkraft 0 die Linie wirklich verbirgt); statisches Sichtfeld beim Sprinten; Reichweite gegen ein echtes Ziel; alle Sperren auf einem Server (Beitritt, Wechsel, Verlassen, Anzeige im Einstellungsbildschirm, eigene Sperre); Kosten der neuen Hooks im Spiel.

### 7.8 M5 im Einzelnen

**Stand: gebaut und mit Unit-Tests geprüft, noch nicht im Spiel gelaufen.** Die Spieltest-Schritte für den Einzelspieler sind geschrieben und kompilieren auf allen drei Versionen; gelaufen sind sie nicht. Die Mixin-Ziele sind per javap an den Jars der drei Versionen belegt, angewendet wurden die Mixins noch nie. Alle acht Funktionen sind beim ersten Start aus, keine ist sperrbar (Spec 9.1: Ergänzungen der Liste entscheidet der Mensch); kein eigener Versionssprung (die Jars heißen weiter 0.2.0).

| Nr | ID | Art, Gruppe | Optionen (Schlüssel: Art, Standard, Bereich) |
|---|---|---|---|
| 25 | `fullbright` | Schalter über dem Spiel, Optik | `strength`: Ganzzahl 0 bis 100, Standard 100 |
| 29 | `block_outline` | Schalter über dem Spiel, Optik | `colour`: Auswahl `game` / `white` / `red` / `orange` / `yellow` / `lime` / `aqua` / `blue` / `purple`, Standard `game`; `opacity`: Ganzzahl 10 bis 100, Standard 40 (wie das Spiel) |
| 31 | `item_physics` | Schalter über dem Spiel, Optik | keine |
| 32 | `particles` | Schalter über dem Spiel, Optik | `amount`: Ganzzahl 0 bis 100 (Prozent), Standard 50 |
| 33 | `time` | Schalter über dem Spiel, Optik | `hour`: Ganzzahl 0 bis 23, Standard 12 |
| 34 | `weather` | Schalter über dem Spiel, Optik | `weather`: Auswahl `clear` / `rain` / `thunder`, Standard `clear` |
| 37 | `tnt_countdown` | Schalter über dem Spiel, Optik | keine |
| 49 | `chunk_borders` | Schalter über dem Spiel, Optik | eine eigene Taste, unbelegt |

- **25 Fullbright.** Die Lightmap wird gebaut, als hätte der Spieler Nachtsicht mit der Stärke `strength`; ein echter Trank mit höherer Stärke bleibt. Auf 1.8.9 fragt die Mod die Stärke des Spiels nur, wenn der Effekt wirklich da ist (die Methode des Spiels liest sonst ins Leere).
- **29 Block-Umrandung.** Farbe und Deckkraft der Linie um den anvisierten Block; `game` behält die Farbe des Spiels. Eine Füllung des Blocks gibt es auf keiner Version: modern hat das Spiel dafür keinen Zeichenpfad, und halb bauen wäre schlechter als weglassen.
- **31 Item-Physik.** Liegende Gegenstände wippen und drehen sich nicht mehr; jeder behält eine eigene feste Drehung (aus dem Zufallswert, den das Spiel ohnehin je Gegenstand hat). Flache Gegenstände liegen auf dem Boden, Blöcke stehen. Die Aufsammel-Animation ist unverändert.
- **32 Partikel.** Von neuen Partikeln bleibt der Anteil `amount` (gleichmäßig verteilt, kein Zufall), bei 0 keiner. Es kommt nie ein Partikel hinzu. Die Aufsammel-Animation von Gegenständen ist kein Effekt und bleibt.
- **33 Zeit.** Der Client zeigt die Stunde `hour` (0 = Mitternacht, 6 = Sonnenaufgang, 12 = Mittag); der Tageszähler bleibt, also auch die Mondphase. Nur die Client-Welt; der Server und seine Zeit bleiben unberührt.
- **34 Wetter.** Der Client zeigt klares Wetter, Regen oder Gewitter (Regen, Himmel, Nebel, Geräusche, die das Spiel aus der Stärke ableitet); Blitze schickt weiter nur der Server. Nur die Client-Welt.
- **37 TNT-Countdown.** Über gezündetem TNT steht die Restzeit in Sekunden mit einer Nachkommastelle (aufgerundet), grün über 2 s, gelb über 1 s, sonst rot, aus der Zündzeit, die der Server ohnehin mitschickt. Sichtbar wie ein Name (bis 64 Blöcke), aber nie durch Blöcke (Fairness, 1.4). Ein eigener Name des TNT bleibt.
- **49 Chunk-Grenzen.** Ein Druck auf die eigene Taste schaltet die Grenzen um. Modern ist das der Debug-Eintrag des Spiels (wie F3+G); er bleibt nach dem Abschalten der Funktion, wie er ist. 1.8.9 hat kein F3+G, die Mod zeichnet eigene Linien: rot an den Ecken der Nachbar-Chunks, gelb alle zwei Blöcke an den Wänden des eigenen Chunks, blau an den 16er-Grenzen der Höhe. Mit reduzierten Debug-Infos (vom Server verlangt) wird nichts umgeschaltet und auf 1.8.9 nichts gezeichnet.
- **Kosten.** Alle Hooks lesen zuerst `ENABLED` und `FeatureState`; Unit-Tests messen unter 2048 Byte für 20 000 Aufrufe aller Abfragen. Allokationen bleiben: ein TNT-Label einmal je angezeigtem Wert, der `CallbackInfo` der Partikel-Hooks je neuem Partikel und auf 1.8.9 der des TNT-Hooks je gezeichnetem TNT (beides nur, wenn das Spiel ohnehin ein Partikel bzw. TNT erzeugt bzw. zeichnet).
- **Fairness (1.4, 2).** Alle acht ändern nur, wie der Client die Welt zeigt, oder zeigen, was der Server ohnehin schickt (Zündzeit, Chunk-Lage wie F3+G). Keine liest oder zeigt etwas durch Blöcke.

*Nicht geprüft (alles im Spiel):* jedes Mixin beim Laden; Helligkeit mit Fullbright; Farbe der Umrandung an Pixeln; liegende Gegenstände (Höhe, Stapel, kein Versinken im Boden); Partikelzahl mit 0 % und 50 %; Himmel bei geänderter Zeit (26.3 Uhr-Pfad); Regen und Gewitter auf dem Client bei klarem Server; Lage, Farbe und Verdeckung des TNT-Labels; Chunk-Grenzen modern über den Debug-Eintrag und auf 1.8.9 die eigenen Linien; Kosten der neuen Hooks im Spiel.

### 7.9 M6 im Einzelnen

**Stand: gebaut und mit Unit-Tests geprüft, noch nicht im Spiel gelaufen.** Die Spieltest-Schritte für den Einzelspieler (`ChatGameSteps` modern, `LegacyChatGameSteps` 1.8.9) sind geschrieben und kompilieren auf allen drei Versionen; gelaufen sind sie nicht. AutoGG braucht einen Server und ist nur mit Unit-Tests geprüft. Alle vier Funktionen sind beim ersten Start aus; kein eigener Versionssprung.

| Nr | ID | Art, Gruppe | Optionen (Schlüssel: Art, Standard, Bereich) |
|---|---|---|---|
| 35 | `nametags` | Schalter über dem Spiel, Optik | `own`: Schalter, an |
| 42 | `chat` | Schalter über dem Spiel, Komfort | `timestamps`: Schalter, aus; `seconds`: Schalter, aus; `stack`: Schalter, an; `search`: Schalter, an; `history`: Ganzzahl 100 bis 1000, Standard 300 |
| 46 | `auto_text` | Schalter über dem Spiel, Komfort | `autogg`: Schalter, aus; `autogg_text`: Text, Standard "gg", höchstens 100 Zeichen; `text_1` bis `text_3`: Text, leer, höchstens 100 Zeichen; drei eigene Tasten (Text 1 bis 3), unbelegt |
| 47 | `nick_hider` | Schalter über dem Spiel, Optik | `nick`: Text, Standard "You", höchstens 16 Zeichen; `chat`, `tab`, `nametag`: Schalter, alle an |

- **Texteingabe.** Neues Widget `TextFieldWidget` im Kern (Cursor, Rücktaste, Entf, Pos1, Ende, Pfeile, Enter beendet die Eingabe), neue Optionsart `TEXT` (beim Lesen bereinigt und begrenzt, höchstens 256 Zeichen je Option), Zeichen kommen über `UiScreen.charTyped` (modern `CharacterEvent`, nur druckbare Zeichen der Grundebene; 1.8.9 das Zeichen aus `keyPressed(char, int)`). Der Einstellungsbildschirm hat unten links neben "Fertig" ein Suchfeld: es filtert die Funktionsliste wörtlich (ohne Groß-/Kleinschreibung) nach Name und ID; Escape verlässt zuerst das Feld, dann den Bildschirm.
- **42 Chat.** Zeitstempel "[hh:mm] " (wahlweise mit Sekunden, Ortszeit) vor jeder neuen Zeile; eine Zeile, die genau der vorigen gleicht (Klartext ohne Formatcodes), ersetzt diese mit " (xN)" (höchstens 9999); die Historie hält statt 100 bis zu 1000 Zeilen (gespeicherte und gezeigte Zeilen, beide Konstanten). Die Suchleiste über den Chatzeilen im offenen Chat filtert die gezeigten Zeilen wörtlich und ohne Groß-/Kleinschreibung (höchstens 64 Zeichen); Enter in der Leiste sendet nichts, Schließen des Chats leert sie. Nichts aus dem Chat wird gespeichert oder auf die Platte geschrieben; die Suchanfrage auch nicht.
- **46 Auto-Text.** AutoGG schickt den eigenen Text `autogg_text`, wenn eine Zeile vom Server mit einem Auslöser der mitgelieferten Liste `hengst/autogg-triggers.json` beginnt (Formatcodes und Steuerzeichen am Anfang übersprungen, wörtlicher Vergleich, kein Muster). Die Liste nennt nur Hypixel (`hypixel.net`) mit Auslösern, die keine Spielerzeile "Name: Text" sein können. Grenzen der Datei: 16 KiB, 64 Server, 16 Hosts und 16 Auslöser je Eintrag, Auslöser 4 bis 64 Zeichen ohne Formatcodes und Steuerzeichen. Die drei Text-Tasten schicken `text_1` bis `text_3`. Gesendet wird nur, was der Spieler selbst in die Optionen geschrieben hat: bereinigt, höchstens 100 Zeichen, nie mit '/' am Anfang (also nie ein Befehl; die Adapter lehnen '/' ein zweites Mal ab), höchstens eine Nachricht je 3 s für AutoGG und Tasten zusammen, AutoGG zusätzlich höchstens einmal je 10 s. Modern nimmt AutoGG nur Systemzeilen (Fabric `ClientReceiveMessageEvents.GAME`, ohne Aktionsleiste), 1.8.9 jede Chatzeile vom Server außer der Aktionsleiste. **Sperrbar** (Abschnitt 9); ausgeschaltet, gesperrt oder ohne Verbindung wird nichts gesendet.
- **35 Eigenes Namensschild.** In der dritten Person (hinten oder vorn) zeigt das Spiel das eigene Namensschild, außer der Spieler ist unsichtbar oder das HUD ist mit F1 ausgeblendet. Nur das eigene Bild; jede andere Entscheidung des Spiels bleibt.
- **47 Nick-Hider.** Der eigene Kontoname wird als ganzes Wort (Groß-/Kleinschreibung beachtet, Formatcode davor zählt als Grenze) durch den Nick ersetzt: in neuen Chatzeilen (die Stile der Teile bleiben, ein über zwei Teile verteilter Name bleibt stehen), im eigenen Eintrag der Tabliste (erkannt an der UUID) und auf dem eigenen Namensschild. Nur die eigene Anzeige; nichts davon wird gesendet.
- **Fremder Text.** Chatzeilen, Namen und Tablisteneinträge vom Server werden nur gelesen: als Klartext ohne Formatcodes und Steuerzeichen (`ChatText`, begrenzt auf 4096 Zeichen) für wörtliche Vergleiche, oder Teil für Teil kopiert, wenn der eigene Name ersetzt wird. Kein fremder Text wird als Pfad, Befehl, Muster (Regex) oder Formatzeichenfolge verwendet, gespeichert oder gesendet.
- **Kosten.** Alle Hooks lesen zuerst `ENABLED` und `FeatureState`; aus ist das ein Feld und ein flüchtiger Lesezugriff. Die Chat-Arbeit läuft einmal je neuer Zeile, nicht je Frame; ein gestapeltes Duplikat baut die gezeigten Zeilen einmal neu (begrenzt durch die Historienlänge). Tabliste und Namensschild ersetzen den Namen nur für den eigenen Eintrag; weil das Spiel den Namen je Frame neu baut, kostet das bei offener Tabliste bzw. sichtbarem eigenen Schild eine kleine Zuweisung je Frame (im Spiel noch nicht gemessen).
- **Entscheidungen.** Gestapelt wird nur die unmittelbar vorige Zeile; die Suchanfrage wird nie gespeichert und bei Sperre oder Schließen geleert; 35 und 47 sind nicht sperrbar (nur die eigene Anzeige), 46 schon; modern übernimmt die Suchleiste nicht den Filter `setVisibleMessageFilter` von 26.3 (der gehört den Chat-Fähigkeiten des Spiels und verwirft gefilterte Zeilen ganz).

*Nicht geprüft (alles im Spiel):* Zeitstempel, Stapeln und Historie an echten Chatzeilen; Suchleiste mit echter Maus und Tastatur (Fokuswechsel, Enter, Escape) auf allen drei Versionen; eigenes Namensschild in F5 an Pixeln; Nick in Chat, Tabliste und Namensschild; Text-Tasten und AutoGG auf einem Server (lokaler Testserver mit einer Auslöserzeile), Sperre von 46 auf einem Server; Kosten der neuen Hooks im Spiel.

### 7.10 M7 im Einzelnen

**Stand: gebaut und mit Unit-Tests geprüft, noch nicht im Spiel gelaufen.** Die Spieltest-Schritte für den Einzelspieler sind geschrieben und kompilieren auf allen drei Versionen; gelaufen sind sie nicht. Die Mixin-Ziele sind per javap bzw. am dekompilierten Spiel der drei Versionen belegt, angewendet wurden die Mixins noch nie; Shader und Post-Effekte wurden nie kompiliert. Alle drei Funktionen sind beim ersten Start aus und keine ist sperrbar (Spec 9.1 nennt keine von ihnen); kein eigener Versionssprung (die Jars heißen weiter 0.2.0).

| Nr | ID | Art, Gruppe | Optionen (Schlüssel: Art, Standard, Bereich) |
|---|---|---|---|
| 28 | `motion_blur` | Schalter über dem Spiel, Optik | `strength`: Auswahl `low` / `medium` / `high`, Standard `medium` (Anteil des vorigen Bildes 0,5 / 0,7 / 0,85) |
| 40 | `glint_color` | Schalter über dem Spiel, Optik (nur 1.8.9 und 1.21.11) | `colour`: Auswahl `white` / `red` / `orange` / `yellow` / `lime` / `aqua` / `blue` / `purple` / `pink`, Standard `aqua`; `purple` ist der Ton des Spiels |
| 48 | `menu_blur` | Schalter über dem Spiel, Optik | `blur`: Ganzzahl 0 bis 10, Standard 5 (wie das Spiel); `gui_scale`: Auswahl `game` / `auto` / `1` bis `6`, Standard `game` |

- **28 Bewegungsunschärfe.** Jedes Bild wird mit dem vorigen gemischten Bild überblendet. Modern liefert die Mod je Stärke einen Post-Effekt (`assets/hengst/post_effect/motion_blur_<version>_<stufe>.json`) mit einem dauerhaften Ziel `previous` und einem eigenen Fragment-Shader je Shader-Schreibweise (`assets/hengst/shaders/post/motion_blur_26_3.fsh` mit `layout(location)`, `motion_blur_1_21_11.fsh` ohne); beide Knoten liefern alle Dateien aus, jeder benutzt nur seine. Ein frisch angelegtes Ziel hat Alpha 0, dann geht das neue Bild unverändert durch. 1.8.9 hält einen eigenen Framebuffer mit dem vorigen Bild, blendet ihn mit `GL_CONSTANT_ALPHA` über das neue und kopiert das Ergebnis zurück; bei einer Größenänderung wird er neu angelegt, beim Abschalten gelöscht. Die Spur hängt an der Bildrate (derselbe Anteil verblasst bei wenig FPS schneller). Unschärfe gilt für die Welt; HUD und Menüs bleiben scharf.
- **40 Glanzfarbe.** 1.8.9 färbt eine graue Textur mit der Konstante -8372020 (Gegenstände) bzw. einem gedimmten Ton (Rüstung): die Konstante wird die gewählte Farbe, der Rüstungston wird je Kanal mit demselben Verhältnis skaliert. 1.21.11 backt das Lila in die Textur und zeichnet sie mit weißem Farbmodulator; für die Pipeline `GLINT` wird der Modulator das Verhältnis aus Zielfarbe und Lila (Kanäle über 1 erlaubt). **26.3 nicht gebaut:** dort steckt der Glanz in `item.fsh`/`entity.fsh` (`GlintAlpha * texture(...)`) ohne Farbeingang; ein späterer Weg wäre eine umgefärbte Textur, das wäre aber kein Farbregler. Die Funktion wird auf 26.3 nicht angeboten.
- **48 Menü-Unschärfe und GUI-Größe.** Solange die Funktion an ist, gelten ihre Werte statt der Optionen des Spiels; die Optionen selbst (und `options.txt`) behalten den Wert des Spielers, abgeschaltet gilt wieder er. Modern liest das Spiel beide Werte über die belegten Stellen; ändert sich der Wert der Mod, wird die GUI am Ende des Ticks einmal neu skaliert (eine Änderung der Spieloption skaliert das Spiel selbst). 1.8.9 hat keine Menü-Unschärfe: die Mod lässt hinter Bildschirmen in einer Welt den Unschärfe-Shader des Spiels (`shaders/post/blur.json`, Radius doppelt so groß wie `blur`, bei 0 keiner) über das Bild laufen, bevor der dunkle Verlauf kommt; anders als modern ist dabei das HUD mit unscharf. Die GUI-Größe greift auf 1.8.9 bei jedem neuen `Window`; ein offener Bildschirm wird bei einer Änderung des Mod-Werts einmal neu aufgebaut.
- **Fremde Daten.** Die Mod liest keine Datei selbst. Ressourcenpakete können überschreiben und damit Eingang sein: modern die eigenen Post-Effekte und Shader im Namensraum `hengst` sowie `minecraft:core/screenquad` und `minecraft:post/blit`, 1.8.9 `shaders/post/blur.json` mit Programm `blur`. Gelesen und geprüft werden sie vom Lader des Spiels (`ShaderManager` bzw. `ShaderEffect`/`JsonGlProgram`); die Mod benutzt nichts davon als Pfad oder Format-String. Größe und Zahl begrenzt die Mod nicht selbst (sie liest nicht), sie lädt auf 1.8.9 höchstens einen Effekt je Ressourcen-Neuladen und versucht es nach einem Fehler erst nach dem nächsten Neuladen wieder. Ausnahme von 8.6: dieser eine Ladevorgang auf 1.8.9 liest beim ersten Gebrauch im Frame Dateien aus den Ressourcen.
- **Risiko Wiederherstellung.** Schlägt das Kompilieren eines modernen Post-Effekts fehl, ruft das Spiel einmal seine Ressourcenpaket-Wiederherstellung (`tryTriggerRecovery`) auf. Mit den eigenen Dateien der Mod soll das nicht passieren; geprüft ist es erst im Spiel.
- **Kosten.** Alle Hooks lesen zuerst `ENABLED` und `FeatureState`; Unit-Tests messen unter 2048 Byte für 20 000 Aufrufe aller Abfragen. Mit der Standardauswahl (alles aus) kostet M7 nur diese Abfragen. Eingeschaltet kostet die Bewegungsunschärfe drei Vollbild-Durchgänge (modern) bzw. zwei Vollbild-Zeichnungen (1.8.9) je Frame; dieser Aufwand ist nicht gemessen und gehört nicht zur Standardauswahl (8.8). Die Menü-Unschärfe auf 1.8.9 kostet zwei Durchgänge je Frame, nur solange ein Bildschirm offen ist.
- **Fairness (1.4, 2).** Alle drei ändern nur, wie der Client Bild und Menüs zeigt; keine zeigt etwas, das der Spieler sonst nicht sähe.

*Nicht geprüft (alles im Spiel):* jedes Mixin beim Laden; Kompilieren der Shader und Post-Effekte auf 1.21.11 und 26.3 (26.3 auch mit dem Vulkan-Backend); Aussehen der Unschärfe in Bewegung und ruhig; Zustand nach dem Abschalten (dauerhafte Ziele geschlossen, 1.8.9 Framebuffer gelöscht); Glanzfarbe an Gegenständen in Hand, Inventar und Rüstung; Menü-Unschärfe und GUI-Größe modern und 1.8.9; Verhalten mit Ressourcenpaketen, die die Dateien überschreiben; Kosten im Spiel.

## 8. Laufzeitregeln

1. **Keine Allokation pro Frame im HUD-Pfad.** Texte entstehen im Tick (20 Hz) und nur, wenn sich der Wert geändert hat; `render` zeichnet zwischengespeicherte Strings. Positionen werden in einen wiederverwendeten `MutableRect` geschrieben. JUnit-Tests messen die Allokation mit `com.sun.management.ThreadMXBean.getThreadAllocatedBytes` und verlangen im eingeschwungenen Zustand, im Frame- und im Tick-Pfad, genau 0 Byte. Sie sind mit `@Tag("interpreted")` markiert und laufen unter `-Xint` (Gradle-Task `interpretedTest`, startet nach `test`), weil unter dem JIT eine Deoptimierung als einmalige Allokation des Messthreads erscheint. Ein geänderter Wert darf einen String kosten; der Test eines Moduls prüft dafür eine Schranke, die einen zweiten String nicht zulässt.
2. **Aktive Module als Array.** `HudRenderer` hält `HudModule[]` der eingeschalteten, unterstützten Module, neu gebaut nur bei Konfigurationsänderung. Keine Iteratoren, keine Streams, keine Lambdas mit Capture im Frame-Pfad.
3. **Abgeschaltet kostet nichts.** Abgeschaltete Module stehen nicht im Array. Mixins, die nicht entfernt werden können, prüfen als Erstes ein `static boolean` und kehren zurück; Mixins von Funktionen prüfen ab M1a `FeatureState.on(<nummer>)` (4.3).
4. **Mixins schmal.** `@Inject` an HEAD/RETURN oder `@WrapOperation`/`@ModifyExpressionValue` (MixinExtras ist im Fabric Loader seit 0.15.0 enthalten, https://github.com/FabricMC/fabric-loader/releases/tag/0.15.0; wir nutzen Loader 0.20.1 auf allen drei) statt `@Overwrite` und statt `@Redirect`. Kein Mixin, wo eine Fabric-API-Schnittstelle reicht. Jeder Mixin trägt `require = 1`, damit ein verschobenes Ziel beim Start auffällt statt still zu fehlen.
5. **Keine Reflection** außerhalb des Starts. Zugriffe auf private Felder über Accessor-Mixins.
6. **Kein Dateizugriff im Frame oder Tick.** Speichern gebündelt (Abschnitt 5). Einzige Ausnahme: Beim Wechsel der Spielsprache liest der Tick einmal die Sprachdatei aus dem Klassenpfad (`I18n.load`), höchstens einmal je Wechsel und nie im Frame-Pfad. Der Kern prüft die Sprache höchstens einmal je Sekunde und lädt nur, wenn sie sich geändert hat; jede mitgelieferte Datei wird höchstens einmal gelesen, das Ergebnis je Code gemerkt. Schlägt das Laden fehl, bleiben die alten Texte; nach drei Versuchen wird es bis zum nächsten Codewechsel aufgegeben (eine Logzeile).
7. **Keine eigenen Threads** in M0. Spätere Ausnahmen (Minimap-Kacheln, Screenshot-Vorschau) brauchen eine Begründung im Meilenstein-Plan.
8. **Kosten sichtbar.** Bei jedem Meilenstein wird im echten Spiel gemessen, was die Module pro gerendertem Frame kosten. Die Regel ist ein absolutes Budget. Ein abgeschaltetes Modul kostet nichts Messbares.

   *Bildzeitbudget (seit 05.12.2026, Entscheidung des Koordinators im Namen des Projektinhabers; Grundlage der Abnahme jedes Meilensteins ab M1b).* Mit der Standardauswahl (die Module, die beim ersten Start an sind: FPS, CPS, Keystrokes, Koordinaten) darf die Mod einem Frame auf dem Messrechner (unten) je Version höchstens **100 µs** hinzufügen, und der Frame-Pfad allokiert im eingeschwungenen Zustand 0 Byte (Regel 1). Gemessen mit dem Messmodus (Abschnitt 13) in derselben Messinstanz, abwechselnd ohne gezeichnete Module und mit der Standardauswahl: zusätzliche Zeit = Median der mittleren Frametime (Messdauer durch Frames) mit Standardauswahl minus derselbe Median ohne Module, je Fall mindestens drei gezählte Läufe, Einstellungen wie in Phase 6 (854 × 480, Sichtweite 12, VSync aus, keine Bildratenbegrenzung). Grund: Der Bildratenvergleich von M1a ergab auf 1.8.9 bei rund 950 FPS 6,0 % weniger Bilder, also etwa 64 µs je Frame; auf 1.21.11 und 26.3 lag der Unterschied im Rauschen (bis etwa 40 µs). Ein Prozentwert bestraft bei so hohen Bildraten einen festen kleinen Aufwand (64 µs sind bei 950 FPS 6 %, bei 144 FPS 0,9 %). 100 µs sind 2 % bei 200 FPS, also die frühere Regel bei einer üblichen Bildrate, liegen deutlich über der Auflösung der Methode und lassen dem höchsten gemessenen Wert (1.8.9) Abstand. Die Budgets der Messgröße im Spieltest unten (vier M0-Module 50 µs, Grenzkosten je Textmodul 10 µs) bleiben als schnelle Prüfung je Build; ein Modul, das Gegenstände oder Symbole zeichnet, darf höchstens 30 µs Grenzkosten haben.

   *Gemessene Größe (seit M1a).* Die Messung je Modul im Spieltest erfasst die Zeit, die der Kern je Frame im Modul verbringt (Größe, Platzierung, Transformation und Zeichnen): auf 1.21.11 und 26.3 bis zur Abgabe der Zeichenaufträge, weil das Spiel später gesammelt zeichnet (Abgabezeit), auf 1.8.9 einschließlich der Aufrufe der festen Pipeline, weil dort sofort gezeichnet wird. Die beiden Werte sind nicht dieselbe Größe und werden nicht gegeneinander verglichen. Beide sind nicht der Bildratenvergleich der M0-Abschlussprüfung (26.3 etwa 26, 1.8.9 etwa 34 Mikrosekunden), der die Kosten des späteren Zeichnens mitzählt und je Meilenstein einmal wiederholt wird.

   *Budgets der gemessenen Größe (je Version).* Die vier M0-Module zusammen höchstens 50 µs, beurteilt am Median der Läufe-Mediane aus mindestens drei Läufen; jeder Lauf wird aufgeführt (Regel des Koordinators vom 22.11.2026, vorbehaltlich Bestätigung durch den Projektinhaber). Jedes Textmodul ab M1a höchstens 10 µs Grenzkosten (Median). Alle elf Module von M0 und M1a zusammen höchstens 120 µs (Median). Seit M1b: Module mit Gegenständen oder Symbolen (Rüstung, Trankeffekte) höchstens 30 µs Grenzkosten, das Resourcepack-Modul 10 µs; alle vierzehn Module zusammen weiter höchstens 120 µs (Median). Eine vorübergehende Anhebung auf 190 µs im Spieltest stützte sich auf eine einzige Messung unter Fremdlast (178 µs auf 1.21.11) und ist zurückgenommen; ohne Last liegen alle drei Versionen bei 51 bis 68 µs.

   *Messwerte M1b (Spieltest, 06.12.2026, Agent-Desktop, ein Lauf je Version, Rechner ohne anderes Spiel und ohne anderen Build).* Mediane in µs: vier M0-Module 13,8 (1.8.9) / 21,3 (1.21.11) / 21,9 (26.3); alle vierzehn 51,6 / 68,1 / 64,8; Grenzkosten Rüstung 8,0 / 11,9 / 9,8, Trankeffekte 11,6 / 16,8 / 14,8, Resourcepack 3,6 / 4,0 / 3,8. Alle im Budget. Ein einzelner Lauf je Version; die strenge Beurteilung über mindestens drei Läufe und das Bildzeitbudget mit dem Messmodus stehen noch aus (Fensterblock W1). Ein früherer Lauf auf 1.21.11 unter Last ergab 32,6 / 178,0 µs und Grenzkosten 16,0 / 28,3 / 8,1 µs; er zählt nicht. Die M2-Funktionen haben keine eigene Kostenmessung im Spieltest (7.5); beim ersten Start sind sie aus und fügen der Standardauswahl nichts hinzu.

   *Grenzkosten.* Gemessen wird die eigene Zeit des Moduls in Frames, in denen die vier M0-Module eingeschaltet sind; es zeichnet nach ihnen. Das ist keine Differenz zweier Mediane (die steht als Gegenprobe im Log und ist unter Last verrauscht). Nicht erfasst werden: der Anteil des Moduls am späteren gesammelten Zeichnen auf den modernen Versionen, die Kosten der Größenabfrage übersprungener Module, und der Aufwand des Hooks außerhalb der Module (Hookzeit minus Summe der Modulzeiten; auf dem untätigen Rechner 0,9 bis 2,4 µs, unter Last bis 6,2 µs). Gegenprobe ohne den Zeitgeber je Modul: gepaarte, abwechselnde Fenster (siehe Methode).

   *Korrektur der Definition (22.11.2026, Regel des Koordinators, vorbehaltlich Bestätigung durch den Projektinhaber).* Der Plan für M1a definierte das Modulbudget zuerst als Kosten „jedes Textmodul allein“, höchstens 10 µs. Dieses Budget wurde fast überall verfehlt: in jedem gültigen Lauf auf jeder Version lag mindestens ein Modul allein darüber, in neun von dreizehn Läufen alle fünf gezeichneten (gültige Werte 7,5 bis 31,7 µs). Die Zeitmessung je Zeichenaufruf (acht Läufe, nur auf 1.21.11 und 26.3) zeigt warum: der erste Textaufruf eines Frames im Spiel selbst (vanilla) kostet im Median 7,9 bis 22,0 µs, jeder weitere 0,3 bis 3,8 µs. Diesen Betrag trägt das Modul, das im Frame zuerst Text zeichnet, nicht das einzelne Modul. Werte unter wenigen Mikrosekunden liegen nahe an der Auflösung des Zeitgebers (100 ns) und sind nur auf etwa 3 bis 30 Prozent genau. Für 1.8.9 ist dieselbe Erklärung angenommen, nicht gemessen. Deshalb gilt das Budget seitdem für die Grenzkosten; die Kosten „allein“ werden weiter gemessen und berichtet, sie sind kein Budget.

   *Methode.* Testhaken `HudRenderer.setRenderTimes` (in der ausgelieferten Mod nie gesetzt), Zeit mit `System.nanoTime()` vor der Größenabfrage und nach dem Zurücksetzen der Transformation; übersprungene Module (Größe 0) zählen 0. Je Fall 500 Frames Einschwingen, dann 2000 gemessene Frames; Median, 95. Perzentil und Maximum je Modul und für die Summe je Frame. Auflösung des Zeitgebers auf dem Messrechner 100 ns; ein leeres Paar von `nanoTime`-Aufrufen kostet im Median 0, im 95. Perzentil 100 bis 400 ns (nicht abgezogen). Die Bildratenbegrenzung des Spiels (Vsync, 120 Bilder pro Sekunde) bleibt; die Untätigkeitsbegrenzung der modernen Versionen („afk“: 30, später 10 Bilder pro Sekunde ohne Eingabe) wird für die Messung abgeschaltet und danach zurückgestellt, sonst misst der Test ein untätiges Spiel. Die beiden Diagnoseläufe (26.3 Lauf 5, 1.8.9 Lauf 4) liefen zusätzlich mit `-XX:+PrintCompilation`. Der Spieltest schlägt fehl, wenn alle elf (seit M1b alle vierzehn) über 120 µs, ein Grenzkostenwert über dem Doppelten seines Budgets (Textmodul 20 µs, Gegenstände und Symbole 60 µs) oder die vier M0-Module über 100 µs liegen; die strenge Beurteilung gegen 50 und 10 µs steht als Warn- und Urteilszeile im Log und trifft der Mensch über die Läufe. Seit der Wiederholung (Gesamtprüfung von M1a) prüft der Test nach jedem Fall, dass der Spieler lebt (sonst schlägt der Lauf fehl), und misst als Gegenprobe der Grenzkosten gepaarte Fenster: Zeitgeber je Modul aus, abwechselnd A (vier M0-Module) und B (A plus ein Modul), 24 Paare, je Fenster 60 Frames Einschwingen und 120 gemessene, Median der Hookzeit je Fenster, Median der 24 Differenzen B minus A; gemessen für das billigste und das teuerste gezeichnete Modul des Laufs.

   *Messwerte vom 22.11.2026, untätiger Rechner.* Messrechner: Desktop-PC mit AMD Ryzen 9 5900X (12 Kerne, 24 Threads), 32 GB RAM, NVIDIA GeForce RTX 4070 SUPER, Windows 11 Pro; alle Spieltests laufen auf Java 25. Kein anderer Build und kein anderes Spiel liefen; im Hintergrund nur die Dateisynchronisation (etwa 5 bis 10 % der Maschine) und ein liegengebliebener Suchprozess (etwa 4 %, ein Kern). Die Bildrate lag in jedem Fenster an der Begrenzung (118 bis 120). Je Version mindestens fünf Läufe, nacheinander, mit Pausen dazwischen. Mediane in µs, in Klammern das 95. Perzentil; Grenzkosten und „allein“ in der Reihenfolge Richtung / Uhr / Speicher / Geschwindigkeit / Stoppuhr (Ping und Server-Adresse zeichnen im Einzelspieler nichts und zählen 0); „Paar“ ist die Gegenprobe (Median der gepaarten Differenzen, in Klammern die eigene Zeit desselben Moduls nach dem Zeitgeber). Es sind Messungen eines Rechners.

   | Version | Lauf | vier M0 (p95) | alle elf (p95) | alle aus (Hook) | Grenzkosten | allein (Information) | Paar |
   |---|---|---|---|---|---|---|---|
   | 1.8.9 | 1 | 18,9 (27,0) | 69,5 (115,5) langsam | 0,9 | 1,7 / 1,7 / 3,5 / 2,0 / 1,9 | 5,6 / 6,4 / 8,7 / 6,8 / 6,6 | Richtung 3,7 (1,7), Speicher 6,0 (3,5), langsam |
   | 1.8.9 | 2 | 19,3 (28,2) | 30,0 (36,4) | 1,3 | 1,7 / 1,6 / 3,4 / 1,8 / 1,8 | 5,9 / 6,0 / 7,9 / 5,1 / 6,6 | Uhr 1,6 (1,6), Speicher 3,8 (3,4) |
   | 1.8.9 | 3 | 18,2 (24,0) | 30,2 (38,5) | 1,0 | 1,6 / 1,7 / 3,5 / 2,0 / 1,9 | 5,5 / 5,4 / 8,5 / 5,8 / 5,3 | Richtung 1,35 (1,6), Speicher 3,6 (3,5) |
   | 1.8.9 | 4 | 19,0 (25,5) | 31,1 (42,3) | 1,0 | 1,7 / 1,6 / 3,5 / 2,0 / 1,9 | 5,3 / 5,6 / 7,9 / 6,4 / 6,3 | Uhr 1,55 (1,6), Speicher 3,8 (3,5) |
   | 1.8.9 | 5 | 43,6 (66,6) langsam | 65,0 (89,7) langsam | 0,8 | 4,3 / 4,1 / 6,0 / 4,8 / 4,5 | 11,1 / 10,1 / 12,7 / 11,2 / 10,1 | Uhr 4,2 (4,1), Speicher 6,45 (6,0) |
   | 1.8.9 | 6 | 44,5 (57,9) langsam | 61,8 (90,8) langsam | 0,5 | 4,0 / 4,0 / 5,8 / 4,1 / 4,1 | 11,6 / 10,0 / 12,4 / 10,4 / 10,5 | Richtung 3,9 (4,0), Speicher 5,6 (5,8) |
   | 26.3 | 1 | 24,7 (33,1) | 34,0 (44,4) | 0,6 | 2,1 / 2,3 / 3,6 / 2,4 / 2,0 | 9,7 / 8,7 / 9,1 / 9,0 / 8,4 | Stoppuhr 2,05 (2,0), Speicher 3,6 (3,6) |
   | 26.3 | 2 | 24,4 (32,7) | 36,4 (45,2) | 0,7 | 2,1 / 2,4 / 3,7 / 2,6 / 2,4 | 10,5 / 8,6 / 11,0 / 8,5 / 8,4 | Richtung 2,2 (2,1), Speicher 3,9 (3,7) |
   | 26.3 | 3 | 22,5 (29,3) | 36,1 (45,6) | 0,5 | 2,2 / 2,1 / 3,4 / 2,2 / 1,9 | 9,5 / 8,8 / 10,9 / 9,3 / 7,9 | Stoppuhr 2,1 (1,9), Speicher 4,0 (3,4) |
   | 26.3 | 4 | 25,0 (35,6) | 36,3 (46,7) | 0,6 | 2,4 / 2,3 / 3,5 / 2,4 / 2,2 | 8,8 / 8,3 / 8,7 / 9,0 / 7,2 | Stoppuhr 2,9 (2,2), Speicher 3,7 (3,5) |
   | 26.3 | 5 | 25,9 (35,4) | 34,5 (44,4) | 0,8 | 2,0 / 2,4 / 3,6 / 2,5 / 2,2 | 8,7 / 6,9 / 10,7 / 8,1 / 9,4 | Richtung 2,2 (2,0), Speicher 3,1 (3,6) |
   | 26.3 | 6 | 22,0 (32,1) | 35,2 (48,3) | 0,6 | 2,2 / 2,3 / 3,7 / 2,4 / 2,2 | 6,5 / 6,7 / 7,6 / 6,5 / 6,1 | Richtung 1,35 (2,2), Speicher 4,1 (3,7) |
   | 1.21.11 | 1 | 23,6 (32,7) | 38,4 (51,3) | 0,8 | 2,2 / 2,5 / 2,9 / 2,3 / 2,2 | 10,1 / 10,7 / 9,3 / 7,0 / 9,1 | Richtung 2,3 (2,2), Speicher 2,9 (2,9) |
   | 1.21.11 | 2 | 26,2 (38,2) | unter Last | unter Last | 2,4 / 2,4 / 3,4 / 2,8 / 2,5 | 10,3 / 9,7 / 12,4 / 10,0 / 9,5 | unter Last |
   | 1.21.11 | 6 | 19,5 (28,1) | 39,0 (48,1) | 0,8 | 2,3 / 2,4 / 3,1 / 2,4 / 2,2 | 5,4 / 8,4 / 13,3 / 11,6 / 8,9 | Stoppuhr 2,4 (2,2), Speicher 4,1 (3,1) |
   | 1.21.11 | 7 | 26,8 (34,8) | 38,2 (46,6) | 0,7 | 2,1 / 2,3 / 3,4 / 2,3 / 2,2 | 11,0 / 8,3 / 12,1 / 10,4 / 9,4 | Richtung 2,4 (2,1), Speicher 3,3 (3,4) |
   | 1.21.11 | 8 | 21,9 (30,2) | 30,7 (40,7) | 0,3 | 2,1 / 2,3 / 3,3 / 2,5 / 2,3 | 5,9 / 5,9 / 6,4 / 6,1 / 5,6 | Richtung 1,9 (2,1), Speicher 3,3 (3,3) |

   Hookzeit minus Summe der Module: 1.8.9 0,9 bis 1,8 µs, 26.3 0,9 bis 2,4 µs, 1.21.11 0,8 bis 2,5 µs. „Langsam“: auf 1.8.9 lief der Rechner in drei von sechs Läufen in einem Zustand, in dem die Fälle mit Modulen etwa 1,5- bis 2,6-mal so lange dauerten (der leere Hook „alle aus“ nicht), bei unveränderten 120 Bildern pro Sekunde und ohne sichtbaren anderen Prozess (Lauf 1 ab dem Fall „alle elf“, Läufe 5 und 6 durchgehend); die Ursache ist nicht geklärt (7.3). Diese Werte zählen mit. Auf 26.3 überschnitt sich in Lauf 3 eine kurze Dateisuche des Prüfers mit den ersten Fällen; die Werte fallen nicht auf und zählen mit.

   *Läufe auf 1.21.11.* Am ersten Messtag wurde der Rechner ab 20:46 anderweitig genutzt (ein Spiel des Inhabers): ab dem Fall „alle elf“ von Lauf 2 lief alles unter Last; Lauf 3 (vier M0 42,5 µs) ist deshalb nicht aufgeführt, Lauf 4 ist ungültig (fehlgeschlagene Prüfung der Tastenverteilung, siehe unten), Lauf 5 wurde abgebrochen. Die Läufe 6 bis 8 liefen am 23.11.2026 auf demselben, wieder untätigen Rechner. Damit liegen fünf untätige Läufe für die vier M0-Module und die Grenzkosten vor und vier für „alle elf“. Die Läufe 1.21.11 Nr. 6 bis 8, 26.3 Nr. 6 und 1.8.9 Nr. 6 liefen mit der geänderten Allokationsprüfung (unten).

   *Beurteilung (Regeln des Koordinators, vorbehaltlich Bestätigung durch den Projektinhaber).* Vier M0-Module, Median der Läufe-Mediane: 1.8.9 19,2 µs (sechs Läufe, Spanne 18,2 bis 44,5; kein Lauf über 50; das 95. Perzentil liegt in zwei Läufen darüber, 66,6 und 57,9, beide im langsamen Zustand), im Budget; 26.3 24,6 µs (sechs Läufe, 22,0 bis 25,9; kein Lauf über 50; 95. Perzentil höchstens 35,6), im Budget; 1.21.11 23,6 µs (fünf Läufe, 19,5 bis 26,8; kein Lauf über 50; 95. Perzentil höchstens 38,2), im Budget. Alle elf: 1.8.9 46,5 µs (30,0 bis 69,5; die drei hohen Werte im langsamen Zustand), 26.3 35,7 (34,0 bis 36,4), 1.21.11 38,3 (30,7 bis 39,0): im Budget von 120 µs. Grenzkosten je neuem Modul: 1.8.9 1,6 bis 6,0, 26.3 1,9 bis 3,7, 1.21.11 2,1 bis 3,4 µs: im Budget von 10 µs. Die Gegenprobe mit gepaarten Fenstern stimmt auf dem untätigen Rechner im Allgemeinen auf unter 1 µs mit dem Zeitgeber je Modul überein (größte Abweichung 1,0 µs: 1.21.11 Lauf 6 Speicher 4,1 gegen 3,1; im langsamen Zustand beide entsprechend höher); maßgeblich bleibt der Zeitgeber, weil er weniger rauscht und genau das Modul misst.

   *Frühere Zahlen unter Last.* Die vorläufigen Zahlen vom selben Tag (Rechner unter Last durch Builds anderer Agenten, Bildrate je Fenster 20 bis 120) stehen mit allen Läufen in der vorigen Fassung dieses Abschnitts (Commit 60ad758); dort lag der Median der vier M0-Module auf 1.8.9 bei 52,7 µs, auf 26.3 bei 27,9 und auf 1.21.11 bei 33,7. Sie sind durch die Werte oben ersetzt.

   *Offene Beobachtungen zur Allokation.* Der Frame-Aufruf des Kerns mit allen elf Modulen allokiert in jedem gültigen Lauf auf allen drei Versionen 0 Byte (300 Frames; auf den modernen Versionen allokieren die Zeichenaufrufe des Spiels selbst etwa 37 KB je Frame). Der Spieltest prüft das: ein Frame, in dem kein Modul einen neuen Text zeigt, muss 0 Byte haben.
   - 1192 Byte in der Tastenverteilung: weiter ungeklärt. Bei der Wiederholung auf 1.8.9 in keinem von fünf Läufen, auf 26.3 in einem von fünf (Aufruf 231 im ersten Fenster, 48 µs, Laufzeit der JVM 67,0 s), auf 1.21.11 zweimal (Aufruf 232 im ersten Fenster, 71,8 s; und Aufruf 60 im ZWEITEN Fenster, 93 µs, 79,8 s, womit die exakte Prüfung „zweites Fenster 0 Byte“ fehlschlug). Immer genau ein Aufruf, ohne Speicherbereinigung und ohne Fokuswechsel. Die Fundstellen liegen bei etwa derselben Laufzeit der JVM (67 bis 80 s) und fallen in das Fenster, das gerade offen ist: es ist ein einmaliges Ereignis je Spielstart, keine Allokation im eingeschwungenen Zustand, aber die exakte Prüfung ist damit nicht stabil. Vermutung, nicht belegt: der JIT stellt beim Verwerfen übersetzten Codes Objekte, die er wegoptimiert hatte, auf dem Heap wieder her. Der gemessene Aufruf enthält die Tastenabfragen des Spiels; der Beleg „0 Byte im Interpreter“ deckt nur den Kern. Regel des Koordinators vom 23.11.2026: das geprüfte zweite Fenster beginnt frühestens 90 s nach dem Start der JVM (der Test wartet bei Bedarf und schreibt die Wartezeit ins Log); darin bleibt die Prüfung exakt 0 Byte. In den fünf Läufen mit dieser Regel (1.21.11 Nr. 6 bis 8, 26.3 Nr. 6, 1.8.9 Nr. 6; Wartezeit 8 bis 23 s) trat die Allokation in keinem Fenster auf; deren Fenster decken die Laufzeit von 66 bis 90 s aber nicht ab (dort wartet der Test), sie sagen über das einmalige Ereignis also nichts. Tritt sie nach 90 s auf, ist das ein Befund.
   - 896 Byte auf 1.8.9 (frühere Läufe unter Last, zweite zählende Zeichenrunde des Tests): seit 100 Vorlauf-Frames nicht mehr gesehen, auch in den fünf untätigen Läufen nicht.

   *Bildratenvergleich (Gegenprobe).* Ein Prozentwert beim FPS-Vergleich (gleiche Welt, gleiche Position, 30 s Mittel) hängt von der absoluten Bildrate ab und taugt nur als Gegenprobe. Messung der Abschlussprüfung von M0 (ohne Bildratenbegrenzung, vier Module an): auf 26.3 etwa 26 Mikrosekunden pro Frame (minus 4,1 %), auf 1.8.9 etwa 34 (minus 7,2 %); auf 1.21.11 nicht auflösbar, weil das Rauschen zwischen den Läufen (bis 8 %) größer war als der Unterschied (höchstens etwa 40 Mikrosekunden). Bei allen Modulen aus ließ sich auf keiner Version ein Kostenunterschied auflösen. Die frühere Regel (höchstens 2 % Bildratenverlust) wurde bei unbegrenzter Bildrate auf 26.3 und 1.8.9 überschritten und deshalb am 21.11.2026 durch den absoluten Wert ersetzt, per Entscheidung des Stellvertreters des Projektinhabers, vorbehaltlich dessen Bestätigung. Seit 05.12.2026 gilt dafür das Bildzeitbudget von 100 µs (oben).

   *Nicht umgesetzt: GL-Zustand auf 1.8.9 nur bei einem Wechsel zwischen Füllen und Text setzen* (M1a-Plan, Task 17). Bedingung (Plan, Task 17, mit der Regel des Koordinators, gemessen auf dem untätigen Rechner auf 1.8.9): Median der vier M0-Module über 50 µs, oder eines neuen Moduls über 10 µs, oder aller elf über 120 µs. Keine davon erfüllt: vier M0-Module 19,2 µs (sechs Läufe, kein Lauf darüber, das 95. Perzentil in zwei Läufen darüber), neue Module (Grenzkosten) höchstens 6,0 µs, alle elf 46,5 µs (höchstens 69,5). Auch die Kosten eines neuen Moduls allein liegen im Median der Läufe unter 10 µs (höchstens 8,6 µs, Speicher); einzelne Läufe im langsamen Zustand erreichen dort 10,0 bis 12,7 µs. Die Optimierung bleibt im Rückstand (7.3).

## 9. Server-Sperren

### 9.1 Betroffene Features
24 Freelook, 45 Minimap, 44 Waypoints, 13 Reichweite, 36 Hitboxen. Seit M4 (Entscheidung im Plan: Funktionen, die große Server öffentlich verbieten, sind generell sperrbar) außerdem 12 Combo, 22 Cooldowns, 27 Trefferfarbe, 30 Alte Animationen und 41 Toggle Sprint/Schleichen. Seit M6 außerdem 46 Auto-Text (sendet von sich aus). Weitere kommen nur per Entscheidung des Menschen dazu. Die Liste steht im Code in `restrict/Lockable`; eine ID außerhalb dieser Liste wird in der Sperrliste ignoriert.

Unabhängig von der Sperrliste (seit der Abschlussprüfung von M1a): Verlangt der Server reduzierte Debug-Informationen (Spielregel `reducedDebugInfo`, ab 1.21.11 `reduced_debug_info`) oder ist die gleichnamige Client-Option gesetzt, verbirgt der F3-Bildschirm des Spiels die absolute Position und die Blickrichtung (eine Position relativ zum Chunk bleibt). Solange das gilt, zeigen 6 Koordinaten (ganz verborgen, auch keine relative Position), 7 Richtung und 15 Geschwindigkeit (aus der Position abgeleitet) nichts, wie außerhalb einer Welt. Abgefragt über `GameView.reducedDebugInfo()` (1.21.11 und 26.3 `Minecraft.showOnlyReducedInfo()`, 1.8.9 wie `DebugHud`: Spieler-Flag oder Option). Die übrigen Module zeigen nichts, was das Spiel unter dieser Regel zurückhält: FPS, Speicher (bleibt auch im reduzierten F3 sichtbar), Uhr, CPS, Tasten, Stoppuhr, Ping (Spielerliste) und Server-Adresse (eigene Verbindung) gehören nicht zu den verborgenen Angaben.

### 9.2 Mechanismus
- Datei `mod/common/src/main/resources/hengst/server-restrictions.json`, mitgeliefert und per PR erweiterbar:
  ```json
  { "schema": 1,
    "servers": [
      { "hosts": ["example.net"], "deny": ["freelook", "minimap"],
        "source": "https://example.net/rules", "checked": "2026-11-20" } ] }
  ```
  `hosts` passt auf den Host und alle Subdomains (`example.net` sperrt `mc.example.net`, nicht `notexample.net`). Jeder Eintrag braucht `source` (öffentliche Regelseite des Servers) und `checked`. Ohne Quelle wird ein PR nicht gemergt.
- Normalisierung der Adresse: Kleinbuchstaben, Port weg, abschließender Punkt weg, IPv6 in Klammern unterstützt. IP-Adressen passen nur auf exakt gleiche IP-Einträge. Seit der Sicherheitsprüfung von M4 so nachsichtig wie die Parser der Spiele, damit jede Adresse, mit der das Spiel noch verbindet, ihre Sperre behält: alles nach dem Doppelpunkt des Hosts (leerer, führende Null, unlesbarer Port) bzw. nach der IPv6-Klammer wird ignoriert, und der Host läuft vor dem Vergleich durch `IDN.toASCII` wie in allen drei Versionen (Vollbreite, weiches Trennzeichen, ideografischer Punkt); Zeichen- und Längengrenzen gelten danach. 1.8.9 (`net.minecraft.network.ServerAddress.parse`, am Quelltext von Yarn build.604 gelesen): teilt an `:` (ein leerer letzter Teil fällt weg), nimmt bei unlesbarem Port 25565, ignoriert alles nach `]`, wandelt den Host erst beim Auflösen mit `IDN.toASCII`. 1.21.11 und 26.3: Guavas `HostAndPort` (lehnt kaputte Ports ab) und `IDN.toASCII` in `ServerAddress.getHost()`.
- Server-Transfer (1.21.11 und 26.3, seit der Sicherheitsprüfung von M4): `ClientCommonPacketListenerImpl.handleTransfer` ruft `ConnectScreen.startConnecting` mit dem Host aus dem Paket und demselben `ServerData` auf (per `javap` an beiden Spiel-Jars belegt), die eingetragene Adresse bleibt also stehen. Ein Mixin am Kopf von `startConnecting` merkt sich Eintrag und Host jeder Verbindung; `GameView.serverTarget()` liefert diesen Host, solange derselbe Eintrag gilt. Gesperrt ist, was für die eingetragene Adresse ODER den tatsächlich verbundenen Host gesperrt ist (Liste und eigene Sperren); eigene Sperren bleiben unter der eingetragenen Adresse gespeichert. 1.8.9 kennt keinen Transfer.
- Fail-closed: Scheitert auf einem Server die Entscheidung über den Zustand (`FeatureState.rewrite` wirft), gelten alle sperrbaren Funktionen als gesperrt, bis ein Durchgang wieder sauber entscheidet (spätestens beim Verlassen). Lange Hosts (bis 253 Zeichen) kürzt der Einstellungsbildschirm in der Mitte auf die Panelbreite, gespeichert bleibt der volle Host.
- Die mitgelieferte Sperre ist bindend: der Spieler kann sie nicht aufheben. Grund: die Liste setzt Serverregeln um, ein Aufheben-Knopf würde sie wertlos machen.
- Zusätzlich je Server ein eigener Aus-Schalter für jedes sperrbare Feature (nur strenger, nie lockerer), gespeichert in `settings.json` unter dem normalisierten Host.
- Einzelspieler und LAN: keine Sperren.
- Prüfung beim Serverbeitritt und beim Wechsel; gesperrte Features gehen sofort aus (Rendering, Tasten, HUD), Status sichtbar in der UI. Seit M1a erkennt der Kern den Serverwechsel im Tick: er vergleicht `GameView.serverAddress()` mit dem letzten Wert (Beitritt, Verlassen, Wechsel von einem Server zum anderen; der Einzelspieler ist "kein Server"), meldet ihn `FeatureGate.setServer(String)` und ruft denselben Konfigurationsdurchgang wie ein Schließen der Einstellungen (jede Funktion bekommt `onConfigChanged`, das HUD wird neu gebaut, `FeatureState` neu veröffentlicht). Die Sperrliste speist ab M4 die Schnittstelle `RestrictionPolicy` (4.3); bis dahin gilt `RestrictionPolicy.NONE`. Grenzen des Vergleichs: Die Adresse zählt so, wie sie eingetragen wurde, Groß- und Kleinschreibung unterschieden (die Normalisierung der Adresse aus diesem Abschnitt gehört in die Richtlinie), und ein Proxy-Netz, das hinter einer Adresse den Backend-Server wechselt, fällt nicht auf. Bis M3 bekam eine Funktion, die die Richtlinie abschaltet, obwohl sie eingeschaltet ist, keine eigene Benachrichtigung (7.3); seit M4 ruft der Kern nach jedem Konfigurationsdurchgang `Feature.onGateChanged(boolean)` für jede Funktion, deren Tor sich geändert hat.
- Gebaut in M4 (nicht im Spiel gelaufen): `HostNames` normalisiert und vergleicht, `ServerRestrictions` liest die mitgelieferte Liste, `OwnServerLocks` die eigenen Sperren, `HengstCore` verbindet beide im Zustandstor. Grenzen gegen kaputte oder übergroße Dateien: höchstens 64 KiB, 256 Server, 16 Hosts und 32 IDs je Eintrag, Quelle höchstens 300 druckbare ASCII-Zeichen und `https://`, IDs höchstens 64 Zeichen, Adressen höchstens 253 Zeichen in Labels zu höchstens 63 Zeichen aus `a-z 0-9 - _`, höchstens 8 Warnungen je Datei. Ein Eintrag ohne gültige ID entfällt; eine kaputte Datei heißt "keine Sperren" plus Warnung. Keine Eingabe wird als Pfad, Befehl oder Formatzeichenfolge verwendet. Die Liste kann nur sperren, nie einschalten oder Optionen ändern.
- Die Liste (recherchiert am 06.12.2026, nur ausdrückliche Verbote auf öffentlichen Regelseiten):

  | Server | Hosts | gesperrt | Quelle |
  |---|---|---|---|
  | Hypixel | `hypixel.net` | 13, 24, 45 | https://support.hypixel.net/hc/en-us/articles/6472550754962 ("player distance/range", "change the player's perspective", Minimap) |
  | MCC Island | `mccisland.net` | 24 | https://support.mccisland.net/Approved-Minecraft-Mods-ce2abc6a9c47488ca9a8c5cb4fd9fcfd ("perspective mods"; Reichweitenanzeigen erlaubt) |

  Geprüft, ohne Eintrag: Wynncraft (verbietet Freecam, erlaubt Minimaps ohne Wesen-Radar), ManaCube (Minimap nur ohne Spieler; erlaubt Reichweite, Zoom, Toggle Sprint, 1.7-Animationen), PikaNetwork (erlaubt Freelook, verbietet Freecam und Minimaps mit Wesen), PvP Legacy (verbietet Minimaps, die Spieler zeigen). Diese bedingten Minimap-Verbote werden wichtig, sobald 45 gebaut ist (M8). Nicht lesbar oder ohne Regelseite: Minemen (Anmeldung), CubeCraft, BlocksMC, Complex, Lunar Network; Hive hat keinen Java-Server. Offen für den Inhaber: Hypixel verbietet "auto-sprint"; 41 sperrt die Liste nicht, weil Toggle Sprint dort üblich geduldet wird, die Option `always_sprint` heißt im HUD aber "Auto sprint".

### 9.3 Testbarkeit
`ServerRestrictions` liegt in `common` und wird mit JUnit getestet (Host-Normalisierung, Subdomain-Treffer, Nicht-Treffer, IP, Port, kaputte Datei, unbekannte Feature-IDs werden ignoriert und geloggt).

### 9.4 Später möglich
Ein Server könnte über einen Plugin-Kanal selbst Features abschalten. Nicht in dieser Spezifikation; eigene Entscheidung, weil es Netzwerkcode in die Mod bringt.

## 10. Lizenz und Recht

- GPL-3.0-or-later wie das Repo; `fabric.mod.json` trägt `"license": "GPL-3.0-or-later"`.
- Abhängigkeiten zur Laufzeit: Fabric API (Apache-2.0), Legacy Fabric API (Apache-2.0, ungeprüft am Lizenztext des aktuellen Stands). Beide werden nicht in unsere Jar gebündelt, sondern vom Launcher als eigene Mod installiert.
- Keine Mojang-Assets in der Mod (keine kopierten Texturen, Schriften, Sounds). Eigene Icons als eigene PNGs.
- Hinweis "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft." in `fabric.mod.json` (`description`) und im Einstellungsbildschirm.
- Kein "Minecraft" im Mod-Namen ("Hengst").
- Offene Clients (z. B. AxolotlClient, LGPL) dürfen als Ideenquelle dienen; Code-Übernahme nur mit Lizenzhinweis und nur, wenn die Lizenz mit GPL-3.0 verträglich ist. Geschlossene Clients: gar nichts.

## 11. Auslieferung durch den Launcher (später, kurz)

- CI baut `mod/` und hängt die drei Jars an ein GitHub-Release `mod-v<version>`.
- `data/companion-mod.json` im Repo nennt je Spielversion Jar-URL, SHA-512 und die nötige API (Fabric API bzw. Legacy Fabric API, über Modrinth aufgelöst, PLAN.md 4).
- Der Launcher legt die Jar beim Start einer Instanz mit eingeschalteter Option "Hengst-Mod" in `instances/<name>/mods/` (Hash-geprüft, PLAN.md 8) und entfernt sie, wenn die Option aus ist. Teil von Phase 7 laut PLAN.md 11.

## 12. Fahrplan

Jeder Meilenstein ist einzeln planbar und auslieferbar (alle drei Jars bauen, alle Tests grün, Prüfung im Spiel auf allen drei Versionen, wo das Feature existiert).

| Id | Titel | Features |
|---|---|---|
| M0 | Fundament | Build für 1.8.9, 1.21.11, 26.3; common-Kern, Konfiguration, Profile, HUD-Editor, Einstellungsbildschirm; 1 FPS, 2 CPS, 3 Keystrokes, 6 Koordinaten, 50 HUD-Editor. **Erledigt 2026-11-21**, über den Hengst-Launcher geprüft; der Bildratenvergleich von M0 ergab für die vier Module auf 26.3 etwa 26 und auf 1.8.9 etwa 34 Mikrosekunden pro Frame, auf 1.21.11 war der Unterschied nicht auflösbar (Messrauschen größer als der Unterschied); dieser Vergleich zählt die Kosten des späteren Zeichnens mit und ist nicht die Messgröße, die ab M1a je Modul gemessen wird. Diese Messgröße der vier M0-Module (Abgabe- bzw. Zeichenzeit, 8.8) liegt auf dem untätigen Rechner im Median der Läufe bei 19,2 µs (1.8.9), 24,6 µs (26.3) und 23,6 µs (1.21.11), also im Budget von 50 µs (Regel des Koordinators, vorbehaltlich Bestätigung durch den Projektinhaber) |
| M1a | Info-HUD, Grundlagen | Zustandstor für Features, Tastenbelegungen für Features, typisierte Optionszugriffe, vorwärtskompatible Konfiguration, Gruppenüberschriften in der Einstellungsliste, Messung der Frame-Kosten je Modul; 7 Richtung, 8 Ping, 9 Uhr, 10 Serveradresse, 11 Speicher, 15 Geschwindigkeit, 21 Stoppuhr. **Erledigt 2026-11-23, mit offenen Punkten**: Spieltests beider Phasen auf allen drei Versionen grün auf Commit 09348d9 (26.3 49 + 5 Prüfungen, 1.21.11 49 + 5, 1.8.9 54 + 5; reine Funktionsläufe, der Rechner war nicht untätig, ihre Kostenwerte zählen nicht; enthalten den Schritt zu reduzierten Debug-Informationen und auf 26.3 erstmals die geänderte Auslesung des Steuerungsbildschirms), ausgelieferte Jars über den Hengst-Launcher geprüft (auf 1.21.11 und 26.3 zusätzlich der Spieltest im vom Launcher gestarteten Spiel), Kosten auf dem untätigen Rechner im Budget (8.8, Regeln des Koordinators vorbehaltlich Bestätigung). Offen bzw. nicht geprüft: der Fehlerpfad der abgesicherten Registrierung der Hooks beim Start (nur Einheitstests, kein Start mit defekter API-Jar) und die Freigabe des Weltverweises durch die abgeschaltete Geschwindigkeit (nur Einheitstest); die Server-Adresse auf Realms (zeigt dort womöglich die rohe Host-Adresse; das Modul ist anfangs aus, die Adresse wird nie protokolliert oder gespeichert); der 1.8.9-Spieltest nie gegen die ausgelieferte Jar (dort nicht geübt: Stoppuhr belegen, starten, stoppen, zurücksetzen, Sprachwechsel, Gruppen und Bildlaufanzeige bei 320 x 240); auf 26.3 ohne Testjar das Zurückschreiben eines M0-Profils und das Zeichnen der sieben Module aus einem vorbelegten Profil; der Bildratenvergleich ohne Mod, mit vier M0-Modulen und mit allen elf (noch nicht gemessen); Mehrspieler (Ping und Server-Adresse mit Wert; braucht die Entscheidung des Inhabers zur Mojang-EULA für die Server-Software); Messung auf anderer Hardware; Ursache des langsamen Zustands auf 1.8.9 und der einmaligen 1192 Byte (7.3) |
| M1b | Info-HUD, Gegenstände | 4 Rüstungsstatus, 5 Trankeffekte, 16 Resourcepack-Anzeige, mit dem Zeichnen von Gegenständen und Symbolen. **Gebaut, Mod-Version 0.2.0 (06.12.2026, zusammen mit M2), nicht gemergt**: Spieltests auf 1.21.11 und 1.8.9 komplett grün, auf 26.3 grün bis zum Messlauf (braucht den sichtbaren Desktop), Kosten im Budget (8.8). Offen: Paket-Generation bei Sprachwechsel, Server-Ressourcenpaket, Bildzeitbudget mit dem Messmodus (W1); Einzelheiten 7.4 |
| M2 | Vanilla-HUD anpassen | 17, 18, 19, 20, 26, 38. **Gebaut, in Mod-Version 0.2.0 (06.12.2026), nicht gemergt**: Spieltests wie M1b. Offen: Ping-Zahl der Tabliste und alle Mehrspieler-Prüfungen (braucht einen Server), Fadenkreuz bei offenem Chat, eigene Kostenmessung der zeichnenden Funktionen; Einzelheiten 7.5 |
| M3 | Kampf und Bewegung | 12, 14, 22, 27, 30, 41. **Gebaut (06.12.2026), nicht im Spiel gelaufen, nicht gemergt, ohne eigenen Versionssprung**: Unit-Tests von Kern und Adaptern grün, Spieltest-Schritte auf allen drei Versionen geschrieben und kompiliert; 22 auf 1.8.9 nicht gebaut (keine Item-Cooldowns), 30 nur auf 1.8.9; Einzelheiten 7.6 |
| M4 | Server-Sperren und Kamera | Sperrmechanismus (Abschnitt 9) mit recherchierter Liste; 13, 23, 24, 36, 39. **Gebaut (06.12.2026), nicht im Spiel gelaufen, nicht gemergt, ohne eigenen Versionssprung**: Unit-Tests von Kern und Adaptern grün, Spieltest-Schritte (Einzelspieler) auf allen drei Versionen geschrieben und kompiliert, Sperren nur mit Unit-Tests geprüft; kein Plugin-Kanal (9.4); Einzelheiten 7.7 |
| M5 | Welt-Optik | 25, 29, 31, 32, 33, 34, 37, 49. **Gebaut (06.12.2026), nicht im Spiel gelaufen, nicht gemergt, ohne eigenen Versionssprung**: Unit-Tests von Kern und Adaptern grün, Spieltest-Schritte (Einzelspieler) auf allen drei Versionen geschrieben und kompiliert; 29 ohne Füllung; 49 auf 1.8.9 mit eigenen Linien (kein F3+G); Einzelheiten 7.8 |
| M6 | Chat und Namen | 35, 42, 46, 47 (mit Texteingabe-Widget und Suche in den Einstellungen). **Gebaut (06.12.2026), nicht im Spiel gelaufen, nicht gemergt, ohne eigenen Versionssprung**: Unit-Tests von Kern und Adaptern grün, Spieltest-Schritte (Einzelspieler) auf allen drei Versionen geschrieben und kompiliert, AutoGG nur mit Unit-Tests geprüft; Einzelheiten 7.9 |
| M7 | Render-Effekte | 28, 40, 48. **Gebaut (06.12.2026), nicht im Spiel gelaufen, nicht gemergt, ohne eigenen Versionssprung**: Unit-Tests von Kern und Adaptern grün, Spieltest-Schritte (Einzelspieler) auf allen drei Versionen geschrieben und kompiliert; 40 auf 26.3 nicht gebaut (Glanz ohne Farbeingang); Einzelheiten 7.10 |
| M8 | Karte und Bilder | 43, 44, 45 |

Reihenfolge nach Risiko und Nutzen: M1 bis M3 nutzen fast nur belegte Hooks und die M0-Infrastruktur; M4 bringt die Sperrlogik vor dem ersten sperrbaren Feature; M7 und M8 enthalten die Features mit eigenem Rendering, die auf 26.3 am meisten Unbekanntes haben.

## 13. Messmodus (Phase 6)

Zweck: vergleichbare Bildraten je Leistungsprofil (Plan `docs/superpowers/plans/2026-12-03-phase-6-fps.md`, Tasks 10 bis 12). Gesteuert vom Launcher über `hengst bench`; die Begleitmod misst, der Launcher wertet über mehrere Läufe aus.

**Einschalten.** Nur mit der Systemeigenschaft `-Dhengst.bench=<Pfad der Konfigurationsdatei>`. `BenchRun.ACTIVE` ist ein `static final`, beim Laden der Klasse aus der Eigenschaft gelesen. Ohne Eigenschaft legt der Adapter kein Steuerobjekt an, `HengstCore.attachBench` kehrt sofort zurück (keine Datei gelesen, nichts angelegt), und die Hooks prüfen je Frame und Tick nur ein Feld auf `null`; kein Mixin, keine Allokation (Test `inactive_without_property_allocates_nothing` unter `-Xint`: 0 Byte über 20 000 Frames mit HUD und 2 500 Ticks). Eine unbrauchbare Konfiguration wird mit genau einer Logzeile („Hengst bench: …“) abgelehnt; der Modus bleibt dann aus und das Spiel läuft normal weiter (der Launcher braucht dafür eine Zeitgrenze).

**Konfiguration** (JSON, UTF-8, höchstens 64 KB, geschrieben vom Launcher):

| Feld | Pflicht | Bedeutung |
|---|---|---|
| `schema` | nein | 1; eine höhere Zahl wird abgelehnt |
| `world` | ja | Ordnername der Welt, `[A-Za-z0-9_-]`, 1 bis 32 Zeichen |
| `seed` | ja | ganze Zahl, Seed beim Anlegen |
| `resultFile` | ja | relativer Pfad unterhalb des Ordners der Konfigurationsdatei (kein absoluter Pfad, kein `..`) |
| `warmupSeconds` | nein | 0 bis 600, Vorgabe 30 |
| `measureSeconds` | nein | 1 bis 600, Vorgabe 60 |
| `degreesPerSecond` | nein | −360 bis 360, Vorgabe 6 (eine Umdrehung je Minute) |
| `pitch` | nein | −90 bis 90, Vorgabe 0 |
| `firstRun` | nein | Vorgabe false; wird nur ins Ergebnis kopiert (der erste Lauf, der die Welt anlegt, zählt beim Launcher nicht) |
| `hud` | nein | `"off"` (Vorgabe), `"default"` oder `"all"`; der gezeichnete HUD-Fall (unten). Jeder andere Wert und jeder andere Typ: Konfiguration abgelehnt (seit Phase 7) |
| `focusWaitSeconds` | nein | 0 bis 1800, Vorgabe 300; so lange wartet der Lauf in der Welt auf den Fensterfokus, bevor er mit `unfocused` endet (seit Phase 7) |

Ein vorhandenes Feld mit falschem Typ wird abgelehnt, nicht durch die Vorgabe ersetzt.

**Ablauf** (`BenchRun`, im Client-Tick): Titelbildschirm abwarten, Welt öffnen oder anlegen (Standard-Weltgenerator, Seed aus der Konfiguration, Kreativ, Befehle erlaubt), nach dem Betreten die Befehle der Version (friedlich, Mittag, klares Wetter, Tages- und Wetterzyklus aus, kein Mob-Spawning; Liste je Version im Adapter), dann je Tick die Blickrichtung auf `degreesPerSecond / 20 × Tick` setzen (Gierwinkel ab 0, fortlaufend und nicht auf 0 bis 360 zurückgesetzt, weil das Spiel die Kamera zwischen zwei Ticks interpoliert und ein Sprung von 359,7 auf 0 sie für einen Frame zurückdrehen würde; Nickwinkel fest), nach `warmupSeconds` die Frametimes für `measureSeconds` aufzeichnen, Ergebnis schreiben (atomar: temporäre Datei, dann Verschieben), Spiel über den Beenden-Weg des Spiels schließen. Ist beim ersten Tick schon eine Welt offen, wird sie benutzt (so laufen die Spieltests). Titelbildschirm und Weltladen haben zusammen höchstens 600 s.

*Fokus vor dem Einschwingen (seit Phase 7).* Das Einschwingen zählt nur, solange das Fenster laut Spiel den Fokus hat (Fokus je Version unten): es beginnt mit dem ersten Tick in der Welt, in dem der Fokus da ist, und beginnt beim nächsten Fokus von vorn, wenn der Fokus vor dem Messbeginn verloren geht (eine Logzeile „waiting for the window focus“ je Verlust). Ist das Fenster `focusWaitSeconds` lang ohne Unterbrechung ohne Fokus, endet der Lauf sofort mit `unfocused` (keine Frames, `measureStartMillis` und `measureEndMillis` 0); ein Fokus dazwischen startet die Frist neu. Ein Fokusverlust während der Messung beendet den Lauf nicht, er senkt `focusShare` und macht ihn über `unfocused` ungültig (wie bisher). Auf 1.8.9 greift das nur so weit, wie `Display.isActive()` taugt; den Beleg für den Vordergrund liefert der Launcher von außen (über `measureStartMillis` und `measureEndMillis`).

*HUD-Fall (seit Phase 7).* `hud` bestimmt, was während des Laufs gezeichnet wird: `off` nichts (wie in Phase 6; „Vanilla“ heißt im Vergleich: Loader, API-Mod und Begleitmod mit allen Modulen aus), `default` die vier Module, die beim ersten Start an sind (FPS, CPS, Keystrokes, Koordinaten), `all` alle HUD-Module, die die Version unterstützt. Gezeichnet wird aus einem Profil, das nur im Speicher entsteht: jedes Modul an seinem Standardplatz mit Standardoptionen. Das Profil des Spielers wird dafür weder gelesen noch geschrieben, und während ein Lauf hängt, laufen Tick und Zeichnen der Module nur für den gemessenen Fall (bei `off` für kein Modul). Das Bildzeitbudget (8.8) ist der Unterschied zwischen `default` und `off`.

**Aufzeichnung.** `FrameRecorder`: ein `long[]` mit 600 000 Plätzen (4,8 MB), einmal beim Messbeginn angelegt; je Frame der Abstand der `System.nanoTime()`-Werte und, wenn das Fenster beim letzten Tick den Fokus hatte, derselbe Abstand im Fokuszähler. Keine Allokation je Frame (Test unter `-Xint`). Mehr Frames als Plätze: die übrigen zählen nicht, der Lauf ist ungültig.

**Fokus je Version.** 26.x: der Tastaturfokus aus den SDL-Fensterflags (`SDL_WINDOW_INPUT_FOCUS`); der Fokus-Zustand des Spiels taugt dort nicht, er beginnt mit „ja“ und ändert sich nur bei Fokus-Ereignissen, ein Fenster, das nie den Fokus bekam, galt so als fokussiert (Phase 6, Block W). 1.21.11: `isWindowActive` des Spiels (GLFW verfolgt den Fokus; ein Lauf ohne Fokus wurde richtig verworfen). 1.8.9: `Display.isActive()` von LWJGL 2; in den Messläufen meldete es „aktiv“, obwohl das Fenster nie vorn war, ist also kein Beleg für Fokus (eine Prüfung des Windows-Vordergrunds aus Java 8 fehlt). Der Messmodus holt das Fenster nicht selbst nach vorn: Ein Versuch mit `SDL_RaiseWindow` brachte den Windows-Vordergrund, aber keinen SDL-Tastaturfokus, und wurde wieder entfernt.

**Ergebnis** (Vertrag mit `hengst bench`, JSON, UTF-8, Schlüssel in dieser Reihenfolge): `schema` (1), `valid` (genau dann true, wenn `problems` leer ist), `problems` (Liste von Codes), `firstRun`, `world`, `seed`, `warmupSeconds`, `measureSeconds`, `degreesPerSecond`, `pitch`, `frames`, `durationMs`, `avgFps`, `onePercentLowFps`, `medianFrameMs`, `p99FrameMs`, `maxFrameMs`, `focusShare`, `gameVersion` (`1.8.9`, `1.21.11`, `26.3`), `javaVersion` (`java.version`), `gc` (Namen aus `ManagementFactory.getGarbageCollectorMXBeans`), `maxMemoryMb` (`Runtime.maxMemory` in MiB), `modCount` (geladene Mods der obersten Ebene ohne Spiel, Java und Loader), `renderer` (Name der Grafik laut Treiber, also das Grafikmodell; das Prozessormodell liest der Launcher selbst), `hud` (der Fall aus der Konfiguration, `off`, `default` oder `all`), `measureStartMillis` und `measureEndMillis` (Wanduhr `System.currentTimeMillis()` in Millisekunden seit 1970, UTC, gelesen genau beim Messbeginn und beim Ende der Messung; beide 0, wenn die Messung nie begann; endet ein Lauf während der Messung vorzeitig, ist das Ende der Zeitpunkt des Abbruchs). Die letzten drei kamen in Phase 7 hinzu; `schema` bleibt 1, weil sie nur ergänzt sind: ein Leser behandelt ein fehlendes `hud` wie `off` und fehlende Zeiten wie 0, eine ältere Jar schreibt sie nicht.

Kennzahlen (`BenchStats`, über die aufgezeichneten Frames): `durationMs` Summe der Frametimes; `avgFps` Frames durch Messdauer; `onePercentLowFps` 1000 durch das Mittel der langsamsten 1 % der Frametimes in ms (aufgerundet auf ganze Frames, mindestens einer); `medianFrameMs` Median (bei gerader Zahl Mittel der beiden mittleren); `p99FrameMs` 99. Perzentil nach dem nächsten Rang (Rang ⌈0,99 n⌉); `maxFrameMs` größte Frametime; `focusShare` Anteil der Messzeit mit Fensterfokus (0 bis 1). Ohne Frames sind alle Kennzahlen 0.

Problem-Codes: `unfocused` (Fokusanteil unter 1, Dynamic FPS drosselt ohne Fokus; seit Phase 7 auch: kein Fokus innerhalb von `focusWaitSeconds` vor dem Messbeginn, Lauf sofort beendet), `screenOpened` (ein Bildschirm war während der Messung offen), `playerDead` und `worldLeft` (Lauf sofort beendet), `worldNotLoaded` (Zeitgrenze beim Laden), `frameCapacity` (Puffer voll), `noFrames`. Kann das Ergebnis nicht geschrieben werden, steht eine Logzeile im Spiel-Log und das Spiel wird trotzdem beendet; der Launcher sieht dann keine Ergebnisdatei.

## Quellen

1. https://meta.legacyfabric.net/v2/versions/loader/1.8.9 und https://meta.legacyfabric.net/v2/versions/intermediary/1.8.9 (abgerufen 20.11.2026)
2. https://meta.fabricmc.net/v2/versions/loader/1.21.11, https://meta.fabricmc.net/v2/versions/loader/26.3, https://meta.fabricmc.net/v2/versions/intermediary/26.3 (`0.0.0`), https://meta.fabricmc.net/v2/versions/yarn/26.3 (leer), https://meta.fabricmc.net/v2/versions/game (26.3 und 1.21.11 vorhanden)
3. https://github.com/Legacy-Fabric/fabric-example-mod (Zweig `master`: `gradle.properties`, `build.gradle`, Gradle 9.4.0)
4. https://repo.legacyfabric.net/legacyfabric/net/legacyfabric/legacy-looming/maven-metadata.xml (1.16.1; POM hängt an `fabric-loom:1.16-SNAPSHOT`)
5. https://maven.fabricmc.net/net/fabricmc/fabric-loom/maven-metadata.xml (stabil 1.19.4, 1.20.0-alpha.31), https://github.com/FabricMC/fabric-loom/releases/tag/1.19
6. https://github.com/FabricMC/fabric-example-mod Zweig `26.3` (`net.fabricmc.fabric-loom`, `release = 25`, Gradle 9.8.2, Fabric API 0.166.2+26.3)
7. https://maven.legacyfabric.net/net/legacyfabric/yarn/1.8.9+build.604/yarn-1.8.9+build.604-v2.jar (Mappings ausgewertet), https://meta.legacyfabric.net/v2/versions/yarn/1.8.9
8. https://github.com/FabricMC/fabric-example-mod Zweig `1.21.11` (`net.fabricmc.fabric-loom-remap`, `loom.officialMojangMappings()`, `release = 21`, Gradle 9.8.2)
9. https://piston-meta.mojang.com/mc/game/version_manifest_v2.json und die Versions-JSONs von 26.3, 1.21.11, 1.8.9 (`javaVersion`, `downloads`, Libraries)
10. https://docs.fabricmc.net/develop/loom/ (Plugin-IDs: `net.fabricmc.fabric-loom` für unverschleierte Versionen ab 26.1, `net.fabricmc.fabric-loom-remap` für 1.21.11 und älter, `fabric-loom` nur Altlast)
11. https://repo.legacyfabric.net/legacyfabric/net/legacyfabric/legacy-fabric-api/legacy-fabric-api/maven-metadata.xml (1.13.5+1.8.9)
12. https://api.modrinth.com/v2/project/legacy-fabric-api/version (Versionen für 1.8.9 mit Loader-Liste)
13. https://maven.fabricmc.net/net/fabricmc/fabric-api/fabric-api/maven-metadata.xml (0.141.6+1.21.11, 0.166.2+26.3)
14. https://github.com/FabricMC/fabric-loom/releases/tag/1.16 ("Update minimum Gradle version to 9.4")
15. https://fabricmc.net/2026/03/14/261.html (26.1: Plugin-Wechsel, `implementation` statt `modImplementation`, `jar` statt `remapJar`, Java 25 für die Gradle-JVM, Mod-ID `fabric` entfällt, keine Mod bis 1.21.11 läuft ohne Neukompilierung)
16. https://services.gradle.org/versions/current (9.9.2)
17. https://github.com/FabricMC/fabric-api Zweige `26.3` und `1.21.11` (API-Klassen, Mixins, Testmod `HudTests.java`)
18. https://github.com/Legacy-Fabric/fabric Zweig `port/ornithe-gen-2` (Standardzweig; `HudRenderCallback`, `ClientTickEvents`, `KeyBindingHelper`, `gradle.properties` mit `feather_build`, `osl_version`)
19. https://meta.ornithemc.net/v3/versions/feather/1.8.9, https://meta.ornithemc.net/v3/versions/intermediary/1.8.9, https://ornithemc.net/
20. https://maven.kikugie.dev/releases/dev/kikugie/stonecutter/maven-metadata.xml (0.10, lastUpdated 10.11.2026)
21. https://codeberg.org/stonecutter/stonecutter Zweig `0.10` (`README.md`, `settings/tree/TreeBuilder.kt`, `StonecutterSettingsExtension.kt`). Die Doku-Seite https://stonecutter.kikugie.dev/ war für automatisches Abrufen gesperrt.
22. https://codeberg.org/OxFaTech/DayOfMind-Additions/pulls/6 und https://codeberg.org/Mirsario/Minecraft-LoomBackCompat (nur über Suchergebnis gesehen, nicht im Detail geprüft)
23. https://maven.fabricmc.net/net/fabricmc/fabric-loom-remap/net.fabricmc.fabric-loom-remap.gradle.plugin/1.19.4/ und .../net.fabricmc.fabric-loom.gradle.plugin/1.19.4/ (beide POMs: `net.fabricmc:fabric-loom:1.19.4`)
