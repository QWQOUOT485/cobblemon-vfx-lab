package tw.astra.trace;

import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Coerce;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import tw.astra.observer.Trace;

@Mixin(targets = "com.cobblemon.mod.common.client.net.battle.BattleHealthChangeHandler", remap = false)
class PacketProbe {

    @Inject(
        method = "handle(Lcom/cobblemon/mod/common/net/messages/client/battle/BattleHealthChangePacket;Lnet/minecraft/class_310;)V",
        at = @At("HEAD"),
        require = 0,
        remap = false
    )
    private void battleSync$onHandleHead(@Coerce Object packet, @Coerce Object client, CallbackInfo ci) {
        try {
            String slot = battleSync$sanitizeSlot(Trace.call(packet, "getPnx"));
            Trace.event("client", "hp_handle", packet, "slot", slot);
        } catch (Throwable ignored) {
        }
    }

    @Inject(
        method = "handle(Lcom/cobblemon/mod/common/net/messages/client/battle/BattleHealthChangePacket;Lnet/minecraft/class_310;)V",
        at = @At(
            value = "INVOKE",
            target = "Ljava/util/concurrent/ConcurrentLinkedQueue;add(Ljava/lang/Object;)Z",
            shift = At.Shift.AFTER
        ),
        require = 0,
        remap = false
    )
    private void battleSync$onQueueAdd(@Coerce Object packet, @Coerce Object client, CallbackInfo ci) {
        try {
            Trace.event("client", "hp_queued", packet);
        } catch (Throwable ignored) {
        }
    }

    @Unique
    private static String battleSync$sanitizeSlot(Object raw) {
        if (!(raw instanceof String slot)) {
            return "unknown";
        }
        int len = slot.length();
        if (len < 2 || slot.charAt(0) != 'p') {
            return "unknown";
        }
        int i = 1;
        while (i < len && slot.charAt(i) >= '0' && slot.charAt(i) <= '9') {
            i++;
        }
        if (i == 1) {
            return "unknown";
        }
        if (i == len) {
            return slot;
        }
        if (i == len - 1 && slot.charAt(i) >= 'a' && slot.charAt(i) <= 'z') {
            return slot;
        }
        return "unknown";
    }
}
