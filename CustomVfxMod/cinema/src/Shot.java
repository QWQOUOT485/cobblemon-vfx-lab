package com.cobblemonvfx.cinema;

import net.minecraft.*;
import com.cobblemon.mod.common.entity.pokemon.PokemonEntity;

import com.cobblemon.mod.common.api.pokemon.evolution.EvolutionDisplay;
import com.cobblemon.mod.common.client.render.models.blockbench.FloatingState;
import com.cobblemon.mod.common.client.render.models.blockbench.repository.VaryingModelRepository;
import com.cobblemon.mod.common.pokemon.*;

final class Shot {
    private static boolean revealed;
    private record Bounds(double height, double width, double scale, double span) {
        double safeDistance(double tanV, double aspect) {
            double safeTan = Math.max(tanV, 1.0e-4);
            double safeAspect = Math.max(aspect, 1.0e-4);
            double optical = Math.max(span * 1.63 * Math.max(1.0, 1.777 / safeAspect), height * 1.46 + width * 0.23) * 0.70 / safeTan;
            double r = width / Math.sqrt(2.0);
            double depth = Math.hypot(r, height / 2.0);
            double vertical = Math.min(depth, height / 2.0 + Math.sin(0.41) * r);
            double guard = depth + Math.max(vertical, r / safeAspect) / (0.80 * safeTan);
            return Math.max(optical, guard);
        }
    }

    private static Bounds before, after;

    static double shellRadius(double size) {
        double diameter = before == null ? size : Math.max(size, Math.min(2.0 * size, before.span()));
        return Math.max(1.16, Math.max(0.68 * diameter, size * 0.76));
    }

    static void prepare(Pokemon p, EvolutionDisplay display) {
        before = null;
        after = null;
        if (p == null || display == null) {
            return;
        }
        try {
            double effective = p.getEffectiveScale();
            if (!Double.isFinite(effective) || effective <= 0.0) {
                effective = 1.0;
            }
            java.util.Set<String> beforeAspects = p.getAspects();
            before = measure(p.getForm(), p.getSpecies(), beforeAspects, effective);

            Species afterSpecies = display.getSpecies();
            java.util.Set<String> afterAspects = display.getAspects();
            java.util.Set<String> safeAfterAspects = afterAspects == null ? java.util.Set.of() : afterAspects;
            after = measure(afterSpecies.getForm(safeAfterAspects), afterSpecies, safeAfterAspects, effective);
        } catch (RuntimeException | LinkageError e) {
            before = null;
            after = null;
        }
        if (Boolean.getBoolean("pearl.lab")) {
            System.out.println("Shot.prepare before=" + before + " after=" + after);
        }
    }

    private static Bounds measure(FormData form, Species species, java.util.Set<String> aspects, double effective) {
        var hitbox = form.getHitbox();
        // PokemonEntity scales form dimensions by BOTH the form and individual factors.
        double scale = form.getBaseScale() * effective;
        double width = hitbox.comp_2185() * scale;
        double height = hitbox.comp_2186() * scale;
        double span = width;
        try {
            FloatingState state = new FloatingState();
            state.setCurrentAspects(aspects == null ? java.util.Set.of() : aspects);
            var model = VaryingModelRepository.INSTANCE.getPoser(species.getResourceIdentifier(), state);
            if (model != null) {
                double profile = model.getProfileScale();
                if (Double.isFinite(profile) && profile > 0.0) {
                    profile = clamp(profile, 0.06, 8.0);
                    double candidate = scale / profile;
                    if (Double.isFinite(candidate) && candidate > 0.0) {
                        span = candidate;
                    }
                }
            }
        } catch (RuntimeException | LinkageError ignored) {
            span = width;
        }
        return new Bounds(height, width, scale, span);
    }

    private static boolean init;
    private static long serial;
    private static int side = 1;
    private static long lastMs;
    private static double h;
    private static double w;
    private static double baseYaw;
    private static double ax;
    private static double ay;
    private static double az;

