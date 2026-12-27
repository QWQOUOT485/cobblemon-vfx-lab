package com.cobblemonvfx.inferno.mixin;

import irisflare.VfxBridge;
import irisflare.VfxEmitter;
import irisflare.VfxNozzle;
import org.spongepowered.asm.mixin.Mixin;

@Mixin(targets = "irisflare.Iris$Brush", remap = false)
public abstract class BrushMixin implements VfxEmitter {
    @Override
    public VfxNozzle vfx$nozzle() {
        return VfxBridge.nozzleFromBrush(this);
    }
}
