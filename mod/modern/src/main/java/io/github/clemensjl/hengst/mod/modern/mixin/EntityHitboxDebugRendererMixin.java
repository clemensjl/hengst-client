package io.github.clemensjl.hengst.mod.modern.mixin;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernCamera;
import net.minecraft.client.renderer.debug.EntityHitboxDebugRenderer;
import net.minecraft.world.entity.Entity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;

/**
 * 36 hitbox options on the game's hitbox gizmos (F3+B), 1.21.11 and 26.3 alike ({@code showHitboxes(Entity, float,
 * boolean)}, verified with javap on both): the filter skips the whole call per entity kind in {@code emitGizmos}
 * (client and server copy of an entity alike), the colour replaces the main box's stroke and its centre point, the eye
 * height box is skipped through the {@code instanceof LivingEntity} test that guards it, and the view arrow gets a
 * transparent colour (the arrow multiplies its colour's alpha). None of these allocates.
 */
@Mixin(EntityHitboxDebugRenderer.class)
abstract class EntityHitboxDebugRendererMixin {
    @WrapWithCondition(method = "emitGizmos", at = @At(value = "INVOKE", target =
            "Lnet/minecraft/client/renderer/debug/EntityHitboxDebugRenderer;showHitboxes(Lnet/minecraft/world/entity/Entity;FZ)V"),
            require = 1)
    private boolean hengst$filter(EntityHitboxDebugRenderer self, Entity entity, float partialTicks, boolean server) {
        if (!HengstModernMod.ENABLED) {
            return true;
        }
        return ModernCamera.hitboxShown(HengstModernMod.core(), ModernCamera.hitboxKind(entity));
    }

    @ModifyArg(method = "showHitboxes", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/gizmos/GizmoStyle;stroke(I)Lnet/minecraft/gizmos/GizmoStyle;", ordinal = 0),
            require = 1)
    private int hengst$boxColour(int vanilla) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        return ModernCamera.hitboxColor(HengstModernMod.core(), vanilla);
    }

    @ModifyArg(method = "showHitboxes", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/gizmos/Gizmos;point(Lnet/minecraft/world/phys/Vec3;IF)Lnet/minecraft/gizmos/GizmoProperties;",
            ordinal = 0), index = 1, require = 1)
    private int hengst$pointColour(int vanilla) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        return ModernCamera.hitboxColor(HengstModernMod.core(), vanilla);
    }

    @ModifyExpressionValue(method = "showHitboxes", at = @At(value = "CONSTANT",
            args = "classValue=net/minecraft/world/entity/LivingEntity"), require = 1)
    private boolean hengst$eyeHeight(boolean living) {
        if (!living || !HengstModernMod.ENABLED) {
            return living;
        }
        return ModernCamera.eyeHeightShown(HengstModernMod.core());
    }

    @ModifyArg(method = "showHitboxes", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/gizmos/Gizmos;arrow(Lnet/minecraft/world/phys/Vec3;Lnet/minecraft/world/phys/Vec3;I)Lnet/minecraft/gizmos/GizmoProperties;",
            ordinal = 0), index = 2, require = 1)
    private int hengst$lookLine(int vanilla) {
        if (!HengstModernMod.ENABLED || ModernCamera.lookLineShown(HengstModernMod.core())) {
            return vanilla;
        }
        return 0;
    }
}
