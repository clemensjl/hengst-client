package io.github.clemensjl.hengst.mod.modern;

import com.mojang.blaze3d.platform.NativeImage;
import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.HitColorTweak;
import io.github.clemensjl.hengst.mod.common.hud.modules.ComboModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.ReachModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.ToggleSprintModule;
import io.github.clemensjl.hengst.mod.modern.mixin.KeyMappingAccessor;
import io.github.clemensjl.hengst.mod.modern.mixin.OverlayTextureAccessor;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.fabricmc.fabric.api.event.player.AttackEntityCallback;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.texture.DynamicTexture;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.EntityHitResult;
import net.minecraft.world.phys.HitResult;
import net.minecraft.world.phys.Vec3;

/**
 * The adapter side of M3 on 1.21.11 and 26.3 and of 13 reach (M4): 12 combo and 13 reach (attacks), 27 hit colour (the overlay texture), 41 toggle sprint
 * and sneak (the game's two keys). The HUD modules 14 and 22 read through {@link ModernItems}.
 *
 * <p>Every entry checks {@link HengstModernMod#ENABLED} and {@link FeatureState#on} first and leaves the game alone
 * while either is false; a failure is a hook failure (logged once, a linkage error switches the mod off). Client thread
 * only; nothing here allocates per tick.
 */
public final class ModernCombat {
    /** The game's hurt texel ({@code OverlayTexture}'s constructor: -1291911168). */
    static final int GAME_TEXEL = 0xB2FF0000;
    /** Rows 0 to 7 of the 16 x 16 overlay texture are the hurt rows ({@code OverlayTexture.RED_OVERLAY_V} is 3). */
    private static final int HURT_ROWS = 8;
    private static final int SIZE = 16;

    private static final DownWriter WRITER = ModernCombat::writeDown;
    static final KeyHold SPRINT = new KeyHold();
    static final KeyHold SNEAK = new KeyHold();
    // The texel last written into the overlay texture; the game's until the hit colour changes it.
    private static int writtenTexel = GAME_TEXEL;
    private static double lastReach = -1.0;

    private ModernCombat() {}

    /** Inside HengstModernMod's hook registration. */
    static void register() {
        // Fabric fires it on the client in MultiPlayerGameMode.attack before the attack packet is sent (verified in
        // fabric-events-interaction-v0 4.1.1 and 5.3.10), and on the server for the integrated server: filtered below.
        AttackEntityCallback.EVENT.register(ModernCombat::onAttackCallback);
        ClientTickEvents.START_CLIENT_TICK.register(ModernCombat::onStartTick);
    }

    private static InteractionResult onAttackCallback(Player player, Level level, InteractionHand hand, Entity entity,
            EntityHitResult hit) {
        if (HengstModernMod.ENABLED && FeatureState.on(ComboModule.NUMBER) && entity != null) {
            attack(HengstModernMod.core(), level.isClientSide(), entity.getId());
        }
        if (HengstModernMod.ENABLED && FeatureState.on(ReachModule.NUMBER) && entity != null) {
            try {
                // The crosshair target the attack came from (the callback's own hit result may be null).
                HitResult target = Minecraft.getInstance().hitResult;
                Vec3 at = target instanceof EntityHitResult && ((EntityHitResult) target).getEntity() == entity
                        ? target.getLocation() : null;
                reach(HengstModernMod.core(), level.isClientSide(), player.getEyePosition(), at);
            } catch (RuntimeException | LinkageError e) {
                HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
            }
        }
        return InteractionResult.PASS;
    }

    /**
     * 13: the distance from the eyes to the point the crosshair hit, for the attack the client sends; ignored on the
     * server side, without a hit point and while the reach display is off. The core checks the range.
     */
    static void reach(HengstCore core, boolean clientSide, Vec3 eye, Vec3 hit) {
        lastReach = -1.0;
        if (!clientSide || hit == null || eye == null || !ModernTweaks.active(ReachModule.NUMBER, core)) {
            return;
        }
        try {
            double d = eye.distanceTo(hit);
            lastReach = d;
            core.onReach(d);
        } catch (RuntimeException | LinkageError e) {
            HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
        }
    }

