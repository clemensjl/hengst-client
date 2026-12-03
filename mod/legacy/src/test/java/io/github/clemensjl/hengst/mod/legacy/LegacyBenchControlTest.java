package io.github.clemensjl.hengst.mod.legacy;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;

import io.github.clemensjl.hengst.mod.common.bench.BenchRun;
import java.lang.reflect.Proxy;
import java.util.Arrays;
import java.util.Optional;
import net.fabricmc.loader.api.ModContainer;
import net.fabricmc.loader.api.metadata.ModMetadata;
import org.junit.jupiter.api.Test;

class LegacyBenchControlTest {
    @Test
    void setupCommandsUseThe189GameruleIds() {
        assertEquals(Arrays.asList("difficulty peaceful", "time set 6000", "gamerule doDaylightCycle false",
                "weather clear 1000000", "gamerule doMobSpawning false",
                "achievement give achievement.openInventory"), new LegacyBenchControl().setupCommands());
    }

    @Test
    void theMeasuringModeIsOffWithoutTheProperty() {
        assertFalse(BenchRun.ACTIVE, "the tests run without -Dhengst.bench");
    }

    @Test
    void onlyTopLevelModsThatAreNotBuiltInCount() {
        ModContainer game = mod("builtin", null);
        ModContainer hengst = mod("fabric", null);
        ModContainer api = mod("fabric", null);
        ModContainer nested = mod("fabric", api);
        assertEquals(2, LegacyBenchControl.topLevelMods(Arrays.asList(game, hengst, api, nested)));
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
