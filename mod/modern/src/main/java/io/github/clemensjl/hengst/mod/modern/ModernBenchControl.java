package io.github.clemensjl.hengst.mod.modern;

import io.github.clemensjl.hengst.mod.common.bench.BenchControl;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import net.fabricmc.loader.api.FabricLoader;
import net.fabricmc.loader.api.ModContainer;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.events.GuiEventListener;
import net.minecraft.client.gui.screens.Overlay;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.gui.screens.worldselection.CreateWorldScreen;
import net.minecraft.client.gui.screens.worldselection.WorldCreationUiState;
import net.minecraft.client.input.MouseButtonInfo;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.network.chat.Component;
import net.minecraft.world.Difficulty;
import com.mojang.blaze3d.systems.RenderSystem;
//? if >=26.1 {
import org.lwjgl.sdl.SDLVideo;
//?}

/**
 * The measuring mode on 1.21.11 and 26.3. Created only with {@code -Dhengst.bench}. Opening a new world goes through
 * the game's own create-world screen (filled in, then its create button pressed), the way Fabric's client gametest
 * creates its worlds; an existing world opens through the game's world-open flow.
 */
final class ModernBenchControl implements BenchControl {
    /**
     * Peaceful, noon, clear, cycles and mob spawning off. Gamerule ids since 1.21.11 (snake case); on 26.3 the time
     * still counts in ticks for {@code time set} and {@code advance_time} stops the clocks.
     */
    static final List<String> COMMANDS = Collections.unmodifiableList(Arrays.asList(
            "difficulty peaceful",
            "time set 6000",
            "gamerule advance_time false",
            "weather clear",
            "gamerule advance_weather false",
            "gamerule spawn_mobs false"));

    @Override
    public boolean titleScreenShown() {
        Minecraft mc = Minecraft.getInstance();
        return ModernPlatform.currentScreen(mc) instanceof TitleScreen && overlay(mc) == null;
    }

    @Override
    public void openOrCreateWorld(String name, long seed) {
        Minecraft mc = Minecraft.getInstance();
        if (mc.getLevelSource().levelExists(name)) {
            mc.createWorldOpenFlows().openWorld(name, () -> setScreen(mc, new TitleScreen()));
            return;
        }
        // Blocks until the world presets are loaded, then shows the screen (its widgets exist after this call).
        CreateWorldScreen.openFresh(mc, () -> setScreen(mc, new TitleScreen()));
        Screen screen = ModernPlatform.currentScreen(mc);
        if (!(screen instanceof CreateWorldScreen)) {
            throw new IllegalStateException("the create world screen did not open, got " + screen);
        }
        CreateWorldScreen create = (CreateWorldScreen) screen;
        WorldCreationUiState ui = create.getUiState();
        ui.setName(name);                                      // also the folder name: unused, so taken as it is
        ui.setSeed(Long.toString(seed));
        ui.setGameMode(WorldCreationUiState.SelectedGameMode.CREATIVE);
        ui.setDifficulty(Difficulty.PEACEFUL);
        ui.setAllowCommands(true);
        String label = Component.translatable("selectWorld.create").getString();
        for (GuiEventListener child : create.children()) {
            if (child instanceof Button && label.equals(((Button) child).getMessage().getString())) {
                ((Button) child).onPress(new MouseButtonInfo(0, 0));
                return;
            }
        }
        throw new IllegalStateException("no '" + label + "' button on the create world screen");
    }

    @Override
    public List<String> setupCommands() {
        return COMMANDS;
    }

    @Override
    public void runServerCommand(String command) {
        LocalPlayer player = Minecraft.getInstance().player;
        if (player != null) {
            player.connection.sendCommand(command);
        }
    }

    @Override
    public void setView(float yaw, float pitch) {
        LocalPlayer player = Minecraft.getInstance().player;
        if (player != null) {
            player.setYRot(yaw);
            player.setXRot(pitch);
        }
    }

    /**
     * On 26.3 the game's own focus flag starts as true and changes only on focus events, so a window that never got
     * the input focus (another window in front) counts as focused there; the window flags of SDL say what the system
     * says. Mods that limit the frame rate of a window in the back (Dynamic FPS: 60 while the pointer is over it)
     * act on the latter, so a run counts only with the real input focus.
     */
    @Override
    public boolean windowFocused() {
        //? if >=26.1 {
        return hasInputFocus(SDLVideo.SDL_GetWindowFlags(Minecraft.getInstance().getWindow().handle()));
        //?} else {
        /*return Minecraft.getInstance().isWindowActive();
        *///?}
    }

    /** {@code SDL_WINDOW_INPUT_FOCUS} (0x200) in SDL3 window flags; the mouse focus (0x400) is not focus. */
    static boolean hasInputFocus(long sdlWindowFlags) {
        return (sdlWindowFlags & 0x200L) != 0;
    }

    @Override
    public boolean playerAlive() {
        LocalPlayer player = Minecraft.getInstance().player;
        return player != null && player.isAlive();
    }

    @Override
    public String glRenderer() {
        //? if >=26.1 {
        return RenderSystem.getDevice().getDeviceInfo().name();
        //?} else {
        /*return RenderSystem.getDevice().getRenderer();
        *///?}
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
        Minecraft.getInstance().stop();
    }

    private static Overlay overlay(Minecraft mc) {
        //? if >=26.1 {
        return mc.gui.overlay();
        //?} else {
        /*return mc.getOverlay();
        *///?}
    }

    private static void setScreen(Minecraft mc, Screen screen) {
        //? if >=26.1 {
        mc.gui.setScreen(screen);
        //?} else {
        /*mc.setScreen(screen);
        *///?}
    }
}
