package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.BossBarTweak;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyTweaks;
import net.minecraft.client.gui.hud.InGameHud;
import net.minecraft.entity.boss.BossBar;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 18: the boss bar. Read in the mapped 1.8.9 sources and checked with javap: {@code InGameHud.renderBossBar()V} draws
 * only while {@code BossBar.name != null && BossBar.framesToLive > 0} and counts {@code framesToLive} down by one per
 * call (the bar disappears when the server stops refreshing it); two returns in the bytecode. Hidden: the method is
 * cancelled and the count-down done here with the same condition, so the bar still expires as in vanilla. Shown: the
 * transform is pushed at the head and popped at every return.
 *
 * <p>While the tweak is off both handlers return after one field and one volatile read (the pop handler after one
 * field read) and the game's method runs as it is.
 */
@Mixin(InGameHud.class)
abstract class BossBarMixin {
    @Unique
    private static boolean hengst$pushed;

    @Inject(method = "renderBossBar", at = @At("HEAD"), cancellable = true, require = 1)
    private void hengst$head(CallbackInfo ci) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(BossBarTweak.NUMBER)) {
            return;
        }
        if (LegacyTweaks.bossBarHidden(HengstLegacyMod.core())) {
            if (BossBar.name != null && BossBar.framesToLive > 0) {
                BossBar.framesToLive--;
            }
            ci.cancel();
            return;
        }
        hengst$pushed = LegacyTweaks.pushBossBar(HengstLegacyMod.core());
    }

    @Inject(method = "renderBossBar", at = @At("RETURN"), require = 1)
    private void hengst$pop(CallbackInfo ci) {
        if (hengst$pushed) {
            hengst$pushed = false;
            LegacyTweaks.popTransform();
        }
    }
}
