package com.cobblemonvfx.inferno.mixin;

import com.cobblemon.mod.common.entity.pokemon.PokemonEntity;
import irisflare.VfxBridge;
import irisflare.VfxNozzle;
import irisflare.VfxShotAccess;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(targets = "irisflare.Iris$Shot", remap = false)
public abstract class ShotMixin implements VfxShotAccess {
    @Unique
    private VfxNozzle vfx$pose;

    @Inject(
        method = "point(Lcom/cobblemon/mod/common/entity/pokemon/PokemonEntity;Lcom/cobblemon/mod/common/entity/pokemon/PokemonEntity;)V",
        at = @At("RETURN"),
        remap = false
    )
    private void vfx$bindCaster(PokemonEntity caster, PokemonEntity target, CallbackInfo ci) {
        this.vfx$pose = VfxBridge.bindFromShot(this, caster);
    }

    @Override
    public VfxNozzle vfx$getPose() {
        return this.vfx$pose;
    }
}
