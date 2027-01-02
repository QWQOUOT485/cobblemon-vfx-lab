package com.cobblemonmegalimit.mixin;

import com.cobblemon.mod.common.battles.runner.graal.GraalShowdownUnbundler;
import com.cobblemonmegalimit.MegaLimitConfig;
import com.cobblemonmegalimit.ShowdownMegaPatcher;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(value = GraalShowdownUnbundler.class, priority = 2000, remap = false)
public class GraalShowdownUnbundlerMixin {
    private static final Logger LOGGER = LoggerFactory.getLogger("CobblemonMegaLimit");

    @Inject(method = "attemptUnbundle()V", at = @At("TAIL"), remap = false)
    private void cobblemonMegaLimit$afterUnbundle(CallbackInfo ci) {
        try {
            ShowdownMegaPatcher.apply(MegaLimitConfig.getMaxMegas());
        } catch (Throwable t) {
            LOGGER.error("Unexpected error while re-applying Showdown Mega limit patch after unbundle", t);
        }
    }
}
