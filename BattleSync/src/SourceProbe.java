package tw.astra.trace;

import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Coerce;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import tw.astra.observer.SourceSnapshot;
import tw.astra.observer.Trace;

/**
 * Observes ActionEffects reloads to emit lookup-candidate source snapshots.
 * Never cancels or modifies reload behavior.
 */
@Mixin(targets = "com.cobblemon.mod.common.api.moves.animations.ActionEffects", remap = false)
class SourceProbe {
    @Inject(method = "reload(Lnet/minecraft/class_3300;)V", at = @At("RETURN"), require = 0, remap = false)
    private void battlesync$afterReload(@Coerce Object manager, CallbackInfo ci) {
        try {
            SourceSnapshot.record(this, manager);
        } catch (Throwable ignored) {
            // Keep observation failures completely isolated from game reload.
        }
    }
}
