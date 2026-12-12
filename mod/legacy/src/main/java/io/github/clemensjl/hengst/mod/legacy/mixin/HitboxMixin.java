package io.github.clemensjl.hengst.mod.legacy.mixin;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyCamera;
import net.minecraft.client.render.entity.EntityRenderDispatcher;
import net.minecraft.entity.Entity;
import net.minecraft.util.math.Box;
import net.minecraft.util.math.Vec3d;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;

/**
 * 36 hitbox options on the game's hitboxes (F3+B), 1.8.9 ({@code EntityRenderDispatcher}, verified with javap): the
 * filter skips the {@code renderHitbox} call per entity kind in {@code method_6913} (the entity render method), the
 * colour replaces the white of the box ({@code WorldRenderer.drawBox(Box, r, g, b, a)}, first call), the eye height
 * box (second call) is skipped, and the view line gets a zero view vector, so it runs from the eyes to the eyes (the
 * game draws it with blending off, so a transparent colour would not hide it). None of these allocates.
 */
@Mixin(EntityRenderDispatcher.class)
abstract class HitboxMixin {
    private static final String DRAW_BOX = "Lnet/minecraft/client/render/WorldRenderer;drawBox(Lnet/minecraft/util/math/Box;IIII)V";

    @WrapWithCondition(method = "method_6913", at = @At(value = "INVOKE", target =
            "Lnet/minecraft/client/render/entity/EntityRenderDispatcher;renderHitbox(Lnet/minecraft/entity/Entity;DDDFF)V"),
            require = 1)
    private boolean hengst$filter(EntityRenderDispatcher self, Entity entity, double x, double y, double z, float yaw,
            float tickDelta) {
        if (!HengstLegacyMod.ENABLED) {
            return true;
        }
        return LegacyCamera.hitboxShown(HengstLegacyMod.core(), LegacyCamera.hitboxKind(entity));
    }

    @ModifyArg(method = "renderHitbox", at = @At(value = "INVOKE", target = DRAW_BOX, ordinal = 0), index = 1,
            require = 1)
    private int hengst$red(int vanilla) {
        return channel(16, vanilla);
    }

    @ModifyArg(method = "renderHitbox", at = @At(value = "INVOKE", target = DRAW_BOX, ordinal = 0), index = 2,
            require = 1)
    private int hengst$green(int vanilla) {
        return channel(8, vanilla);
    }

    @ModifyArg(method = "renderHitbox", at = @At(value = "INVOKE", target = DRAW_BOX, ordinal = 0), index = 3,
            require = 1)
    private int hengst$blue(int vanilla) {
        return channel(0, vanilla);
    }

    private static int channel(int shift, int vanilla) {
        if (!HengstLegacyMod.ENABLED) {
            return vanilla;
        }
        return LegacyCamera.hitboxChannel(HengstLegacyMod.core(), shift, vanilla);
    }

    @WrapWithCondition(method = "renderHitbox", at = @At(value = "INVOKE", target = DRAW_BOX, ordinal = 1),
            require = 1)
    private boolean hengst$eyeHeight(Box box, int r, int g, int b, int a) {
        if (!HengstLegacyMod.ENABLED) {
            return true;
        }
        return LegacyCamera.eyeHeightShown(HengstLegacyMod.core());
    }

    @ModifyExpressionValue(method = "renderHitbox", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/entity/Entity;getRotationVector(F)Lnet/minecraft/util/math/Vec3d;"), require = 1)
    private Vec3d hengst$lookLine(Vec3d vanilla) {
        if (!HengstLegacyMod.ENABLED || LegacyCamera.lookLineShown(HengstLegacyMod.core())) {
            return vanilla;
        }
        return LegacyCamera.NO_LOOK;
    }
}
