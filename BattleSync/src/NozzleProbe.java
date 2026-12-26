package tw.astra.trace;

import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Pseudo;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Coerce;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import tw.astra.observer.Trace;

@Pseudo
@Mixin(targets = "irisflare.Nozzle", remap = false)
class NozzleProbe {

    @Shadow
    double launch;

    @Shadow
    double release;

    @Unique
    private boolean battleSync$started;

    @Unique
    private boolean battleSync$launched;

    @Unique
    private boolean battleSync$contacted;

    @Unique
    private boolean battleSync$cut;

    @Inject(method = "update", at = @At("RETURN"), require = 0, remap = false)
    private void battleSync$onUpdate(double now, @Coerce Object fallback, CallbackInfoReturnable<Double> cir) {
        if (this.battleSync$started && this.battleSync$launched && this.battleSync$contacted && this.battleSync$cut) {
            return;
        }
        try {
            String age = null;
            if (!this.battleSync$started) {
                this.battleSync$started = true;
                age = String.valueOf(now);
                Trace.event("client", "fx_start", this, "ageSec", age);
            }
            if (!this.battleSync$launched && this.launch >= 0.0) {
                this.battleSync$launched = true;
                if (age == null) {
                    age = String.valueOf(now);
                }
                Trace.event("client", "fx_launch", this, "ageSec", age);
            }
            if (!this.battleSync$contacted && this.launch >= 0.0 && now - this.launch >= 0.25 - 1e-7 && cir.getReturnValueD() > 0.0) {
                this.battleSync$contacted = true;
                if (age == null) {
                    age = String.valueOf(now);
                }
                Trace.event("client", "fx_contact_cue", this, "ageSec", age);
            }
            if (!this.battleSync$cut && this.release >= 0.0) {
                this.battleSync$cut = true;
                if (age == null) {
                    age = String.valueOf(now);
                }
                Trace.event("client", "fx_cut", this, "ageSec", age);
            }
        } catch (Throwable ignored) {
        }
    }
}
