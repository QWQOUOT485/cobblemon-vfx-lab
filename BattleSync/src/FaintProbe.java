package tw.astra.trace;

import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Coerce;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import tw.astra.observer.Trace;

@Mixin(
    targets = "com.cobblemon.mod.common.battles.interpreter.instructions.FaintInstruction",
    remap = false
)
class FaintProbe {
    @Inject(method = "invoke", at = @At("HEAD"), require = 0, remap = false)
    private void battlesync$onFaintInstruction(
        @Coerce Object battle,
        CallbackInfo ci
    ) {
        try {
            Trace.event("server", "faint_instruction", battle, "battle", Trace.id(battle));
        } catch (Throwable ignored) {
        }
    }
}
