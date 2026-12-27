package com.cobblemonvfx.inferno.mixin;

import irisflare.Slide;
import irisflare.VfxBridge;
import irisflare.VfxPulseAccess;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(targets = "irisflare.Pulse", remap = false)
public abstract class PulseMixin implements VfxPulseAccess {
    @Unique
    private double vfx$infernoTime;

    @Inject(
        method = "<init>(Lirisflare/Slide$Surface;DDDDZLirisflare/Slide$V;I)V",
        at = @At(
            value = "FIELD",
            target = "Lirisflare/Pulse;kind:I",
            opcode = Opcodes.PUTFIELD,
            shift = At.Shift.AFTER
        ),
        remap = false
    )
    private void vfx$captureTime(
        Slide.Surface surface,
        double time,
        double d,
        double start,
        double end,
        boolean lite,
        Slide.V eye,
        int kind,
        CallbackInfo ci
    ) {
        this.vfx$infernoTime = time;
    }

    @Inject(
        method = "play()V",
        at = @At("HEAD"),
        cancellable = true,
        remap = false
    )
    private void vfx$renderInferno(CallbackInfo ci) {
        if (VfxBridge.isFlamethrowerPulse(this)) {
            VfxBridge.renderPulse(this);
            ci.cancel();
        }
    }

    @Override
    public double vfx$infernoTime() {
        return this.vfx$infernoTime;
    }
}
