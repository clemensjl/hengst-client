package io.github.clemensjl.hengst.mod.modern;

import io.github.clemensjl.hengst.mod.common.chat.ChatText;
import io.github.clemensjl.hengst.mod.common.platform.DynamicImage;
import io.github.clemensjl.hengst.mod.common.platform.GameKey;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import io.github.clemensjl.hengst.mod.common.platform.InputView;
import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import io.github.clemensjl.hengst.mod.common.platform.MapView;
import io.github.clemensjl.hengst.mod.common.platform.Platform;
import io.github.clemensjl.hengst.mod.common.platform.UiScreen;
import java.io.File;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Camera;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.resolver.ServerAddress;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.resources.language.LanguageManager;
import net.minecraft.client.server.IntegratedServer;
import net.minecraft.server.packs.repository.Pack;
import net.minecraft.server.packs.repository.PackRepository;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.level.storage.LevelResource;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * The core's view of the game. Game and input views are created once; every call reads the live game state through
 * {@link Minecraft#getInstance()} (nothing is read in the constructor, which runs during client initialization).
 */
public final class ModernPlatform implements Platform {
    private static final Logger LOGGER = LoggerFactory.getLogger("hengst");

    private final Game game = new Game();
    private final Input input = new Input();
    private final ModernItems items = new ModernItems(ModernPlatform::player);

    /** The local player while a world exists, otherwise null. */
    private static LocalPlayer player() {
        Minecraft mc = Minecraft.getInstance();
        return mc.level == null ? null : mc.player;
    }

    @Override
    public ItemView items() {
        return items;
    }

    @Override
    public GameVersion version() {
        return gameVersion();
    }

    /** The version of this node; static so the key bindings can be registered before the platform exists. */
    static GameVersion gameVersion() {
        // One branch per node: a new node gets no return here and fails to compile until it is mapped.
        //? if =26.3 {
        return GameVersion.V26_3;
        //?} else if =1.21.11 {
        /*return GameVersion.V1_21_11;
        *///?}
    }

    @Override
    public GameView game() {
        return game;
    }

    @Override
    public InputView input() {
        return input;
    }

    @Override
    public Path configDir() {
        return FabricLoader.getInstance().getConfigDir();
    }

    /**
     * Null while the game has not created its language manager yet: always the case when the core starts in the mod
     * initializer. The core treats null as not read yet and reads again in the tick.
     */
    @Override
    public String languageCode() {
        LanguageManager languages = Minecraft.getInstance().getLanguageManager();
        return languages == null ? null : languages.getSelected();
    }

    @Override
    public void logWarning(String message) {
        LOGGER.warn(message);
    }

    @Override
    public void openScreen(UiScreen screen) {
        //? if >=26.1 {
        Minecraft.getInstance().gui.setScreen(new ModernScreenHost(screen));
        //?} else {
        /*Minecraft.getInstance().setScreen(new ModernScreenHost(screen));
        *///?}
    }

    /** Only the mod's own host, only while it is current and not being removed (no re-entrant set-screen). */
    @Override
    public void closeScreen() {
        Minecraft mc = Minecraft.getInstance();
        Screen current = currentScreen(mc);
        if (current instanceof ModernScreenHost && !((ModernScreenHost) current).isRemoved()) {
            //? if >=26.1 {
            mc.gui.setScreen(null);
            //?} else {
            /*mc.setScreen(null);
            *///?}
        }
    }

    /**
     * 46: one chat message, only what the core decided (the player's own option text, never a command, bounded).
     * Sent as a chat packet ({@code ClientPacketListener.sendChat}), which the server never runs as a command. False
     * without a connection and a player.
     */
    @Override
    public boolean sendChat(String message) {
        if (message == null || message.isEmpty() || ChatText.looksLikeCommand(message)) {
            return false;
        }
        Minecraft mc = Minecraft.getInstance();
        if (mc == null || mc.player == null) {
            return false;
        }
        ClientPacketListener connection = mc.getConnection();
        if (connection == null) {
            return false;
        }
        connection.sendChat(message);
        return true;
    }

    // ----- M8 -----

    private final ModernMap map = new ModernMap();

    @Override
    public MapView map() {
        return map;
    }

    @Override
    public DynamicImage createImage(int width, int height) {
        return new ModernImage(width, height);
    }

    @Override
    public Path screenshotsDir() {
        return screenshotsDir(Minecraft.getInstance().gameDirectory);
    }

    /** The game's own screenshot folder ({@code Screenshot.SCREENSHOT_DIR}) below the instance; null without one. */
    static Path screenshotsDir(File gameDirectory) {
        return gameDirectory == null ? null : gameDirectory.toPath().resolve("screenshots");
    }

    /** The save folder's name from the world path ({@code LevelResource.ROOT} is "."); null for none. */
    static String saveFolder(Path worldPath) {
        if (worldPath == null) {
            return null;
        }
        Path name = worldPath.normalize().getFileName();
        return name == null || name.toString().isEmpty() ? null : name.toString();
    }

    /** 26.x keeps the current screen on Gui, 1.21.11 on Minecraft. */
    // The server entry and the host of the last connection the game started (ConnectScreenMixin); a transfer starts a
    // new connection with the same entry and the new host. Client thread only.
    private static Object connectEntry;
    private static String connectHost;

    /**
     * From {@code ConnectScreen.startConnecting}: every join from the server list, Quick Play and every transfer
     * (verified in the 1.21.11 and 26.3 sources: {@code ClientCommonPacketListenerImpl.handleTransfer} calls it with
     * the packet's host and the same {@code ServerData}). {@code host} is {@code ServerAddress.getHost()}: already
     * converted with IDN, without port. The host comes from the server in a transfer; the core only ever compares it
     * after {@code HostNames.normalize} (length and character limits).
     */
    static void onConnect(Object entry, String host) {
        connectEntry = entry;
        connectHost = host;
    }

    /** {@link #onConnect} from the mixin; a failure is a hook failure and records nothing. */
    public static void recordConnect(ServerData entry, ServerAddress address) {
        try {
            onConnect(entry, address.getHost());
        } catch (RuntimeException | LinkageError e) {
            HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
        }
    }

    /**
     * The typed address of the server played on: null without a world (the connecting screens already have the entry,
     * as on 1.8.9) and while the integrated server runs (single player, also opened to LAN). A LAN guest has the
     * entry of the LAN list and so the host's address.
     */
    static String serverAddress(boolean hasLevel, boolean hostsIntegratedServer, String typed) {
        return !hasLevel || hostsIntegratedServer ? null : typed;
    }

    /** The host actually connected to for this server entry; null when it was recorded for another entry. */
    static String serverTarget(boolean hasLevel, boolean hostsIntegratedServer, Object entry) {
        if (!hasLevel || hostsIntegratedServer || entry == null || entry != connectEntry) {
            return null;
        }
        return connectHost;
    }

    static Screen currentScreen(Minecraft mc) {
        //? if >=26.1 {
        return mc.gui.screen();
        //?} else {
        /*return mc.screen;
        *///?}
    }

    /**
     * Counts resource reloads by the identity of the game's selected-pack list: {@code PackRepository} replaces that
     * list with a new one on every selection change and at the start of every reload ({@code reload()}, called by
     * {@code Minecraft.reloadResourcePacks}, which F3+T, the pack screen, a language change and a server pack use;
     * verified on 1.21.11 and 26.3). A reference comparison per tick, no listener and no allocation.
     */
    static final class Generation {
        private Object last;
        private boolean seen;
        private long generation;

        long update(Object current) {
            if (!seen || current != last) {
                if (seen) {
                    generation++;
                }
                seen = true;
                last = current;
            }
            return generation;
        }
    }

    private static final class Game implements GameView {
        private final Generation packs = new Generation();

        @Override
        public long resourcePackGeneration() {
            Minecraft mc = Minecraft.getInstance();
            PackRepository repository = mc.getResourcePackRepository();
            return packs.update(repository == null ? null : repository.getSelectedPacks());
        }

        /**
         * Topmost first: the repository lists the selected packs bottom first (the pack screen shows them reversed).
         * Skipped are the packs the player cannot deselect that keep no fixed place, the game's default pack and the
         * pack of the mods' own resources; a server's pack (required, fixed on top) stays. Allocates.
         */
        @Override
        public List<String> resourcePackNames() {
            PackRepository repository = Minecraft.getInstance().getResourcePackRepository();
            if (repository == null) {
                return Collections.emptyList();
            }
            List<Pack> selected = new ArrayList<>(repository.getSelectedPacks());
            List<String> names = new ArrayList<>(selected.size());
            for (int i = selected.size() - 1; i >= 0; i--) {
                Pack pack = selected.get(i);
                if (pack.isRequired() && !pack.isFixedPosition()) {
                    continue;
                }
                names.add(pack.getTitle().getString());
            }
            return names;
        }

        @Override
        public boolean inWorld() {
            Minecraft mc = Minecraft.getInstance();
            return mc.player != null && mc.level != null;
        }

        @Override
        public double playerX() {
            LocalPlayer p = Minecraft.getInstance().player;
            return p == null ? 0.0 : p.getX();
        }

        @Override
        public double playerY() {
            LocalPlayer p = Minecraft.getInstance().player;
            return p == null ? 0.0 : p.getY();
        }

        @Override
        public double playerZ() {
            LocalPlayer p = Minecraft.getInstance().player;
            return p == null ? 0.0 : p.getZ();
        }

        @Override
        public float playerYaw() {
            LocalPlayer p = Minecraft.getInstance().player;
            return p == null ? 0.0F : p.getYRot();
        }

        /** 24: freelook starts the camera from the player's view. */
        @Override
        public float playerPitch() {
            LocalPlayer p = Minecraft.getInstance().player;
            return p == null ? 0.0F : p.getXRot();
        }

        /** F1. In 26.x the flag lives on the HUD (Hud.isHidden), no longer in Options.hideGui. */
        @Override
        public boolean hudHidden() {
            //? if >=26.1 {
            return Minecraft.getInstance().gui.hud.isHidden();
            //?} else {
            /*return Minecraft.getInstance().options.hideGui;
            *///?}
        }

        /**
         * The F3 screen itself. Not {@code DebugScreenOverlay.showDebugScreen()}: that is also true when a debug entry
         * is set to "always on" (debug profiles, e.g. the Performance profile shows the FPS line without F3), which
         * would hide the mod HUD for good.
         */
        @Override
        public boolean debugOverlayOpen() {
            return Minecraft.getInstance().debugEntries.isOverlayVisible();
        }

        @Override
        public boolean screenOpen() {
            return currentScreen(Minecraft.getInstance()) != null;
        }

        @Override
        public String serverAddress() {
            Minecraft mc = Minecraft.getInstance();
            ServerData server = mc.getCurrentServer();
            return ModernPlatform.serverAddress(mc.level != null, mc.hasSingleplayerServer(),
                    server == null ? null : server.ip);
        }

        @Override
        public String serverTarget() {
            Minecraft mc = Minecraft.getInstance();
            return ModernPlatform.serverTarget(mc.level != null, mc.hasSingleplayerServer(), mc.getCurrentServer());
        }

        /**
         * The own entry of the server's player list: getPlayerInfo(UUID) is a HashMap lookup, getLatency a field read
         * (both verified on 1.21.11 and 26.3), so nothing is allocated. -1 in single player (also when the world is
         * opened to LAN), before the connection exists and until the server has sent the own entry.
         */
        @Override
        public int pingMillis() {
            Minecraft mc = Minecraft.getInstance();
            if (mc.hasSingleplayerServer()) {
                return -1;
            }
            LocalPlayer p = mc.player;
            ClientPacketListener connection = mc.getConnection();
            if (p == null || connection == null) {
                return -1;
            }
            PlayerInfo info = connection.getPlayerInfo(p.getUUID());
            return info == null ? -1 : info.getLatency();
        }

        /** ClientPacketListener.handleRespawn creates a new ClientLevel when the dimension changes. */
        @Override
        public Object worldIdentity() {
            return Minecraft.getInstance().level;
        }

        @Override
        public boolean reducedDebugInfo() {
            // The same query vanilla's debug screen uses: the server's gamerule (sent to the player) or the option.
            Minecraft mc = Minecraft.getInstance();
            return mc.player != null && mc.showOnlyReducedInfo();
        }

        /** {@code FoodData.getSaturationLevel()} of the local player (a field read); 0 without a player. */
        @Override
        public float saturation() {
            LocalPlayer p = Minecraft.getInstance().player;
            return p == null ? 0f : p.getFoodData().getSaturationLevel();
        }

        /**
         * The hunger bar's value, -1 where the game draws no hunger bar: its HUD draws the player's health and food only
         * while {@code gameMode.canHurtPlayer()} (survival and adventure) and the camera is the player itself.
         */
        @Override
        public int foodLevel() {
            Minecraft mc = Minecraft.getInstance();
            LocalPlayer p = mc.player;
            if (p == null || mc.gameMode == null || !mc.gameMode.canHurtPlayer() || mc.getCameraEntity() != p) {
                return -1;
            }
            return p.getFoodData().getFoodLevel();
        }

        /**
         * As the HUD decides (1.21.11 {@code Gui.renderPlayerHealth}, 26.3 {@code Hud.extractPlayerHealth}): the food row
         * is left out when the ridden entity is a living one that shows its health and has at least one heart
         * ({@code (int) (maxHealth + 0.5) / 2 > 0}). Boats and minecarts do not replace it.
         */
        @Override
        public boolean vehicleHealthShown() {
            LocalPlayer p = Minecraft.getInstance().player;
            Entity vehicle = p == null ? null : p.getVehicle();
            if (!(vehicle instanceof LivingEntity) || !vehicle.showVehicleHealth()) {
                return false;
            }
            return (int) (((LivingEntity) vehicle).getMaxHealth() + 0.5f) / 2 > 0;
        }

        /** {@code LivingEntity.hurtTime} of the local player (a public field, 1.21.11 and 26.3); 0 without a player. */
        @Override
        public int playerHurtTime() {
            LocalPlayer p = Minecraft.getInstance().player;
            return p == null ? 0 : p.hurtTime;
        }

        // ----- M8 -----

        /** "minecraft:overworld" and so on; asked only when the world changed (allocates). */
        @Override
        public String dimensionId() {
            ClientLevel level = Minecraft.getInstance().level;
            return level == null ? null : level.dimension().identifier().toString();
        }

        /** The save folder of the integrated server's world (also when opened to LAN); null on a server. */
        @Override
        public String singleplayerWorld() {
            IntegratedServer server = Minecraft.getInstance().getSingleplayerServer();
            return server == null ? null : saveFolder(server.getWorldPath(LevelResource.ROOT));
        }

        private static Camera camera() {
            //? if >=26.1 {
            Camera camera = Minecraft.getInstance().gameRenderer.mainCamera();
            //?} else {
            /*Camera camera = Minecraft.getInstance().gameRenderer.getMainCamera();
            *///?}
            return camera != null && camera.isInitialized() ? camera : null;
        }

        /** The frame's camera, also in third person and freelook; the player's eyes before the first frame. */
        @Override
        public double cameraX() {
            Camera c = camera();
            return c == null ? playerX() : c.position().x;
        }

        @Override
        public double cameraY() {
            Camera c = camera();
            return c == null ? playerY() + 1.62 : c.position().y;
        }

        @Override
        public double cameraZ() {
            Camera c = camera();
            return c == null ? playerZ() : c.position().z;
        }

        @Override
        public float cameraYaw() {
            Camera c = camera();
            return c == null ? playerYaw() : c.yRot();
        }

        @Override
        public float cameraPitch() {
            Camera c = camera();
            return c == null ? playerPitch() : c.xRot();
        }

        /** The world FOV of the last frame as the zoom hook saw it (zoom, sprint and effects included). */
        @Override
        public float fovDegrees() {
            return ModernMap.fov(ModernCamera.lastWorldFov());
        }
    }

    private static final class Input implements InputView {
        @Override
        public boolean isDown(GameKey key) {
            KeyMapping mapping = mapping(key);
            return mapping != null && mapping.isDown();
        }

        @Override
        public String keyLabel(GameKey key) {
            KeyMapping mapping = mapping(key);
            return mapping == null ? null : mapping.getTranslatedKeyMessage().getString();
        }

        private static KeyMapping mapping(GameKey key) {
            Options o = Minecraft.getInstance().options;
            if (o == null) {
                return null;
            }
            switch (key) {
                case FORWARD:
                    return o.keyUp;
                case BACK:
                    return o.keyDown;
                case LEFT:
                    return o.keyLeft;
                case RIGHT:
                    return o.keyRight;
                case JUMP:
                    return o.keyJump;
                case SNEAK:
                    return o.keyShift;
                case SPRINT:
                    return o.keySprint;
                case ATTACK:
                    return o.keyAttack;
                case USE:
                    return o.keyUse;
                default:
                    return null;
            }
        }
    }
}
