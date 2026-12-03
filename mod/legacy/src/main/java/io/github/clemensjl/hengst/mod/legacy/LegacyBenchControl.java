package io.github.clemensjl.hengst.mod.legacy;

import io.github.clemensjl.hengst.mod.common.bench.BenchControl;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import net.fabricmc.loader.api.FabricLoader;
import net.fabricmc.loader.api.ModContainer;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.TitleScreen;
import net.minecraft.entity.player.ClientPlayerEntity;
import net.minecraft.world.level.LevelGeneratorType;
import net.minecraft.world.level.LevelInfo;
import org.lwjgl.opengl.Display;
import org.lwjgl.opengl.GL11;

/**
 * The measuring mode on 1.8.9. Created only with {@code -Dhengst.bench}. A new world is created and an existing one
 * opened through {@link MinecraftClient#startIntegratedServer}, as the in-game test does.
 */
final class LegacyBenchControl implements BenchControl {
    /**
     * Peaceful, noon, clear, cycles and mob spawning off (1.8.9 gamerule ids). There is no weather-cycle rule: clear
     * weather for the longest time the command allows (1 000 000 s). The achievement hides the "open your inventory"
     * hint, which would otherwise stay on screen during the measurement.
     */
    static final List<String> COMMANDS = Collections.unmodifiableList(Arrays.asList(
            "difficulty peaceful",
            "time set 6000",
            "gamerule doDaylightCycle false",
            "weather clear 1000000",
            "gamerule doMobSpawning false",
            "achievement give achievement.openInventory"));

    @Override
    public boolean titleScreenShown() {
        return MinecraftClient.getInstance().currentScreen instanceof TitleScreen;
    }

    @Override
    public void openOrCreateWorld(String name, long seed) {
        MinecraftClient mc = MinecraftClient.getInstance();
        LevelInfo info = null;                                 // null: open the existing world
        if (!mc.getCurrentSave().levelExists(name)) {
            info = new LevelInfo(seed, LevelInfo.GameMode.CREATIVE, true, false, LevelGeneratorType.DEFAULT)
                    .enableCommands();
        }
        mc.startIntegratedServer(name, name, info);
    }

    @Override
    public List<String> setupCommands() {
        return COMMANDS;
    }

    @Override
    public void runServerCommand(String command) {
        ClientPlayerEntity player = MinecraftClient.getInstance().player;
        if (player != null) {
            player.sendChatMessage("/" + command);
        }
    }

    @Override
    public void setView(float yaw, float pitch) {
        ClientPlayerEntity player = MinecraftClient.getInstance().player;
        if (player != null) {
            player.yaw = yaw;
            player.pitch = pitch;
        }
    }

    @Override
    public boolean windowFocused() {
        return Display.isActive();
    }

    @Override
    public boolean playerAlive() {
        ClientPlayerEntity player = MinecraftClient.getInstance().player;
        return player != null && player.isAlive();
    }

    @Override
    public String glRenderer() {
        return GL11.glGetString(GL11.GL_RENDERER);
    }

    @Override
    public int loadedModCount() {
        return topLevelMods(FabricLoader.getInstance().getAllMods());
    }

    /** Mods that are not nested in another mod's jar and not built in (the game, Java, the loader). */
    static int topLevelMods(Iterable<ModContainer> mods) {
        int n = 0;
        for (ModContainer mod : mods) {
            if (!mod.getContainingMod().isPresent() && !"builtin".equals(mod.getMetadata().getType())) {
                n++;
            }
        }
        return n;
    }

    @Override
    public void stopGame() {
        // The game loop ends after this frame; stop() then leaves the world (saved) and closes the window.
        MinecraftClient.getInstance().scheduleStop();
    }
}
