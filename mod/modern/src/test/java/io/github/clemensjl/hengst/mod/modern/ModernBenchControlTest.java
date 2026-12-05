package io.github.clemensjl.hengst.mod.modern;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.bench.BenchRun;
import java.lang.reflect.Proxy;
import java.util.Arrays;
import java.util.Optional;
import net.fabricmc.loader.api.ModContainer;
import net.fabricmc.loader.api.metadata.ModMetadata;
import org.junit.jupiter.api.Test;

class ModernBenchControlTest {
    @Test
    void setupCommandsUseTheGameruleIdsOfThisVersion() {
        assertEquals(Arrays.asList("difficulty peaceful", "time set 6000", "gamerule advance_time false",
                "weather clear", "gamerule advance_weather false", "gamerule spawn_mobs false"),
                new ModernBenchControl().setupCommands());
    }

    @Test
    void theMeasuringModeIsOffWithoutTheProperty() {
        assertFalse(BenchRun.ACTIVE, "the tests run without -Dhengst.bench");
    }

    @Test
    void focusIsTheWindowsInputFocusNotTheMouseOver() {
        // SDL3 window flags: 0x200 input focus, 0x400 mouse focus (the pointer is over the window).
        assertTrue(ModernBenchControl.hasInputFocus(0x200L));
        assertTrue(ModernBenchControl.hasInputFocus(0x200L | 0x400L));
        assertFalse(ModernBenchControl.hasInputFocus(0x400L), "the pointer over a window in the back");
        assertFalse(ModernBenchControl.hasInputFocus(0L));
    }

    @Test
    void onlyTopLevelModsThatAreNotBuiltInCount() {
        ModContainer game = mod("builtin", null);
        ModContainer hengst = mod("fabric", null);
        ModContainer api = mod("fabric", null);
        ModContainer nested = mod("fabric", api);
        assertEquals(2, ModernBenchControl.topLevelMods(Arrays.asList(game, hengst, api, nested)));
    }

    private static ModContainer mod(String type, ModContainer parent) {
        ModMetadata meta = (ModMetadata) Proxy.newProxyInstance(ModMetadata.class.getClassLoader(),
                new Class<?>[] {ModMetadata.class}, (p, m, a) -> {
                    if (m.getName().equals("getType")) {
                        return type;
                    }
                    throw new UnsupportedOperationException(m.getName());
                });
        return (ModContainer) Proxy.newProxyInstance(ModContainer.class.getClassLoader(),
                new Class<?>[] {ModContainer.class}, (p, m, a) -> {
                    switch (m.getName()) {
                        case "getMetadata":
                            return meta;
                        case "getContainingMod":
                            return Optional.ofNullable(parent);
                        default:
                            throw new UnsupportedOperationException(m.getName());
                    }
                });
    }
}
