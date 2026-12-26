package tw.astra.trace;

import java.lang.reflect.Field;
import java.util.Map;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Coerce;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import tw.astra.observer.Trace;

@Mixin(
    targets = "com.cobblemon.mod.common.battles.interpreter.instructions.MoveInstruction",
    remap = false
)
class MoveProbe {
    @Unique
    private static volatile Object battlesync$actionEffectsInstance;

    @Inject(method = "invoke$lambda$1", at = @At("HEAD"), require = 0, remap = false)
    private static void battlesync$onCast(
        @Coerce Object move,
        @Coerce Object battle,
        @Coerce Object target,
        @Coerce Object effect,
        @Coerce Object timeline,
        CallbackInfoReturnable<Object> cir
    ) {
        try {
            String moveName = battlesync$validateIdentifier(Trace.call(Trace.call(move, "getMove"), "getName"));
            String selected = battlesync$findSelectedActionKey(timeline);
            Trace.event(
                "server",
                "cast",
                move,
                "battle", Trace.id(battle),
                "move", moveName,
                "target", Trace.id(target),
                "key", selected,
                "timeline", Trace.id(timeline)
            );
        } catch (Throwable ignored) {
        }
    }

    @Inject(method = "invoke$lambda$1$21", at = @At("RETURN"), require = 0, remap = false)
    private static void battlesync$onEffectsPass(
        @Coerce Object move,
        CallbackInfoReturnable<Boolean> cir
    ) {
        try {
            if (cir != null && cir.getReturnValueZ()) {
                Trace.event("server", "effects_pass", move);
            }
        } catch (Throwable ignored) {
        }
    }

    @Unique
    private static String battlesync$validateIdentifier(Object value) {
        if (!(value instanceof String s) || s.isEmpty() || s.length() > 64) {
            return "unknown";
        }
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            boolean ok = (c >= 'a' && c <= 'z')
                || (c >= 'A' && c <= 'Z')
                || (c >= '0' && c <= '9')
                || c == '_' || c == '-' || c == ':' || c == '.';
            if (!ok) {
                return "unknown";
            }
        }
        return s;
    }

    @Unique
    private static String battlesync$findSelectedActionKey(Object timeline) {
        if (timeline == null) {
            return "unknown";
        }
        try {
            Object instance = battlesync$actionEffectsInstance;
            if (instance == null) {
                Class<?> cls = Class.forName("com.cobblemon.mod.common.api.moves.animations.ActionEffects");
                Field field = cls.getField("INSTANCE");
                instance = field.get(null);
                if (instance != null) {
                    battlesync$actionEffectsInstance = instance;
                }
            }
            if (instance == null) {
                return "unknown";
            }
            Object rawMap = Trace.call(instance, "getActionEffects");
            if (!(rawMap instanceof Map<?, ?> map)) {
                return "unknown";
            }
            for (Map.Entry<?, ?> entry : map.entrySet()) {
                if (entry.getValue() == timeline) {
                    return battlesync$validateActionKey(entry.getKey());
                }
            }
        } catch (Throwable ignored) {
            return "unknown";
        }
        return "unknown";
    }

    @Unique
    private static String battlesync$validateActionKey(Object key) {
        if (key == null) {
            return "unknown";
        }
        String s = key.toString();
        if (s == null || s.isEmpty() || s.length() > 128) {
            return "unknown";
        }
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            boolean ok = (c >= 'a' && c <= 'z')
                || (c >= 'A' && c <= 'Z')
                || (c >= '0' && c <= '9')
                || c == '_' || c == '-' || c == ':' || c == '.' || c == '/';
            if (!ok) {
                return "unknown";
            }
        }
        return s;
    }
}
