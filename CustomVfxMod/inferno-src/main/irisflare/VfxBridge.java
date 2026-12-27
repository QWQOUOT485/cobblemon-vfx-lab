package irisflare;

import com.cobblemon.mod.common.entity.pokemon.PokemonEntity;
import java.lang.reflect.Field;

/** Public bridge in package `irisflare` so isolated Mixin classes avoid @Shadowing private/package-private fields. */
public final class VfxBridge {
    private static volatile Field brushShotField;
    private VfxBridge() {}

    public static VfxNozzle bindFromShot(Object shotObj, PokemonEntity caster) {
        if (!(shotObj instanceof Iris.Shot shot)) return null;
        return VfxLivePose.bind(shot.kind, caster, shot.x, shot.y, shot.z, shot.dx, shot.dz, shot.size);
    }

    public static VfxNozzle nozzleFromBrush(Object brushObj) {
        if (brushObj == null) return null;
        try {
            Field f = brushShotField;
            if (f == null) {
                f = brushObj.getClass().getDeclaredField("shot");
                f.setAccessible(true);
                brushShotField = f;
            }
            Object shot = f.get(brushObj);
            if (shot instanceof VfxShotAccess acc) {
                return acc.vfx$getPose();
            }
        } catch (ReflectiveOperationException e) {
            return null;
        }
        return null;
    }

    public static boolean isFlamethrowerPulse(Object pulseObj) {
        return pulseObj instanceof Pulse p && p.kind == 0;
    }

    public static void renderPulse(Object pulseObj) {
        if (pulseObj instanceof Pulse p) {
            VfxInferno.render(p);
        }
    }
}
