package io.github.clemensjl.hengst.mod.legacy;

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
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.resource.ResourcePackLoader;
import net.minecraft.client.world.ClientWorld;
import net.minecraft.entity.Entity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.server.integrated.IntegratedServer;
import net.minecraft.entity.player.ClientPlayerEntity;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.network.ClientPlayNetworkHandler;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.client.network.ServerInfo;
import net.minecraft.client.option.GameOptions;
import net.minecraft.client.option.KeyBinding;
import net.minecraft.client.render.Camera;
import net.minecraft.util.math.Vec3d;
import org.apache.logging.log4j.LogManager;
import org.apache.logging.log4j.Logger;

/**
 * The core's view of the game. Game and input views are created once; every call reads the live game state through
 * {@link MinecraftClient#getInstance()} (nothing is read in the constructor, which runs during client initialization).
 */
public final class LegacyPlatform implements Platform {
    private static final Logger LOGGER = LogManager.getLogger("hengst");

    private final Game game = new Game();
    private final Input input = new Input();
    private final LegacyItems items = new LegacyItems(LegacyPlatform::player);

    /** Raised at the end of every resource reload by ResourceReloadMixin; read and written on the client thread. */
    private static long resourceGeneration;

    /** From ResourceReloadMixin (which checks {@link HengstLegacyMod#ENABLED} first), at the end of a reload. */
    public static void onResourcesReloaded() {
        resourceGeneration++;
    }

    static long resourceGeneration() {
        return resourceGeneration;
    }

    /** The local player while a world exists, otherwise null. */
    /**
     * The typed address of the server played on: null without a world and while the integrated server runs (single
     * player, also opened to LAN). A LAN guest has the entry of the LAN list and so the host's address. 1.8.9 has no
     * server transfer, so the typed address is the host played on.
     */
    static String serverAddress(boolean hasWorld, boolean inSingleplayer, String typed) {
        return !hasWorld || inSingleplayer ? null : typed;
    }

    private static ClientPlayerEntity player() {
        MinecraftClient mc = MinecraftClient.getInstance();
        return mc.world == null ? null : mc.player;
    }

    @Override
    public ItemView items() {
        return items;
    }

