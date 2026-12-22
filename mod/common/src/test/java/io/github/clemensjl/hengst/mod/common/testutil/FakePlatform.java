package io.github.clemensjl.hengst.mod.common.testutil;

import io.github.clemensjl.hengst.mod.common.platform.GameKey;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import io.github.clemensjl.hengst.mod.common.platform.InputView;
import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import io.github.clemensjl.hengst.mod.common.platform.Platform;
import io.github.clemensjl.hengst.mod.common.platform.UiScreen;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.EnumMap;
import java.util.EnumSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

public final class FakePlatform implements Platform, GameView, InputView {
    public GameVersion version = GameVersion.V1_8_9;
    public boolean inWorld;
    public boolean hudHidden;
    public boolean debugOverlayOpen;
    public boolean screenOpen;
    public double playerX;
    public double playerY;
    public double playerZ;
    public float playerYaw;
    public String serverAddress;
    /** The host actually connected to (a transfer target), see {@link GameView#serverTarget()}. */
    public String serverTarget;
    public int pingMillis = -1;
    public Object worldIdentity;
    public boolean reducedDebugInfo;
    public long memoryUsed;
    public long memoryMax;
    public String languageCode = "en_us";
    public float saturation;
    /** -1: the game draws no hunger bar (the GameView default). */
    public int foodLevel = -1;
    public boolean vehicleHealthShown;
    /** If set, {@link #foodLevel()} throws it. */
    public RuntimeException foodLevelFailure;
    public Set<GameKey> down = EnumSet.noneOf(GameKey.class);
    public Map<GameKey, String> labels = new EnumMap<GameKey, String>(GameKey.class);
    public List<String> warnings = new ArrayList<String>();
    public UiScreen openedScreen;
    public int closeCount;
    private boolean hostRemoved;
    public Path configDir;
    /** If set, {@link #screenOpen()} throws it (a platform call that fails). */
    public RuntimeException screenOpenFailure;
    /** If set, {@link #languageCode()} throws it. */
    public RuntimeException languageCodeFailure;
    /** If set, {@link #serverAddress()} throws it. */
    public RuntimeException serverAddressFailure;
    public ItemView items = ItemView.NONE;
    public long packGeneration;
    public List<String> packs = new ArrayList<String>();
    /** How often {@link #resourcePackNames()} was asked. */
    public int packNameCalls;
    /** M6: the chat messages the core sent through {@link #sendChat}, and a failure to throw instead. */
    public List<String> sentChat = new ArrayList<String>();
    public RuntimeException sendChatFailure;

    public FakePlatform(Path configDir) {
        this.configDir = configDir;
    }

    @Override
    public GameVersion version() {
        return version;
    }

    @Override
    public GameView game() {
        return this;
    }

    @Override
    public InputView input() {
        return this;
    }

    @Override
    public ItemView items() {
        return items;
    }

    @Override
    public long resourcePackGeneration() {
        return packGeneration;
    }

    @Override
    public List<String> resourcePackNames() {
        packNameCalls++;
        return packs;
    }

    @Override
    public Path configDir() {
        return configDir;
    }

    @Override
    public boolean sendChat(String message) {
        if (sendChatFailure != null) {
            throw sendChatFailure;
        }
        sentChat.add(message);
        return true;
    }

    @Override
    public String languageCode() {
        if (languageCodeFailure != null) {
            throw languageCodeFailure;
        }
        return languageCode;
    }

    @Override
    public void logWarning(String message) {
        warnings.add(message);
    }

    @Override
    public void openScreen(UiScreen screen) {
        openedScreen = screen;
        screenOpen = true;
        hostRemoved = false;
    }

    @Override
    public void closeScreen() {
        // Same contract as the real hosts: nothing happens for a screen that is removed or no longer current.
        if (hostRemoved || (openedScreen != null && !screenOpen)) {
            return;
        }
        openedScreen = null;
        screenOpen = false;
        closeCount++;
    }

    /** The game removes the open screen on its own: the host is marked removed first, then closed() is forwarded. */
    public void removeScreenFromGame() {
        UiScreen s = openedScreen;
        hostRemoved = true;
        openedScreen = null;
        screenOpen = false;
        if (s != null) {
            s.closed();
        }
    }

    @Override
    public boolean inWorld() {
        return inWorld;
    }

    @Override
    public double playerX() {
        return playerX;
    }

    @Override
    public double playerY() {
        return playerY;
    }

    @Override
    public double playerZ() {
        return playerZ;
    }

    @Override
    public float playerYaw() {
        return playerYaw;
    }

    public float playerPitch;

    @Override
    public float playerPitch() {
        return playerPitch;
    }

    @Override
    public boolean hudHidden() {
        return hudHidden;
    }

    @Override
    public boolean debugOverlayOpen() {
        return debugOverlayOpen;
    }

    @Override
    public boolean screenOpen() {
        if (screenOpenFailure != null) {
            throw screenOpenFailure;
        }
        return screenOpen;
    }

    @Override
    public String serverAddress() {
        if (serverAddressFailure != null) {
            throw serverAddressFailure;
        }
        return serverAddress;
    }

    @Override
    public String serverTarget() {
        return serverTarget;
    }

    @Override
    public int pingMillis() {
        return pingMillis;
    }

    @Override
    public Object worldIdentity() {
        return worldIdentity;
    }

    @Override
    public boolean reducedDebugInfo() {
        return reducedDebugInfo;
    }

    @Override
    public long memoryUsedBytes() {
        return memoryUsed;
    }

    @Override
    public long memoryMaxBytes() {
        return memoryMax;
    }

    @Override
    public float saturation() {
        return saturation;
    }

    @Override
    public int foodLevel() {
        if (foodLevelFailure != null) {
            throw foodLevelFailure;
        }
        return foodLevel;
    }

    @Override
    public boolean vehicleHealthShown() {
        return vehicleHealthShown;
    }

    public int playerHurtTime;

    @Override
    public int playerHurtTime() {
        return playerHurtTime;
    }

    @Override
    public boolean isDown(GameKey key) {
        return down.contains(key);
    }

    @Override
    public String keyLabel(GameKey key) {
        return labels.containsKey(key) ? labels.get(key) : key.name();
    }

    // ---- M8: map, images, screenshots, dimension, world, camera ----

    public io.github.clemensjl.hengst.mod.common.platform.MapView map =
            io.github.clemensjl.hengst.mod.common.platform.MapView.NONE;
    public List<FakeImage> images = new ArrayList<FakeImage>();
    public Path screenshotsDir;
    public String dimensionId = "minecraft:overworld";
    public String singleplayerWorld;
    public boolean cameraDetached;
    public float fovDegrees = 70f;

    @Override
    public io.github.clemensjl.hengst.mod.common.platform.MapView map() {
        return map;
    }

    @Override
    public io.github.clemensjl.hengst.mod.common.platform.DynamicImage createImage(int width, int height) {
        FakeImage img = new FakeImage(width, height);
        images.add(img);
        return img;
    }

    @Override
    public Path screenshotsDir() {
        return screenshotsDir;
    }

    @Override
    public String dimensionId() {
        return dimensionId;
    }

    @Override
    public String singleplayerWorld() {
        return singleplayerWorld;
    }

    @Override
    public boolean cameraDetached() {
        return cameraDetached;
    }

    @Override
    public float fovDegrees() {
        return fovDegrees;
    }
}
