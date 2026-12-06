package io.github.clemensjl.hengst.mod.modern.mixin;

import io.github.clemensjl.hengst.mod.common.chat.NickHiderTweak;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernChat;
import net.minecraft.client.renderer.entity.EntityRenderer;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.Entity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * 47: the nick on the own nametag. Read in the mapped classes of both nodes: {@code EntityRenderer.getNameTag(Entity)}
 * gives the text the nametag draws (26.3 from {@code extractNameTags}, 1.21.11 when the render state is filled); no
 * subclass overrides it. Only the own player's text changes, and only on the client's screen.
 */
@Mixin(EntityRenderer.class)
abstract class EntityRendererMixin {
    @Inject(method = "getNameTag(Lnet/minecraft/world/entity/Entity;)Lnet/minecraft/network/chat/Component;",
            at = @At("RETURN"), cancellable = true, require = 1)
    private void hengst$nick(Entity entity, CallbackInfoReturnable<Component> cir) {
        if (!HengstModernMod.ENABLED || !FeatureState.on(NickHiderTweak.NUMBER)) {
            return;
        }
        Component shown = cir.getReturnValue();
        Component out = ModernChat.onNameTag(entity, shown);
        if (out != shown) {
            cir.setReturnValue(out);
        }
    }
}
