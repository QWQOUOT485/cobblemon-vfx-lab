package tw.astra.trace;

import java.util.Objects;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Coerce;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import tw.astra.observer.Trace;

@Mixin(targets = "com.cobblemon.mod.common.client.battle.animations.HealthChangeAnimation", remap = false)
class HealthProbe {

    @Unique
    private boolean battleSync$started;

    @Unique
    private boolean battleSync$firstHpLogged;

    @Unique
    private boolean battleSync$hasBeforeHp;

    @Unique
    private Object battleSync$battlePokemon;

    @Unique
    private Object battleSync$beforeHp;

    @Unique
    private String battleSync$slot;

    @Inject(method = "invoke", at = @At("HEAD"), require = 0, remap = false)
    private void battleSync$onInvokeHead(@Coerce Object active, float dt, CallbackInfoReturnable<Boolean> cir) {
        if (this.battleSync$started && this.battleSync$firstHpLogged) {
            return;
        }
        try {
            if (!this.battleSync$started) {
                this.battleSync$started = true;
                String slot = battleSync$resolveSlot(active);
                Trace.event("client", "hp_animation_start", this, "slot", slot);
            }
            if (!this.battleSync$firstHpLogged) {
                Object battlePokemon = Trace.call(active, "getBattlePokemon");
                Object hpBefore = battlePokemon == null ? null : Trace.call(battlePokemon, "getHpValue");
                this.battleSync$battlePokemon = battlePokemon;
                this.battleSync$beforeHp = hpBefore;
                this.battleSync$hasBeforeHp = hpBefore != null;
            }
        } catch (Throwable ignored) {
            this.battleSync$hasBeforeHp = false;
            this.battleSync$battlePokemon = null;
            this.battleSync$beforeHp = null;
        }
    }

    @Inject(method = "invoke", at = @At("RETURN"), require = 0, remap = false)
    private void battleSync$onInvokeReturn(@Coerce Object active, float dt, CallbackInfoReturnable<Boolean> cir) {
        if (this.battleSync$firstHpLogged || !this.battleSync$hasBeforeHp) {
            return;
        }
        Object battlePokemon = this.battleSync$battlePokemon;
        Object hpBefore = this.battleSync$beforeHp;
        this.battleSync$hasBeforeHp = false;
        this.battleSync$battlePokemon = null;
        this.battleSync$beforeHp = null;
        try {
            if (battlePokemon == null || hpBefore == null) {
                return;
            }
            Object hpAfter = Trace.call(battlePokemon, "getHpValue");
            if (hpAfter == null) {
                return;
            }
            boolean changed;
            if (hpBefore instanceof Number beforeNum && hpAfter instanceof Number afterNum) {
                changed = Double.compare(beforeNum.doubleValue(), afterNum.doubleValue()) != 0;
            } else {
                changed = !Objects.equals(hpBefore, hpAfter);
            }
            if (changed) {
                this.battleSync$firstHpLogged = true;
                String slot = battleSync$resolveSlot(active);
                this.battleSync$slot = null;
                Trace.event("client", "hp_first", this, "slot", slot);
            }
        } catch (Throwable ignored) {
        }
    }

    @Unique
    private String battleSync$resolveSlot(Object active) {
        if (this.battleSync$slot == null) {
            this.battleSync$slot = battleSync$sanitizeSlot(Trace.call(active, "getPNX"));
        }
        return this.battleSync$slot;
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
