package tw.astra.trace;

import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Coerce;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import tw.astra.observer.Trace;

@Mixin(
    targets = "com.cobblemon.mod.common.battles.interpreter.instructions.DamageInstruction",
    remap = false
)
class DamageProbe {
    @Inject(method = "postActionEffect$lambda$0", at = @At("HEAD"), require = 0, remap = false)
    private static void battlesync$onDamageDispatch(
        @Coerce Object target,
        @Coerce Object arg1,
        @Coerce Object arg2,
        @Coerce Object arg3,
        @Coerce Object arg4,
        @Coerce Object battle,
        @Coerce Object damage,
        @Coerce Object causer,
        CallbackInfoReturnable<Object> cir
    ) {
        try {
            Trace.event(
                "server",
                "damage_dispatch",
                damage,
                "cast", Trace.id(causer),
                "battle", Trace.id(battle),
                "target", Trace.id(target)
            );
        } catch (Throwable ignored) {
        }
    }

    @Inject(
        method = "postActionEffect$lambda$0",
        at = @At(
            value = "INVOKE",
            target = "Lcom/cobblemon/mod/common/api/battles/model/PokemonBattle;sendSidedUpdate$default(Lcom/cobblemon/mod/common/api/battles/model/PokemonBattle;Lcom/cobblemon/mod/common/api/battles/model/actor/BattleActor;Lcom/cobblemon/mod/common/api/net/NetworkPacket;Lcom/cobblemon/mod/common/api/net/NetworkPacket;ZILjava/lang/Object;)V",
            shift = At.Shift.BEFORE
        ),
        require = 0,
        remap = false
    )
    private static void battlesync$onHpSendRequest(
        @Coerce Object target,
        @Coerce Object arg1,
        @Coerce Object arg2,
        @Coerce Object arg3,
        @Coerce Object arg4,
        @Coerce Object battle,
        @Coerce Object damage,
        @Coerce Object causer,
        CallbackInfoReturnable<Object> cir
    ) {
        try {
            Trace.event(
                "server",
                "hp_send_request",
                damage,
                "cast", Trace.id(causer),
                "battle", Trace.id(battle),
                "target", Trace.id(target)
            );
        } catch (Throwable ignored) {
        }
    }

    @Inject(
        method = "postActionEffect$lambda$0$0",
        at = @At(
            value = "INVOKE",
            target = "Lcom/cobblemon/mod/common/pokemon/Pokemon;setCurrentHealth(I)V",
            shift = At.Shift.AFTER
        ),
        require = 0,
        remap = false
    )
    private static void battlesync$onHpWrite0(
        @Coerce Object pokemon,
        CallbackInfoReturnable<Object> cir
    ) {
        try {
            Trace.event("server", "hp_write", pokemon);
        } catch (Throwable ignored) {
        }
    }

    @Inject(
        method = "postActionEffect$lambda$0$1",
        at = @At(
            value = "INVOKE",
            target = "Lcom/cobblemon/mod/common/pokemon/Pokemon;setCurrentHealth(I)V",
            shift = At.Shift.AFTER
        ),
        require = 0,
        remap = false
    )
    private static void battlesync$onHpWrite1(
        @Coerce Object pokemon,
        int arg1,
        int arg2,
        CallbackInfoReturnable<Object> cir
    ) {
        try {
            Trace.event("server", "hp_write", pokemon);
        } catch (Throwable ignored) {
        }
    }
}