    /** The distance the last call of {@link #reach} measured, -1 if it measured none (for the tests). */
    static double lastReachForTest() {
        return lastReach;
    }

    /** 12: one attack the client sends; ignored on the server side and while the combo counter is off. */
    static void attack(HengstCore core, boolean clientSide, int entityId) {
        if (!clientSide || !ModernTweaks.active(ComboModule.NUMBER, core)) {
            return;
        }
        try {
            core.onAttack(entityId);
        } catch (RuntimeException | LinkageError e) {
            HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
        }
    }

    /**
     * Start of a client tick, after the game handled this frame's key events and before the player reads its keys:
     * the forced sprint and sneak keys, then the hit colour.
     */
    private static void onStartTick(Minecraft mc) {
        if (!HengstModernMod.ENABLED || mc.options == null) {
            return;
        }
        try {
            HengstCore core = HengstModernMod.core();
            keys(core, mc.options.keySprint, mc.options.keyShift, WRITER);
            hitColour(core, mc);
        } catch (RuntimeException | LinkageError e) {
            HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
        }
    }

    /** Writes the field behind {@code KeyMapping.isDown()} (through the accessor mixin). */
    private static void writeDown(KeyMapping mapping, boolean down) {
        ((KeyMappingAccessor) mapping).hengst$setDown(down);
    }

    /** How a key's down state is written; the accessor in the game, a recorder in the tests. */
    interface DownWriter {
        void write(KeyMapping mapping, boolean down);
    }

    /** 41: holds or releases the game's sprint and sneak keys as the core says. */
    static void keys(HengstCore core, KeyMapping sprint, KeyMapping sneak, DownWriter writer) {
        boolean on = ModernTweaks.active(ToggleSprintModule.NUMBER, core);
        SPRINT.apply(on && core.forceSprintKey(), sprint, writer);
        SNEAK.apply(on && core.forceSneakKey(), sneak, writer);
    }

    /**
     * One forced key. While forced, the key is written down every tick (the game's own key events may have set it up in
     * between). On the tick forcing ends it is written up once; a key the player still holds by hand is down again with
     * the game's next key repeat. A key never forced is never touched.
     */
    static final class KeyHold {
        private boolean forcing;

        void apply(boolean force, KeyMapping mapping, DownWriter writer) {
            if (force) {
                forcing = true;
                writer.write(mapping, true);
            } else if (forcing) {
                forcing = false;
                writer.write(mapping, false);
            }
        }

        boolean forcing() {
            return forcing;
        }
    }

    /** 27: the texel the overlay texture's hurt rows should hold now; the game's while the tweak is off. */
    static int hitTexel(HengstCore core) {
        if (!ModernTweaks.active(HitColorTweak.NUMBER, core)) {
            return GAME_TEXEL;
        }
        return core.hitColorTweak().overlayTexel();
    }

    /** 27: refills and uploads the hurt rows when the wanted texel differs from the written one. */
    private static void hitColour(HengstCore core, Minecraft mc) {
        int texel = hitTexel(core);
        if (texel == writtenTexel || mc.gameRenderer == null) {
            return;
        }
        DynamicTexture texture = ((OverlayTextureAccessor) mc.gameRenderer.overlayTexture()).hengst$texture();
        NativeImage pixels = texture.getPixels();
        if (pixels == null) {
            return;
        }
        for (int y = 0; y < HURT_ROWS; y++) {
            for (int x = 0; x < SIZE; x++) {
                pixels.setPixel(x, y, texel);
            }
        }
        texture.upload();
        writtenTexel = texel;
    }

    /** The texel in the texture now (for the in-game test). */
    static int writtenTexel() {
        return writtenTexel;
    }
}