    static double[] pose(class_4184 cam, PokemonEntity entity, float partial, Director director, long nowMs) {
        if (cam == null || entity == null || director == null) {
            return null;
        }
        class_310 mc = class_310.method_1551();
        if (mc == null || mc.field_1687 == null || mc.field_1690 == null || mc.method_22683() == null) {
            return null;
        }
        class_243 orig = cam.method_19326();
        class_243 pos = entity.method_30950(partial);
        if (orig == null || pos == null) {
            return null;
        }

        double age = director.age(nowMs);
        double blend = clamp(director.blend(nowMs), 0.0, 1.0);
        double eh = Math.max(0.25, entity.method_17682());
        double ew = Math.max(0.25, entity.method_17681());
        long s = director.serial();
        boolean newShot = !init || s != serial;
        boolean showAfter = (!newShot && revealed) || Cue.triggered() || age >= 10.12;
        boolean firstReveal = !newShot && showAfter && !revealed;
        Bounds b = showAfter ? after : before;
        double sc = 1.0;
        double bSpan = Math.max(eh, ew);
        if (b != null) {
            eh = Math.max(0.25, b.height());
            ew = Math.max(0.25, b.width());
            sc = b.scale() > 0.0 ? b.scale() : 1.0;
            bSpan = b.span() > 0.0 ? b.span() : Math.max(eh, ew);
        }
        double rf = riseFactor(age);

        if (newShot) {
            init = true;
            serial = s;
            revealed = showAfter;
            side = 1;
            lastMs = nowMs;
            h = eh;
            w = ew;
            baseYaw = Math.toRadians(entity.method_36454());
            double rOff = rf * 1.25 * sc * clamp(h, 1.0, 1.2);
            ax = pos.method_10216();
            ay = pos.method_10214() + h * 0.5 + rOff;
            az = pos.method_10215();
        } else if (firstReveal) {
            revealed = true;
            lastMs = nowMs;
            h = eh;
            w = ew;
            double rOff = rf * 1.25 * sc * clamp(h, 1.0, 1.2);
            ax = pos.method_10216();
            ay = pos.method_10214() + h * 0.5 + rOff;
            az = pos.method_10215();
        } else {
            double dt = clamp((nowMs - lastMs) * 0.001, 0.0, 0.1);
            lastMs = nowMs;
            double ks = 1.0 - Math.exp(-5.0 * dt);
            h += (eh - h) * ks;
            w += (ew - w) * ks;
            double rOff = rf * 1.25 * sc * clamp(h, 1.0, 1.2);
            class_243 aimT = pos.method_1031(0.0, h * 0.5 + rOff, 0.0);
            class_243 aimC = pos.method_1031(ax - pos.method_10216(), ay - pos.method_10214(), az - pos.method_10215());
            double aimRate = (age >= 10.33 && age < 10.9) ? 24.0 : 10.0;
            double ka = aimC.method_1022(aimT) > 6.0 ? 1.0 : 1.0 - Math.exp(-aimRate * dt);
            ax += (aimT.method_10216() - ax) * ka;
            ay += (aimT.method_10214() - ay) * ka;
            az += (aimT.method_10215() - az) * ka;
        }

        class_243 aim = pos.method_1031(ax - pos.method_10216(), ay - pos.method_10214(), az - pos.method_10215());
        Integer fovVal = mc.field_1690.method_41808().method_41753();
        double fov = Math.toRadians(clamp(fovVal == null ? 70.0 : fovVal, 30.0, 110.0));
        int winW = Math.max(1, mc.method_22683().method_4480());
        int winH = Math.max(1, mc.method_22683().method_4507());
        double aspect = Math.max(0.5, (double) winW / winH);
        double tanV = Math.tan(fov * 0.5);
        double tanH = tanV * aspect;

        double span = 1.08 + .92 * ss(clamp((age - 1.0) / 4.0, 0, 1)) * (1 - ss(clamp((age - 10.35) / .8, 0, 1)));
        double fit = Math.max(
            Math.max(span, h * 0.72) / (tanV * 0.78),
            Math.max(span, w * 0.75) / (tanH * 0.78)
        ) + w * 0.45;
        double dolly = 1.0 - 0.14 * ss(clamp(age / 10.0, 0.0, 1.0));
        double rAge = age - 10.0;
        double safeD = b != null ? Math.max(0.0, b.safeDistance(tanV, aspect)) : 0.0;
        double preDolly = 0.0;
        if (!showAfter && before != null && after != null) {
            double bSafe = before.safeDistance(tanV, aspect);
            double aSafe = after.safeDistance(tanV, aspect);
            if (bSafe > 0.0 && aSafe > bSafe * 1.35) {
                double sizeT = clamp((aSafe / bSafe - 1.35) / 1.15, 0.0, 1.0);
                preDolly = 0.12 * sizeT * ss(clamp((age - 9.35) / 0.65, 0.0, 1.0));
            }
        }
        double recoil = (!Boolean.getBoolean("pearl.fixed") && Scene.fullImpact() && rAge > 0.0) ? 0.12 * (rAge * 6.0) * Math.exp(1.0 - rAge * 6.0) : 0.0;
        double dist = fit * (dolly + recoil);
        double liftFloor = (!showAfter && rf > 0.0) ? 2.95 * sc * rf * 0.70 / tanV : 0.0;
        if (!showAfter && rf > 0.0 && Math.max(h, w) >= 1.55) {
            liftFloor = Math.max(liftFloor, 3.7 * shellRadius(Math.max(h, w)) * rf * 0.70 / tanV);
        }
        double minFloor = showAfter
            ? safeD * (1.0 + 0.15 * (1.0 - ss(clamp((rAge - 0.55) / 0.45, 0.0, 1.0))))
            : Math.max(safeD, liftFloor);
        if (minFloor > dist) {
            dist = minFloor;
        }
        dist *= (1.0 + preDolly);
        double orbit = Boolean.getBoolean("pearl.fixed") ? 0.0 : director.orbit(nowMs);
        boolean beforeLong = before != null && before.span() > Math.max(0.25, before.height()) * 1.5;
        boolean elongated = b != null && bSpan > eh * 1.5;
        double sideAng = 0.51;
        if (elongated && !Boolean.getBoolean("pearl.fixed")) {
            double easeT = showAfter
                ? (beforeLong ? 1.0 : ss(clamp(rAge / 0.8, 0.0, 1.0)))
                : ss(clamp(age / 1.0, 0.0, 1.0));
            sideAng = lerp(0.51, 0.85, easeT);
        }
        double el = 0.11 - 0.15 * rf;
        double minD = Math.max(1.1, w * 0.55 + 0.4);
        minD = Math.max(minD, Math.max(safeD, liftFloor));

        double[] fracs = {1.0, 0.84, 0.68, 0.54, 0.42};
        double[] elOffsets = {0.0, 0.30};
        class_243 camPos = null;
        int chosen = side;
        boolean hitMin = false;
        outer:
        for (double f : fracs) {
            double cd = dist * f;
            if (cd < minD) {
                if (hitMin) {
                    break;
                }
                cd = minD;
                hitMin = true;
            }
            for (double elOff : elOffsets) {
                double eTry = el + elOff;
                double hor = Math.cos(eTry);
                double oy = Math.sin(eTry);
                for (int i = 0; i < 2; i++) {
                    int sTry = i == 0 ? side : -side;
                    double ang = baseYaw + sTry * (sideAng + orbit);
                    double ox = -Math.sin(ang) * hor;
                    double oz = Math.cos(ang) * hor;
                    double padD = cd + 0.22;
                    class_243 rayEnd = aim.method_1031(ox * padD, oy * padD, oz * padD);
                    if (unobstructed(mc, entity, aim, rayEnd, ang)) {
                        camPos = aim.method_1031(ox * cd, oy * cd, oz * cd);
                        chosen = sTry;
                        break outer;
                    }
                }
            }
        }
        if (camPos == null) {
            return null;
        }
        side = chosen;

        double vx = aim.method_10216() - camPos.method_10216();
        double vy = aim.method_10214() - camPos.method_10214();
        double vz = aim.method_10215() - camPos.method_10215();
        double tYaw = Math.toDegrees(Math.atan2(-vx, vz));
        double tPitch = Math.toDegrees(-Math.atan2(vy, Math.hypot(vx, vz)));
        double oYaw = cam.method_19330();
        double oPitch = cam.method_19329();

        return new double[] {
            lerp(orig.method_10216(), camPos.method_10216(), blend),
            lerp(orig.method_10214(), camPos.method_10214(), blend),
            lerp(orig.method_10215(), camPos.method_10215(), blend),
            oYaw + wrap(tYaw - oYaw) * blend,
            oPitch + wrap(tPitch - oPitch) * blend
        };
    }

