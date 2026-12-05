package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ScoreboardTweak;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyTweaks;
import net.minecraft.client.gui.hud.InGameHud;
import net.minecraft.client.util.Window;
import net.minecraft.scoreboard.ScoreboardObjective;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyArg;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 17: the sidebar. Read in the mapped 1.8.9 sources and checked with javap on the mapped jar:
 * {@code InGameHud.renderScoreboardObjective(ScoreboardObjective, Window)V} draws, per line, the background
 * {@code fill(IIIII)V} (owner InGameHud, three calls: line 0x50000000, title 0x60000000, title rule 0x50000000) and
 * {@code TextRenderer.draw(String, int, int, int)I} three times in bytecode order: name (ordinal 0), score with its red
 * formatting code (ordinal 1), title (ordinal 2). The method has a single return. The transform is pushed at its head
 * and popped at its return; the window parameter gives the scaled size without allocating.
 *
 * <p>While the tweak is off every handler returns after one field and one volatile read, nothing is pushed, and the
 * arguments are passed on unchanged. Sidebar mods that replace this method compete with these injections; with
 * {@code require = 1} such a conflict fails at start.
 */
@Mixin(InGameHud.class)
abstract class ScoreboardMixin {
    @Unique
    private static boolean hengst$pushed;

    @Inject(method = "renderScoreboardObjective", at = @At("HEAD"), require = 1)
    private void hengst$push(ScoreboardObjective objective, Window window, CallbackInfo ci) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(ScoreboardTweak.NUMBER)) {
            return;
        }
        hengst$pushed = LegacyTweaks.pushScoreboard(HengstLegacyMod.core(), window.getWidth(), window.getHeight());
    }

    @Inject(method = "renderScoreboardObjective", at = @At("RETURN"), require = 1)
    private void hengst$pop(ScoreboardObjective objective, Window window, CallbackInfo ci) {
        if (hengst$pushed) {
            hengst$pushed = false;
            LegacyTweaks.popTransform();
        }
    }

    @ModifyArg(method = "renderScoreboardObjective",
            at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/hud/InGameHud;fill(IIIII)V"),
            index = 4, require = 1)
    private int hengst$background(int argb) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(ScoreboardTweak.NUMBER)) {
            return argb;
        }
        return LegacyTweaks.scoreboardBackground(HengstLegacyMod.core(), argb);
    }

    @ModifyArg(method = "renderScoreboardObjective",
            at = @At(value = "INVOKE", target = "Lnet/minecraft/client/font/TextRenderer;draw(Ljava/lang/String;III)I",
                    ordinal = 1),
            index = 0, require = 1)
    private String hengst$score(String text) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(ScoreboardTweak.NUMBER)) {
            return text;
        }
        return LegacyTweaks.scoreText(HengstLegacyMod.core(), text);
    }
}
