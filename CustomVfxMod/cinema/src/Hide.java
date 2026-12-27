package com.cobblemonvfx.cinema.mixin;

import com.cobblemonvfx.cinema.Scene;
import com.cobblemonvfx.cinema.Studio;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(targets = "com.cobblemon.mod.common.client.render.pokemon.PokemonRenderer", remap = false)
abstract class NameMixin {
    @Inject(
        method = "renderNameTag(Lcom/cobblemon/mod/common/entity/pokemon/PokemonEntity;Lnet/minecraft/class_2561;Lnet/minecraft/class_4587;Lnet/minecraft/class_4597;IF)V",
        at = @At("HEAD"),
        cancellable = true,
        remap = false
    )
    private void cobblemonvfx$cancelNameTag(CallbackInfo ci) {
        if (Scene.locked() || Studio.active()) {
            ci.cancel();
        }
    }
}

@Mixin(targets = "net.minecraft.class_374", remap = false)
abstract class ToastMixin {
    @Inject(
        method = "method_1996(Lnet/minecraft/class_332;)V",
        at = @At("HEAD"),
        cancellable = true,
        remap = false
    )
    private void cobblemonvfx$cancelToast(CallbackInfo ci) {
        if (Scene.locked() || Studio.active()) {
            ci.cancel();
        }
    }
}

@Mixin(targets = "net.minecraft.class_310", remap = false)
abstract class CloseMixin {
    @Inject(
        method = "close()V",
        at = @At("HEAD"),
        require = 0,
        remap = false
    )
    private void cobblemonvfx$close(CallbackInfo ci) {
        Scene.close();
    }
}