    private static boolean unobstructed(class_310 mc, PokemonEntity entity, class_243 aim, class_243 rayEnd, double ang) {
        if (!clear(mc, entity, aim, rayEnd)) {
            return false;
        }
        double rx = Math.cos(ang) * 0.38;
        double rz = Math.sin(ang) * 0.38;
        return clear(mc, entity, aim.method_1031(rx, 0.0, rz), rayEnd.method_1031(rx, 0.0, rz))
                && clear(mc, entity, aim.method_1031(-rx, 0.0, -rz), rayEnd.method_1031(-rx, 0.0, -rz))
                && clear(mc, entity, aim.method_1031(0.0, 0.23, 0.0), rayEnd.method_1031(0.0, 0.23, 0.0))
                && clear(mc, entity, aim.method_1031(0.0, -0.23, 0.0), rayEnd.method_1031(0.0, -0.23, 0.0));
    }

    private static boolean clear(class_310 mc, PokemonEntity entity, class_243 start, class_243 end) {
        return mc.field_1687.method_17742(
            new class_3959(start, end, class_3959.class_3960.field_17558, class_3959.class_242.field_1348, entity)
        ).method_17783() == class_239.class_240.field_1333;
    }

    private static double riseFactor(double age) {
        if (age <= 5.25) {
            return 0.0;
        }
        if (age < 7.125) {
            return ss((age - 5.25) / 1.875);
        }
        if (age <= 10.33) {
            return 1.0;
        }
        if (age < 10.625) {
            return 1.0 - ss((age - 10.33) / 0.295);
        }
        return 0.0;
    }

    private static double ss(double t) {
        return t * t * (3.0 - 2.0 * t);
    }

    private static double wrap(double deg) {
        double r = deg % 360.0;
        return r > 180.0 ? r - 360.0 : (r < -180.0 ? r + 360.0 : r);
    }

    private static double lerp(double a, double b, double t) {
        return a + (b - a) * t;
    }

    private static double clamp(double v, double min, double max) {
        return v < min ? min : (v > max ? max : v);
    }
}
