package com.cobblemonmegalimit.mixin;

import com.cobblemon.mod.common.Cobblemon;
import com.cobblemon.mod.common.api.storage.party.PlayerPartyStore;
import com.cobblemon.mod.common.api.storage.pc.PCStore;
import com.cobblemon.mod.common.pokemon.Pokemon;
import com.cobblemonmegalimit.MegaLimitConfig;
import com.github.yajatkaul.mega_showdown.config.MegaShowdownConfig;
import com.github.yajatkaul.mega_showdown.gimmick.MegaGimmick;
import net.minecraft.class_3222;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(value = MegaGimmick.class, remap = false)
public class MegaGimmickMixin {
    @Inject(method = "hasMega", at = @At("HEAD"), cancellable = true, remap = false)
    private static void cobblemonMegaLimit$hasMega(class_3222 player, CallbackInfoReturnable<Boolean> cir) {
        if (MegaShowdownConfig.multipleMegas) {
            cir.setReturnValue(false);
            return;
        }
        int limit = MegaLimitConfig.getMaxMegas();
        int count = 0;

        PlayerPartyStore party = Cobblemon.INSTANCE.getStorage().getParty(player);
        for (Pokemon pokemon : party) {
            if (MegaGimmick.isMega(pokemon)) {
                count++;
                if (count >= limit) {
                    cir.setReturnValue(true);
                    return;
                }
            }
        }

        PCStore pc = Cobblemon.INSTANCE.getStorage().getPC(player);
        for (Pokemon pokemon : pc) {
            if (MegaGimmick.isMega(pokemon)) {
                count++;
                if (count >= limit) {
                    cir.setReturnValue(true);
                    return;
                }
            }
        }

        cir.setReturnValue(false);
    }
}
