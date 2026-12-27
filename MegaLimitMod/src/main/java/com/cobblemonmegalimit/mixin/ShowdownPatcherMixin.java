package com.cobblemonmegalimit.mixin;

import com.cobblemonmegalimit.MegaLimitConfig;
import com.cobblemonmegalimit.ShowdownMegaPatcher;
import com.github.yajatkaul.mega_showdown.utils.ShowdownPatcher;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(value = ShowdownPatcher.class, remap = false)
public class ShowdownPatcherMixin {
    private static final Logger LOGGER = LoggerFactory.getLogger("CobblemonMegaLimit");

    @Inject(method = "patch", at = @At("RETURN"), remap = false)
    private static void cobblemonMegaLimit$afterPatch(CallbackInfo ci) {
        try {
            ShowdownMegaPatcher.apply(MegaLimitConfig.getMaxMegas());
        } catch (Throwable t) {
            LOGGER.error("Unexpected error while applying Showdown Mega limit patch", t);
        }
    }
}