    @Override
    public GameVersion version() {
        return GameVersion.V1_8_9;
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

    /** {@code GameOptions.language}, for example "en_US" or "de_DE" (the core's I18n lowercases it). */
    @Override
    public String languageCode() {
        GameOptions o = MinecraftClient.getInstance().options;
        return o == null ? "en_US" : o.language;
    }

    @Override
    public void logWarning(String message) {
        LOGGER.warn(message);
    }

    /** Synchronous: MinecraftClient.setScreen makes the host current before it returns. */
    @Override
    public void openScreen(UiScreen screen) {
        MinecraftClient.getInstance().setScreen(new LegacyScreenHost(screen));
    }

    /**
     * Only the mod's own host, only while it is current and not being removed. MinecraftClient.setScreen calls
     * {@code removed()} on the old screen while it is still current, so the removed flag is what keeps this from
     * calling setScreen re-entrantly.
     */
    @Override
    public void closeScreen() {
        MinecraftClient mc = MinecraftClient.getInstance();
        Screen current = mc.currentScreen;
        if (current instanceof LegacyScreenHost && !((LegacyScreenHost) current).isRemoved()) {
            mc.setScreen(null);
        }
    }

    /**
     * 46: one chat message, only what the core decided (the player's own option text, bounded). On 1.8.9 the server
     * runs a chat message that starts with '/' as a command (after trimming white space such as U+3000); the core
     * never passes one, and this refuses it again ({@code ChatText.looksLikeCommand}).
     * False without a player.
     */
    @Override
    public boolean sendChat(String message) {
        if (message == null || message.isEmpty() || ChatText.looksLikeCommand(message)) {
            return false;
        }
        MinecraftClient mc = MinecraftClient.getInstance();
        ClientPlayerEntity player = mc == null ? null : mc.player;
        if (player == null) {
            return false;
        }
        player.sendChatMessage(message);
        return true;
    }

    // ----- M8 -----

    private final LegacyMap map = new LegacyMap();

    @Override
    public MapView map() {
        return map;
    }

    @Override
    public DynamicImage createImage(int width, int height) {
        return new LegacyImage(width, height);
    }

    @Override
    public Path screenshotsDir() {
        return screenshotsDir(MinecraftClient.getInstance().runDirectory);
    }

    /** The game's own screenshot folder ({@code ScreenshotUtils} writes to "screenshots") below the instance. */
    static Path screenshotsDir(File runDirectory) {
        return runDirectory == null ? null : runDirectory.toPath().resolve("screenshots");
    }

    private static final class Game implements GameView {
        /**
         * {@code MinecraftClient.reloadResources} runs on every pack change in the pack screen, F3+T and for a server
         * pack; a language change reloads only the language and keeps the packs.
         */
        @Override
        public long resourcePackGeneration() {
            return resourceGeneration;
        }

        /**
         * Topmost first: the loader lists the selected packs bottom first (the pack screen shows them reversed), as
         * the pack screen names them (the file or folder name). The default pack is not in that list. A server's pack
         * is left out: the game knows it only by the hashed file name of the download.
         */
        @Override
        public List<String> resourcePackNames() {
            ResourcePackLoader loader = MinecraftClient.getInstance().getResourcePackLoader();
            if (loader == null) {
                return Collections.emptyList();
            }
            List<ResourcePackLoader.Entry> selected = loader.getSelectedResourcePacks();
            List<String> names = new ArrayList<>(selected.size());
            for (int i = selected.size() - 1; i >= 0; i--) {
                names.add(selected.get(i).getName());
            }
            return names;
        }

        @Override
        public boolean inWorld() {
            MinecraftClient mc = MinecraftClient.getInstance();
            return mc.player != null && mc.world != null;
        }

        @Override
        public double playerX() {
            ClientPlayerEntity p = MinecraftClient.getInstance().player;
            return p == null ? 0.0 : p.x;
        }

        @Override
        public double playerY() {
            ClientPlayerEntity p = MinecraftClient.getInstance().player;
            return p == null ? 0.0 : p.y;
        }

        @Override
        public double playerZ() {
            ClientPlayerEntity p = MinecraftClient.getInstance().player;
            return p == null ? 0.0 : p.z;
        }

        @Override
        public float playerYaw() {
            ClientPlayerEntity p = MinecraftClient.getInstance().player;
            return p == null ? 0.0F : p.yaw;
        }

        /** 24: freelook starts the camera from the player's view. */
        @Override
        public float playerPitch() {
            ClientPlayerEntity p = MinecraftClient.getInstance().player;
            return p == null ? 0.0F : p.pitch;
        }

        /** F1 (MinecraftClient.tick toggles it on key 59). */
        @Override
        public boolean hudHidden() {
            GameOptions o = MinecraftClient.getInstance().options;
            return o != null && o.hudHidden;
        }

        /** F3 (key 61; InGameHud.render draws the DebugHud while it is set). */
        @Override
        public boolean debugOverlayOpen() {
            GameOptions o = MinecraftClient.getInstance().options;
            return o != null && o.debugEnabled;
        }

        @Override
        public boolean screenOpen() {
            return MinecraftClient.getInstance().currentScreen != null;
        }

        /**
         * The address typed for the current server: ConnectScreen sets the entry, MinecraftClient.connect(null)
         * clears it when the world is left. The world check covers the connecting screens, where the entry is
         * already set but no world exists yet.
         */
        @Override
        public String serverAddress() {
            MinecraftClient mc = MinecraftClient.getInstance();
            ServerInfo server = mc.getCurrentServerEntry();
            return LegacyPlatform.serverAddress(mc.world != null, mc.isInSingleplayer(),
                    server == null ? null : server.address);
        }

        /**
         * The own entry of the server's player list: getPlayerListEntry(UUID) is a HashMap lookup, getUuid and
         * getLatency are field reads, so nothing is allocated. -1 in single player (also when the world is opened to
         * LAN), before the connection exists and until the server has sent the own entry.
         */
        @Override
        public int pingMillis() {
            MinecraftClient mc = MinecraftClient.getInstance();
            if (mc.isInSingleplayer()) {
                return -1;
            }
            ClientPlayerEntity p = mc.player;
            ClientPlayNetworkHandler handler = mc.getNetworkHandler();
            if (p == null || handler == null) {
                return -1;
            }
            PlayerListEntry entry = handler.getPlayerListEntry(p.getUuid());
            return entry == null ? -1 : entry.getLatency();
        }

        /** ClientPlayNetworkHandler.onPlayerRespawn creates a new ClientWorld when the dimension changes. */
        @Override
        public Object worldIdentity() {
            return MinecraftClient.getInstance().world;
        }

        @Override
        public boolean reducedDebugInfo() {
            // As vanilla's DebugHud.hasReducedDebugInfo: the server's gamerule (sent to the player) or the option.
            MinecraftClient mc = MinecraftClient.getInstance();
            return mc.player != null && (mc.player.getReducedDebugInfo() || mc.options.reducedDebugInfo);
        }

        /** {@code HungerManager.getSaturationLevel()} of the local player (a field read); 0 without a player. */
        @Override
        public float saturation() {
            ClientPlayerEntity p = MinecraftClient.getInstance().player;
            return p == null ? 0f : p.getHungerManager().getSaturationLevel();
        }

        /**
         * The hunger row's value, -1 where the game draws none: {@code InGameHud.render} draws the status bars only while
         * {@code interactionManager.hasStatusBars()} (survival, adventure) for the camera player, and
         * {@code renderStatusBars} leaves the hunger row out while the player rides anything.
         */
        @Override
        public int foodLevel() {
            MinecraftClient mc = MinecraftClient.getInstance();
            ClientPlayerEntity p = mc.player;
            if (p == null || mc.interactionManager == null || !mc.interactionManager.hasStatusBars()
                    || mc.getCameraEntity() != p || p.vehicle != null) {
                return -1;
            }
            return p.getHungerManager().getFoodLevel();
        }

        /** {@code renderStatusBars} draws a ridden living entity's health in place of the hunger row. */
        @Override
        public boolean vehicleHealthShown() {
            ClientPlayerEntity p = MinecraftClient.getInstance().player;
            return p != null && p.vehicle instanceof LivingEntity;
        }

        /** {@code LivingEntity.hurtTime} of the local player (a public field); 0 without a player. */
        @Override
        public int playerHurtTime() {
            ClientPlayerEntity p = MinecraftClient.getInstance().player;
            return p == null ? 0 : p.hurtTime;
        }

        // ----- M8 -----

        /** The ids of the newer versions for the vanilla dimensions ({@link LegacyMap#dimensionId}). */
        @Override
        public String dimensionId() {
            ClientWorld world = MinecraftClient.getInstance().world;
            return world == null || world.dimension == null ? null : LegacyMap.dimensionId(world.dimension.getType());
        }

        /** The integrated server's level name, which is the save folder's name (IntegratedServer sets it so). */
        @Override
        public String singleplayerWorld() {
            MinecraftClient mc = MinecraftClient.getInstance();
            IntegratedServer server = mc.isInSingleplayer() ? mc.getServer() : null;
            return server == null ? null : server.getLevelName();
        }

        /** First person and both third person views (also freelook); see {@link LegacyMap#detached}. */
        @Override
        public boolean cameraDetached() {
            GameOptions o = MinecraftClient.getInstance().options;
            return o == null || LegacyMap.detached(o.perspective);
        }

        private static Entity camera() {
            return MinecraftClient.getInstance().getCameraEntity();
        }

        private static int perspective() {
            GameOptions o = MinecraftClient.getInstance().options;
            return o == null ? 0 : o.perspective;
        }

        /**
         * The camera of this frame relative to the camera entity's interpolated feet, as the world pass left it:
         * {@code Camera.update} (called by {@code GameRenderer.renderWorld} after {@code transformCamera}) unprojects
         * the screen centre through the frame's model-view matrix. A static field read, no allocation.
         */
        private static Vec3d rendered() {
            Vec3d v = Camera.getPosition();
            return v == null ? NO_OFFSET : v;
        }

        private static final Vec3d NO_OFFSET = new Vec3d(0.0, 0.0, 0.0);

        /**
         * The camera entity between its last two ticks at the HUD frame's tick delta: at eye height in first person,
         * where the game drew from in third person.
         */
        @Override
        public double cameraX() {
            Entity e = camera();
            int view = perspective();
            return e == null ? playerX()
                    : LegacyMap.cameraCoord(LegacyMap.lerp(e.prevX, e.x, LegacyMap.frameDelta()), 0.0,
                            view == 0 ? 0.0 : rendered().x, view);
        }

        @Override
        public double cameraY() {
            Entity e = camera();
            int view = perspective();
            return e == null ? playerY() + 1.62
                    : LegacyMap.cameraCoord(LegacyMap.lerp(e.prevY, e.y, LegacyMap.frameDelta()), e.getEyeHeight(),
                            view == 0 ? 0.0 : rendered().y, view);
        }

        @Override
        public double cameraZ() {
            Entity e = camera();
            int view = perspective();
            return e == null ? playerZ()
                    : LegacyMap.cameraCoord(LegacyMap.lerp(e.prevZ, e.z, LegacyMap.frameDelta()), 0.0,
                            view == 0 ? 0.0 : rendered().z, view);
        }

        /** The view's yaw: the camera entity's (freelook's while it holds the camera), turned for the front view. */
        @Override
        public float cameraYaw() {
            Entity e = camera();
            if (e == null) {
                return playerYaw();
            }
            float yaw = (float) LegacyMap.lerp(e.prevYaw, e.yaw, LegacyMap.frameDelta());
            yaw = LegacyCamera.cameraYaw(HengstLegacyMod.core(), e == MinecraftClient.getInstance().player, yaw);
            return LegacyMap.viewYaw(yaw, perspective());
        }

        @Override
        public float cameraPitch() {
            Entity e = camera();
            if (e == null) {
                return playerPitch();
            }
            float pitch = (float) LegacyMap.lerp(e.prevPitch, e.pitch, LegacyMap.frameDelta());
            pitch = LegacyCamera.cameraPitch(HengstLegacyMod.core(), e == MinecraftClient.getInstance().player, pitch);
            return LegacyMap.viewPitch(pitch, perspective());
        }

        /** The world FOV of the last frame as the zoom hook saw it. */
        @Override
        public float fovDegrees() {
            return LegacyMap.fov(LegacyCamera.lastWorldFov());
        }
    }

    private static final class Input implements InputView {
        @Override
        public boolean isDown(GameKey key) {
            KeyBinding binding = binding(key);
            return binding != null && binding.isPressed();
        }

        /** "W", "SPACE", "Button 1" ({@code GameOptions.getFormattedNameForKeyCode}); allocates, called rarely. */
        @Override
        public String keyLabel(GameKey key) {
            KeyBinding binding = binding(key);
            return binding == null ? null : GameOptions.getFormattedNameForKeyCode(binding.getCode());
        }

        private static KeyBinding binding(GameKey key) {
            GameOptions o = MinecraftClient.getInstance().options;
            if (o == null) {
                return null;
            }
            switch (key) {
                case FORWARD:
                    return o.forwardKey;
                case BACK:
                    return o.backKey;
                case LEFT:
                    return o.leftKey;
                case RIGHT:
                    return o.rightKey;
                case JUMP:
                    return o.jumpKey;
                case SNEAK:
                    return o.sneakKey;
                case SPRINT:
                    return o.sprintKey;
                case ATTACK:
                    return o.attackKey;
                case USE:
                    return o.useKey;
                default:
                    return null;
            }
        }
    }
}
