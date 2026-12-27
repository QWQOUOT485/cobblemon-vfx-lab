package com.cobblemonvfx.cinema;

import com.cobblemon.mod.common.api.pokemon.evolution.EvolutionDisplay;
import com.cobblemon.mod.common.client.CobblemonClient;
import com.cobblemon.mod.common.client.gui.PokemonGuiUtilsKt;
import com.cobblemon.mod.common.client.gui.ProfileTransformType;
import com.cobblemon.mod.common.client.render.models.blockbench.FloatingState;
import com.cobblemon.mod.common.entity.PoseType;
import com.cobblemon.mod.common.pokemon.*;
import com.cobblemon.mod.common.pokemon.activestate.InactivePokemonState;
import java.util.Objects;
import java.util.Set;
import java.util.UUID;
import net.minecraft.class_276;
import net.minecraft.class_2960;
import net.minecraft.class_310;
import net.minecraft.class_332;
import net.minecraft.class_437;
import net.minecraft.class_4587;
import net.minecraft.class_638;
import net.minecraft.class_746;
import net.minecraft.class_9779;
import org.joml.Quaternionf;
import org.lwjgl.glfw.GLFW;

public final class Studio {
    private enum Mode { IDLE, PENDING, ACTIVE }
    private static final long PENDING_TIMEOUT_MS = 3500L;
    private static final double TOTAL_MS = 7200.0;
    private static final String SUMMARY_PREFIX = "com.cobblemon.mod.common.client.gui.summary.";
    private static final String HINT = "退格鍵 跳過動畫";

    private static Mode mode = Mode.IDLE;
    private static long pendingSinceNs;
    private static long startNs;
    private static UUID targetUuid;
    private static class_2960 oldSpeciesId;
    private static String oldFormName;
    private static class_2960 expectedSpeciesId;
    private static String expectedFormName;
    private static class_638 targetWorld;
    private static class_746 targetPlayer;
    private static class_437 initialScreen;
    private static class_437 expectedScreen;
    private static RenderablePokemon oldRenderable;
    private static RenderablePokemon newRenderable;
    private static FloatingState oldState;
    private static FloatingState newState;

    private Studio() {}

    public static void request(Pokemon p, EvolutionDisplay display) {
        try {
            if (!enabled()) { trace("req_disabled"); return; }
            if (mode != Mode.IDLE) { trace("req_busy"); return; }
            if (p == null || display == null || p.getSpecies() == null || display.getSpecies() == null) { trace("req_null"); return; }
            if (!(p.getState() instanceof InactivePokemonState)) { trace("req_not_inactive"); return; }
            class_310 mc = class_310.method_1551();
            if (!envValid(mc)) { trace("req_env"); return; }
            UUID uuid = p.getUuid();
            class_2960 oldId = p.getSpecies().getResourceIdentifier();
            Species expSpecies = display.getSpecies();
            class_2960 expId = expSpecies.getResourceIdentifier();
            RenderablePokemon snap = copyRenderable(p.asRenderablePokemon());
            if (uuid == null || oldId == null || expId == null || snap == null) { trace("req_invalid"); return; }
            Set<String> expAspects = display.getAspects() == null ? Set.of() : Set.copyOf(display.getAspects());
            targetUuid = uuid;
            oldSpeciesId = oldId;
            oldFormName = safeFormName(p.getForm());
            expectedSpeciesId = expId;
            expectedFormName = safeFormName(expSpecies.getForm(expAspects));
            oldRenderable = snap;
            targetWorld = mc.field_1687;
            targetPlayer = mc.field_1724;
            if (mc.field_1755 != null && !mc.field_1755.getClass().getName().startsWith(SUMMARY_PREFIX)) { reset("unrelated_screen"); return; }
            initialScreen = mc.field_1755;
            expectedScreen = mc.field_1755;
            pendingSinceNs = System.nanoTime();
            mode = Mode.PENDING;
            trace("studio_pending");
        } catch (RuntimeException | LinkageError t) {
            reset("req_err:" + t.getClass().getSimpleName());
        }
    }

    public static boolean pending() { return mode != Mode.IDLE; }
    public static boolean active() { return mode == Mode.ACTIVE; }

    public static void frame() {
        if (mode == Mode.IDLE) return;
        try {
            class_310 mc = class_310.method_1551();
            if (!guard(mc)) return;
            if (mode == Mode.PENDING) {
                if ((System.nanoTime() - pendingSinceNs) / 1_000_000L > PENDING_TIMEOUT_MS) { reset("timeout"); return; }
                Pokemon match = findConfirmedTarget();
                if (match == null) return;
                RenderablePokemon snap = copyRenderable(match.asRenderablePokemon());
                if (snap == null) { reset("new_null"); return; }
                newRenderable = snap;
                oldState = new FloatingState();
                newState = new FloatingState();
                if (initialScreen != null && initialScreen == mc.field_1755 && initialScreen.getClass().getName().startsWith(SUMMARY_PREFIX)) {
                    mc.method_1507(null);
                    expectedScreen = null;
                    if (mc.field_1755 != null) { reset("close_failed"); return; }
                }
                startNs = System.nanoTime();
                mode = Mode.ACTIVE;
                trace("studio_active");
            } else if ((System.nanoTime() - startNs) / 1_000_000.0 >= TOTAL_MS) {
                reset("complete");
            }
        } catch (RuntimeException | LinkageError t) {
            reset("frame_err:" + t.getClass().getSimpleName());
        }
    }

    public static void hud(class_332 ctx, class_9779 tick) {
        if (mode != Mode.ACTIVE || ctx == null || tick == null) return;
        try {
            class_310 mc = class_310.method_1551();
            if (!guard(mc)) return;
            double elapsedMs = (System.nanoTime() - startNs) / 1_000_000.0;
            if (elapsedMs >= TOTAL_MS) { reset("complete"); return; }
            int w = ctx.method_51421();
            int h = ctx.method_51443();
            if (w <= 0 || h <= 0) return;
            double t = elapsedMs * 0.001;
            double stageA = t < 0.42 ? easeOut(t / 0.42) : (t > 6.32 ? 1.0 - smooth((t - 6.32) / 0.88) : 1.0);
            float scale = 0.25f * h;
            double cx = w * 0.5;
            double cy = h * 0.50;
            double yOff = t < 3.6 ? lerp(h * 0.045, -h * 0.055, smooth(t / 3.6))
                    : (t < 5.0 ? -h * 0.055 + Math.sin(t * 2.8) * h * 0.004
                    : lerp(-h * 0.055, h * 0.04, easeOut(clamp((t - 5.0) / 1.15, 0.0, 1.0))));
            float pScale = t >= 5.0 ? scale * (float) lerp(1.13, 1.0, easeOut(clamp((t - 5.0) / 0.85, 0.0, 1.0))) : scale;
            double fgZ = 150.0 + Math.max(220.0, scale * 2.2);
            class_4587 m = ctx.method_51448();

            drawStage(ctx, w, h, cx, cy + yOff, t, stageA);
            drawHalos(ctx, cx, cy + yOff, h, t, stageA, false);
            drawStars(ctx, w, h, cx, cy, t, stageA, false);
            drawSpirals(ctx, cx, cy + yOff, h, t, stageA, false);
            ctx.method_51452();

            if (t >= 0.10 && t < 3.70 && oldRenderable != null) {
                double oldScale = pScale * (1.0 - 0.57 * smooth(clamp((t - 3.15) / (3.68 - 3.15), 0.0, 1.0)));
                drawModel(ctx, oldRenderable, oldState, tick, cx, cy + yOff, 150.0, (float) oldScale);
            } else if (t >= 5.0 && t < 7.02 && newRenderable != null) {
                drawModel(ctx, newRenderable, newState, tick, cx, cy + yOff, 150.0, pScale);
            }
            ctx.method_51452();

            double[] prevDepthRange = new double[2];
            org.lwjgl.opengl.GL11C.glGetDoublev(org.lwjgl.opengl.GL11C.GL_DEPTH_RANGE, prevDepthRange);
            double fgNear = prevDepthRange[0];
            double fgFar = fgNear + (prevDepthRange[1] - fgNear) * 0.01;
            m.method_22903();
            try {
                if (t >= 2.95 && t < 5.0) org.lwjgl.opengl.GL11C.glDepthRange(fgNear, fgFar);
                m.method_22904(0.0, 0.0, fgZ);
                drawHalos(ctx, cx, cy + yOff, h, t, stageA, true);
                drawStars(ctx, w, h, cx, cy, t, stageA, true);
                drawSpirals(ctx, cx, cy + yOff, h, t, stageA, true);
                drawCocoon(ctx, cx, cy + yOff, h, t);
                ctx.method_51452();
            } finally {
                org.lwjgl.opengl.GL11C.glDepthRange(prevDepthRange[0], prevDepthRange[1]);
                m.method_22909();
            }

            if (elapsedMs >= 5000.0 && elapsedMs < 5300.0 && impactEnabled()) {
                class_276 fb = mc.method_1522();
                if (fb != null && fb.field_1482 > 0 && fb.field_1481 > 0) {
                    ctx.method_51452();
                    Impact.draw(fb.field_1476, fb.field_1482, fb.field_1481, (elapsedMs - 5000.0) / 300.0, 0.5f, 0.5f);
                }
            }

            m.method_22903();
            try {
                m.method_22904(0.0, 0.0, fgZ + 24.0);
                if (t >= 5.10 || !impactEnabled()) drawGoldSparks(ctx, cx, cy + yOff, h, t);
                if (!impactEnabled() || t < 4.93 || t >= 5.30) drawLetterbox(ctx, mc, w, h, t, stageA);
            } finally {
                m.method_22909();
            }
            ctx.method_51452();
        } catch (RuntimeException | LinkageError t) {
            reset("hud_err:" + t.getClass().getSimpleName());
        }
    }

    private static boolean guard(class_310 mc) {
        if (!enabled()) { reset("disabled"); return false; }
        if (!envValid(mc) || mc.field_1690.field_1842) { reset("env"); return false; }
        if (mc.field_1687 != targetWorld || mc.field_1724 != targetPlayer) { reset("context_changed"); return false; }
        if (mode == Mode.PENDING && mc.field_1755 == null) expectedScreen = null;
        if (mc.field_1755 != expectedScreen) { reset("screen_changed"); return false; }
        if (skipKeyDown(mc)) { reset("skip_key"); return false; }
        return true;
    }

    private static boolean envValid(class_310 mc) {
        return mc != null && mc.field_1724 != null && mc.field_1687 != null && mc.method_1560() == mc.field_1724
                && !mc.field_1724.method_7325() && !mc.field_1724.method_29504() && mc.field_1724.method_5805()
                && !mc.field_1724.method_5765() && mc.method_1569();
    }

    private static boolean skipKeyDown(class_310 mc) {
        long win = mc.method_22683() == null ? 0L : mc.method_22683().method_4490();
        return win != 0L && (GLFW.glfwGetKey(win, GLFW.GLFW_KEY_ESCAPE) == GLFW.GLFW_PRESS
                || GLFW.glfwGetKey(win, GLFW.GLFW_KEY_BACKSPACE) == GLFW.GLFW_PRESS);
    }

    private static Pokemon findConfirmedTarget() {
        var storage = CobblemonClient.INSTANCE.getStorage();
        var party = storage == null ? null : storage.getParty();
        if (party == null) return null;
        for (int i = 0; i < 6; i++) {
            Pokemon cur = party.get(i);
            if (cur == null || !targetUuid.equals(cur.getUuid()) || cur.getSpecies() == null) continue;
            class_2960 curId = cur.getSpecies().getResourceIdentifier();
            String curForm = safeFormName(cur.getForm());
            boolean changed = !oldSpeciesId.equals(curId) || !Objects.equals(oldFormName, curForm);
            boolean formOk = expectedFormName == null || Objects.equals(expectedFormName, curForm);
            if (expectedSpeciesId.equals(curId) && formOk && changed) return cur;
        }
        return null;
    }

    private static void drawModel(class_332 ctx, RenderablePokemon r, FloatingState st, class_9779 tick, double x, double y, double z, float scale) {
        class_4587 m = ctx.method_51448();
        m.method_22903();
        try {
            m.method_22904(x, y - scale * 1.13, z);
            PokemonGuiUtilsKt.drawProfilePokemon(r, m, new Quaternionf().rotateX(0.16f).rotateY(0.61f), PoseType.PROFILE, st, tick.method_60637(false), scale, ProfileTransformType.PROFILE, false, 1f, 1f, 1f, 1f, 0f, 0f, 13);
        } finally { m.method_22909(); }
    }

    private static void drawStage(class_332 ctx, int w, int h, double cx, double cy, double t, double a) {
        if (a <= 0.001 || w <= 0 || h <= 0) {
            return;
        }
        double stageA = Math.min(1.0, a);
        double mh = h * 0.37;
        int draws = 0;
        int maxDraws = 640;

        int cyi = (int) Math.round(cy);
        int splitY = Math.max(1, Math.min(h - 1, cyi));
        ctx.method_25296(0, 0, w, splitY, argb(stageA, 0x040914), argb(stageA, 0x0c283b));
        ctx.method_25296(0, splitY, w, h, argb(stageA, 0x0c283b), argb(stageA, 0x051120));
        draws += 2;

        double gather = 0.0;
        double burst = 0.0;
        double burstEase = 0.0;
        double spin;
        if (t <= 3.5) {
            spin = t * 0.58;
        } else if (t <= 5.0) {
            double dt = t - 3.5;
            double gRaw = dt / 1.5;
            gather = gRaw * gRaw * (3.0 - 2.0 * gRaw);
            spin = 3.5 * 0.58 + dt * 0.58 + 0.55 * dt * dt;
        } else {
            double bt = t - 5.0;
            gather = 1.0;
            burst = Math.min(1.0, bt / 1.4);
            double inv = 1.0 - burst;
            burstEase = 1.0 - inv * inv * inv;
            double spinAt5 = 3.5 * 0.58 + 1.5 * 0.58 + 0.55 * 1.5 * 1.5;
            spin = spinAt5 + 2.23 * (1.0 - Math.exp(-bt * 1.8)) / 1.8;
        }

        double breathe = 1.0 + 0.03 * Math.sin(t * 0.85);
        double glowScale = breathe * (t <= 5.0 ? (1.0 + 0.04 * gather) : (1.04 + 0.30 * burstEase));
        double glowBoost = t <= 5.0 ? (1.0 + 0.28 * gather) : (1.28 - 0.28 * burstEase);
        double glowCy = cy - mh * 0.03;
        int glowCyi = (int) Math.round(glowCy);

        double[] glowRx = {2.35, 1.92, 1.54, 1.20, 0.92, 0.67, 0.44};
        double[] glowRy = {1.26, 1.04, 0.84, 0.66, 0.51, 0.38, 0.26};
        int[] glowRgb = {0x0c425e, 0x115e7a, 0x187e99, 0x21a3ba, 0x3bc8d4, 0x6ce8e6, 0xbefaf5};
        double[] glowAlpha = {0.065, 0.060, 0.055, 0.050, 0.044, 0.036, 0.026};

        for (int i = 0; i < glowRx.length && draws < maxDraws; i++) {
            double rx = mh * glowRx[i] * glowScale;
            double ry = mh * glowRy[i] * glowScale;
            double layerA = Math.min(1.0, glowAlpha[i] * glowBoost * stageA);
            if (layerA <= 0.002 || rx < 1.0 || ry < 1.0) {
                continue;
            }
            int col = argb(layerA, glowRgb[i]);
            int step = Math.max(2, (int) Math.ceil(ry / 17.0));
            int rSteps = Math.max(1, (int) Math.round(ry / step));
            int halfH = rSteps * step;
            for (int dy = -halfH; dy < halfH && draws < maxDraws; dy += step) {
                int y0 = glowCyi + dy;
                int y1 = y0 + step;
                if (y1 <= 0 || y0 >= h) {
                    continue;
                }
                double ny = (dy + step * 0.5) / ry;
                if (Math.abs(ny) >= 1.0) {
                    continue;
                }
                double span = rx * Math.sqrt(1.0 - ny * ny);
                int x0 = Math.max(0, (int) Math.round(cx - span));
                int x1 = Math.min(w, (int) Math.round(cx + span));
                int cy0 = Math.max(0, y0);
                int cy1 = Math.min(h, y1);
                if (x1 > x0 && cy1 > cy0) {
                    ctx.method_25294(x0, cy0, x1, cy1, col);
                    draws++;
                }
            }
        }

        double floorCy = cy + mh * 0.46;
        int floorCyi = (int) Math.round(floorCy);
        double[] floorRx = {0.95, 0.64, 0.38};
        double[] floorRy = {0.13, 0.085, 0.048};
        int[] floorRgb = {0x146d85, 0x2cc2c9, 0x8ef7ea};
        double[] floorAlpha = {0.075, 0.065, 0.055};
        double floorScale = t <= 5.0 ? (1.0 - 0.14 * gather) : (0.86 + 0.42 * burstEase);
        double floorBoost = t <= 5.0 ? (1.0 + 0.35 * gather) : (1.35 * (1.0 - 0.45 * burstEase));

        for (int i = 0; i < floorRx.length && draws < maxDraws; i++) {
            double rx = mh * floorRx[i] * floorScale;
            double ry = mh * floorRy[i] * (0.95 + 0.1 * breathe);
            double layerA = Math.min(1.0, floorAlpha[i] * floorBoost * stageA);
            if (layerA <= 0.002 || rx < 1.0 || ry < 1.0) {
                continue;
            }
            int col = argb(layerA, floorRgb[i]);
            int step = Math.max(2, (int) Math.ceil(ry / 6.0));
            int rSteps = Math.max(1, (int) Math.round(ry / step));
            int halfH = rSteps * step;
            for (int dy = -halfH; dy < halfH && draws < maxDraws; dy += step) {
                int y0 = floorCyi + dy;
                int y1 = y0 + step;
                if (y1 <= 0 || y0 >= h) {
                    continue;
                }
                double ny = (dy + step * 0.5) / ry;
                if (Math.abs(ny) >= 1.0) {
                    continue;
                }
                double span = rx * Math.sqrt(1.0 - ny * ny);
                int x0 = Math.max(0, (int) Math.round(cx - span));
                int x1 = Math.min(w, (int) Math.round(cx + span));
                int cy0 = Math.max(0, y0);
                int cy1 = Math.min(h, y1);
                if (x1 > x0 && cy1 > cy0) {
                    ctx.method_25294(x0, cy0, x1, cy1, col);
                    draws++;
                }
            }
        }

        double[] gX = {0.055, 0.115, 0.085, 0.945, 0.880, 0.915, 0.065, 0.130, 0.935, 0.870};
        double[] gY = {0.090, 0.170, 0.250, 0.100, 0.160, 0.240, 0.880, 0.820, 0.870, 0.800};
        double[] gSpd = {1.35, 1.90, 1.15, 1.55, 2.10, 1.25, 1.75, 1.40, 1.65, 2.05};
        double[] gPh = {0.2, 1.7, 3.1, 0.9, 2.6, 4.4, 1.2, 3.8, 5.1, 2.2};
        int[] gRgb = {0x82fce0, 0xf5d682, 0xb6ffed, 0xffe9a6, 0x82fce0, 0xf5d682, 0xffe9a6, 0x82fce0, 0xb6ffed, 0xf5d682};
        boolean[] gHero = {true, false, false, true, false, false, true, false, true, false};

        for (int i = 0; i < gX.length && draws < maxDraws; i++) {
            double wave = 0.5 + 0.5 * Math.sin(t * gSpd[i] + gPh[i]);
            double tw = 0.22 + 0.78 * wave * wave;
            double ga = Math.min(1.0, (0.18 + 0.62 * tw) * stageA * (t > 5.0 ? (1.0 + 0.25 * (1.0 - burst)) : 1.0));
            if (ga <= 0.01) {
                continue;
            }
            int gx = (int) Math.round(w * gX[i]);
            int gy = (int) Math.round(h * gY[i]);
            if (gx < 1 || gx >= w - 1 || gy < 1 || gy >= h - 1) {
                continue;
            }
            if (gHero[i] && tw > 0.62 && draws + 3 <= maxDraws) {
                int arm = tw > 0.88 ? 2 : 1;
                int armCol = argb(ga * 0.62, gRgb[i]);
                ctx.method_25294(Math.max(0, gx - arm), gy, Math.min(w, gx + arm + 1), gy + 1, armCol);
                ctx.method_25294(gx, Math.max(0, gy - arm), gx + 1, Math.min(h, gy + arm + 1), armCol);
                ctx.method_25294(gx, gy, gx + 1, gy + 1, argb(Math.min(1.0, ga * 1.1), 0xfffef0));
                draws += 3;
            } else {
                ctx.method_25294(gx, gy, gx + 1, gy + 1, argb(ga, gRgb[i]));
                draws++;
            }
        }

        double arcVis = t <= 5.0 ? (0.86 + 0.42 * gather) : Math.max(0.0, 1.28 * (1.0 - burst) * (1.0 - burst * 0.35));
        double rScale = t <= 5.0 ? (1.0 - 0.42 * gather) : (0.58 + 1.58 * burstEase);
        double lenScale = t <= 5.0 ? (1.0 + 0.22 * gather) : Math.max(0.45, 1.22 - 0.62 * burstEase);

        if (arcVis > 0.01) {
            double[] ringRx = {mh * 0.94, mh * 1.28, mh * 1.64};
            double[] ringRy = {mh * 0.27, mh * 0.34, mh * 0.41};
            double[] ringTilt = {-0.36 + 0.07 * gather, 0.27 - 0.05 * gather, -0.52 + 0.08 * gather};
            double[] ringDir = {1.0, -0.82, 0.64};
            double[] ringPhase = {0.2, 2.1, 4.0};

            int[] ringIdx = {0, 0, 0, 1, 1, 1, 2, 2};
            double[] arcStart = {0.0, 2.25, 4.35, 0.4, 2.65, 4.75, 0.9, 4.05};
            double[] arcLen = {1.38, 0.88, 0.62, 1.28, 0.82, 0.58, 1.22, 0.78};
            int[] arcSegs = {22, 15, 11, 22, 15, 11, 22, 14};
            double[] arcBaseThick = {2.4, 1.7, 1.3, 2.1, 1.6, 1.2, 1.9, 1.4};
            int[] arcTint = {0x52f2eb, 0x35d4e3, 0x8efae3, 0x45e3f0, 0x7df7dc, 0xf2d98d, 0x2ec7de, 0x99fae8};

            for (int pass = 0; pass < 2 && draws < maxDraws; pass++) {
                for (int i = 0; i < ringIdx.length && draws < maxDraws; i++) {
                    int ri = ringIdx[i];
                    double rx = ringRx[ri] * rScale;
                    double ry = ringRy[ri] * rScale * (1.0 + 0.08 * burstEase);
                    double tilt = ringTilt[ri];
                    double cosT = Math.cos(tilt);
                    double sinT = Math.sin(tilt);
                    double dir = ringDir[ri];
                    double startAng = ringPhase[ri] + spin * dir + arcStart[i];
                    double spanAng = arcLen[i] * lenScale * (dir >= 0.0 ? 1.0 : -1.0);
                    int segs = arcSegs[i];
                    int tailRgb = 0x167896;
                    int bodyRgb = arcTint[i];
                    int tipRgb = (i == 5) ? 0xfff3cc : 0xd9fffb;

                    for (int s = 0; s < segs && draws < maxDraws; s++) {
                        double u0 = (double) s / segs;
                        double u1 = (double) (s + 1) / segs;
                        double um = (u0 + u1) * 0.5;
                        double a0 = startAng + spanAng * u0;
                        double a1 = startAng + spanAng * u1;
                        double am = startAng + spanAng * um;
                        double depth = Math.sin(am);
                        boolean isBack = depth < 0.0;
                        if ((pass == 0) != isBack) {
                            continue;
                        }

                        double lx0 = Math.cos(a0) * rx;
                        double ly0 = Math.sin(a0) * ry;
                        double lx1 = Math.cos(a1) * rx;
                        double ly1 = Math.sin(a1) * ry;
                        int ix0 = (int) Math.round(cx + lx0 * cosT - ly0 * sinT);
                        int iy0 = (int) Math.round(cy + lx0 * sinT + ly0 * cosT);
                        int ix1 = (int) Math.round(cx + lx1 * cosT - ly1 * sinT);
                        int iy1 = (int) Math.round(cy + lx1 * sinT + ly1 * cosT);

                        double profile = Math.pow(Math.sin(Math.PI * um), 0.75);
                        if (um > 0.72) {
                            double head = 0.55 + 0.45 * (1.0 - (um - 0.72) / 0.28);
                            if (head > profile) {
                                profile = head;
                            }
                        }
                        double thickF = arcBaseThick[i] * profile * (isBack ? 0.68 : 1.0) * (t > 5.0 ? (1.0 - 0.35 * burstEase) : 1.0);
                        int th = Math.max(1, Math.min(3, (int) Math.round(thickF)));
                        double depthA = isBack ? (0.30 + 0.16 * (1.0 + depth)) : (0.64 + 0.36 * depth);
                        double segA = Math.min(1.0, (0.28 + 0.72 * profile) * depthA * arcVis * stageA);
                        if (segA <= 0.008) {
                            continue;
                        }

                        int cFrom = um < 0.62 ? tailRgb : bodyRgb;
                        int cTo = um < 0.62 ? bodyRgb : tipRgb;
                        double mix = um < 0.62 ? (um / 0.62) : ((um - 0.62) / 0.38);
                        int r0 = (cFrom >> 16) & 255;
                        int g0 = (cFrom >> 8) & 255;
                        int b0 = cFrom & 255;
                        int r1 = (cTo >> 16) & 255;
                        int g1 = (cTo >> 8) & 255;
                        int b1 = cTo & 255;
                        int segRgb = (((int) Math.round(r0 + (r1 - r0) * mix)) << 16)
                                | (((int) Math.round(g0 + (g1 - g0) * mix)) << 8)
                                | ((int) Math.round(b0 + (b1 - b0) * mix));

                        int off = th / 2;
                        int x0 = Math.max(0, Math.min(ix0, ix1) - off);
                        int y0 = Math.max(0, Math.min(iy0, iy1) - off);
                        int x1 = Math.min(w, Math.max(ix0, ix1) - off + th);
                        int y1 = Math.min(h, Math.max(iy0, iy1) - off + th);
                        if (x1 <= x0 || y1 <= y0) {
                            continue;
                        }

                        if (!isBack && (s & 1) == 0 && um > 0.25 && draws + 1 < maxDraws) {
                            int hx0 = Math.max(0, x0 - 1);
                            int hy0 = Math.max(0, y0 - 1);
                            int hx1 = Math.min(w, x1 + 1);
                            int hy1 = Math.min(h, y1 + 1);
                            ctx.method_25294(hx0, hy0, hx1, hy1, argb(Math.min(1.0, segA * 0.20), bodyRgb));
                            draws++;
                        }

                        ctx.method_25294(x0, y0, x1, y1, argb(segA, segRgb));
                        draws++;

                        if (!isBack && th >= 2 && um >= 0.45 && um <= 0.96 && (s & 1) == 1 && draws < maxDraws) {
                            int cx0 = Math.max(0, Math.min(ix0, ix1));
                            int cy0 = Math.max(0, Math.min(iy0, iy1));
                            int cx1 = Math.min(w, Math.max(ix0, ix1) + 1);
                            int cy1 = Math.min(h, Math.max(iy0, iy1) + 1);
                            if (cx1 > cx0 && cy1 > cy0) {
                                ctx.method_25294(cx0, cy0, cx1, cy1, argb(Math.min(1.0, segA * 0.85), tipRgb));
                                draws++;
                            }
                        }
                    }
                }
            }

            for (int i = 0; i < ringIdx.length && draws < maxDraws; i++) {
                int ri = ringIdx[i];
                double dir = ringDir[ri];
                double tilt = ringTilt[ri];
                double cosT = Math.cos(tilt);
                double sinT = Math.sin(tilt);
                double tipAng = ringPhase[ri] + spin * dir + arcStart[i] + arcLen[i] * lenScale * (dir >= 0.0 ? 1.0 : -1.0);
                double starScale = t <= 5.0 ? rScale : (rScale + 0.38 * burstEase * (1.0 + 0.22 * (i % 3)));
                double starAng = t <= 5.0 ? tipAng : (tipAng + 0.28 * burstEase * dir);
                double rx = ringRx[ri] * starScale;
                double ry = ringRy[ri] * starScale * (1.0 + 0.08 * burstEase);
                double lx = Math.cos(starAng) * rx;
                double ly = Math.sin(starAng) * ry;
                double driftY = t <= 5.0 ? 0.0 : (-mh * 0.09 * burstEase * ((i & 1) == 0 ? 1.0 : -0.65));
                int sx = (int) Math.round(cx + lx * cosT - ly * sinT);
                int sy = (int) Math.round(cy + lx * sinT + ly * cosT + driftY);
                if (sx < 0 || sx >= w || sy < 0 || sy >= h) {
                    continue;
                }
                double tipTw = 0.72 + 0.28 * Math.sin(t * 7.5 + i * 1.9);
                double starA = Math.min(1.0, (t <= 5.0 ? (0.45 + 0.55 * gather) : (1.0 - burst * burst * 0.92)) * tipTw * stageA);
                if (starA <= 0.02) {
                    continue;
                }
                int starRgb = (i == 5) ? 0xffe49c : ((i % 3 == 0) ? 0x9efcf0 : arcTint[i]);
                boolean drawCross = (t > 5.0 && burst < 0.92) || (gather > 0.55 && i % 2 == 0);
                if (drawCross && draws + 3 <= maxDraws) {
                    int arm = t > 5.0 ? (burst < 0.55 ? 2 : 1) : (gather > 0.85 ? 2 : 1);
                    int armCol = argb(starA * 0.72, starRgb);
                    ctx.method_25294(Math.max(0, sx - arm), sy, Math.min(w, sx + arm + 1), sy + 1, armCol);
                    ctx.method_25294(sx, Math.max(0, sy - arm), sx + 1, Math.min(h, sy + arm + 1), armCol);
                    ctx.method_25294(sx, sy, sx + 1, sy + 1, argb(Math.min(1.0, starA * 1.15), 0xf6fffd));
                    draws += 3;
                } else {
                    ctx.method_25294(sx, sy, sx + 1, sy + 1, argb(starA, 0xeafffd));
                    draws++;
                }
                if (t > 5.0 && burst < 0.88 && draws < maxDraws) {
                    double trailAng = starAng - 0.11 * dir;
                    double trx = rx * 0.90;
                    double tryy = ry * 0.90;
                    double tlx = Math.cos(trailAng) * trx;
                    double tly = Math.sin(trailAng) * tryy;
                    int tx = (int) Math.round(cx + tlx * cosT - tly * sinT);
                    int ty = (int) Math.round(cy + tlx * sinT + tly * cosT + driftY * 0.75);
                    if (tx >= 0 && tx < w && ty >= 0 && ty < h) {
                        ctx.method_25294(tx, ty, tx + 1, ty + 1, argb(starA * 0.52, starRgb));
                        draws++;
                    }
                }
            }

            if (t > 5.0 && burst < 0.98) {
                double[] eAng = {-0.62, -2.55, 0.42, 2.70, -1.22, 1.88};
                double[] eDist = {1.55, 1.42, 1.68, 1.48, 1.25, 1.32};
                int[] eRgb = {0x98ffe8, 0xffe49c, 0x62eff7, 0xb8fff0, 0xf5d682, 0x5be3f2};
                double eaBase = (1.0 - burst) * (1.0 - burst * 0.5) * stageA;
                for (int i = 0; i < eAng.length && draws < maxDraws; i++) {
                    double dist = mh * (0.52 + eDist[i] * burstEase);
                    int ex = (int) Math.round(cx + Math.cos(eAng[i]) * dist * 1.18);
                    int ey = (int) Math.round(cy + Math.sin(eAng[i]) * dist * 0.68 - mh * 0.06 * burstEase);
                    if (ex < 1 || ex >= w - 1 || ey < 1 || ey >= h - 1) {
                        continue;
                    }
                    double tw = 0.65 + 0.35 * Math.sin(t * 9.0 + i * 2.3);
                    double ea = Math.min(1.0, eaBase * tw);
                    if (ea <= 0.02) {
                        continue;
                    }
                    if (burst < 0.68 && draws + 3 <= maxDraws) {
                        int armCol = argb(ea * 0.65, eRgb[i]);
                        ctx.method_25294(ex - 1, ey, ex + 2, ey + 1, armCol);
                        ctx.method_25294(ex, ey - 1, ex + 1, ey + 2, armCol);
                        ctx.method_25294(ex, ey, ex + 1, ey + 1, argb(Math.min(1.0, ea * 1.1), 0xfffef4));
                        draws += 3;
                    } else {
                        ctx.method_25294(ex, ey, ex + 1, ey + 1, argb(ea, eRgb[i]));
                        draws++;
                    }
                }
            }
        }
    }

    private static void drawHalos(class_332 ctx, double cx, double cy, int h, double t, double a, boolean front) {
        double exp = t >= 5.0 ? 1.0 + 0.34 * easeOut(clamp((t - 5.0) / 1.6, 0.0, 1.0)) : 1.0 - 0.12 * smooth(clamp((t - 3.1) / 1.9, 0.0, 1.0));
        double spinT = t < 5.0 ? t + 0.35 * smooth(clamp((t - 2.6) / 2.4, 0.0, 1.0)) : 5.35 + (t - 5.0) * 0.42;
        double[] rx = { 0.39, 0.50, 0.31 }, ry = { 0.095, 0.125, 0.072 }, spd = { 0.75, -0.52, 1.12 }, tilt = { -0.18, 0.14, 0.28 };
        for (int r = 0; r < 3; r++) {
            int segs = 38 + r * 6;
            double rot = spinT * spd[r] + r * 1.4;
            for (int i = 0; i < segs; i++) {
                double slot = (i + r * 7) % 11;
                if (slot < 3 || slot == 6 || slot == 7) continue;
                double ang = (Math.PI * 2.0 * i) / segs + rot;
                double lx = Math.cos(ang) * h * rx[r] * exp, ly = Math.sin(ang) * h * ry[r] * exp;
                double z = Math.sin(ang);
                if ((z >= 0.0) != front) continue;
                double px = cx + lx * Math.cos(tilt[r]) - ly * Math.sin(tilt[r]);
                double py = cy + lx * Math.sin(tilt[r]) + ly * Math.cos(tilt[r]);
                int sz = front ? (slot == 10 ? 3 : 2) : 2;
                int pw = sz + (slot >= 8 ? 3 : 1);
                double head = (slot == 10 || slot == 5) ? 1.0 : 0.55;
                int rgb = t >= 5.0 && t < 5.85 && slot == 10 ? 0xFFE293 : (front && head > 0.8 ? 0xB8F8FF : 0x32D8FF);
                ctx.method_25294((int) px - pw / 2, (int) py - sz / 2, (int) px + (pw + 1) / 2, (int) py + (sz + 1) / 2, argb(a * (front ? 0.86 : 0.34) * head, rgb));
            }
        }
    }

    private static void drawStars(class_332 ctx, int w, int h, double cx, double cy, double t, double a, boolean front) {
        double drift = t < 5.0 ? t : 5.0 + (t - 5.0) * 0.45;
        for (int i = 0; i < 42; i++) {
            double rad = h * (0.19 + h01(i * 17 + 3) * 0.46) * (t >= 5.0 ? 1.0 + 0.10 * easeOut(clamp((t - 5.0) / 1.8, 0.0, 1.0)) : 1.0);
            double ang = h01(i * 31 + 11) * Math.PI * 2.0 + drift * (0.18 + h01(i * 13 + 7) * 0.58) * ((i & 1) == 0 ? 1 : -1);
            double z = Math.sin(ang);
            if ((z >= 0.0) != front) continue;
            double sx = cx + Math.cos(ang) * rad * 1.18;
            double sy = cy + (h01(i * 23 + 5) - 0.5) * h * 0.68 + z * h * 0.06;
            if (sx < 4 || sx > w - 4) continue;
            double tw = 0.35 + 0.65 * Math.pow(0.5 + 0.5 * Math.sin(t * (2.0 + h01(i * 29) * 4.0) + i * 2.1), 2.0);
            int sz = front && (i % 6 == 0) ? 3 : (i % 3 == 0 ? 2 : 1);
            int rgb = (i % 5 == 0) ? 0xD8FAFF : (i % 7 == 0 && t > 5.0 ? 0xFFE6A3 : 0x5CE0FF);
            int col = argb(a * tw * (front ? 0.90 : 0.42), rgb);
            px(ctx, (int) sx, (int) sy, sz, col);
            if (front && i % 9 == 0 && tw > 0.68) {
                px(ctx, (int) sx - sz, (int) sy + sz / 2, 1, col);
                px(ctx, (int) sx + sz + 1, (int) sy + sz / 2, 1, col);
            }
        }
    }

    private static void drawSpirals(class_332 ctx, double cx, double cy, int h, double t, double a, boolean front) {
        if (t < 0.15 || t >= 5.0) return;
        double pull = smooth(clamp((t - 0.15) / 4.65, 0.0, 1.0));
        double fade = t > 4.45 ? 1.0 - smooth((t - 4.45) / 0.55) : smooth(clamp((t - 0.15) / 0.6, 0.0, 1.0));
        for (int arm = 0; arm < 4; arm++) {
            for (int i = 0; i < 12; i++) {
                double u = ((t * (0.48 + 0.55 * pull) + i / 12.0 + arm * 0.25) % 1.0);
                double ang = arm * Math.PI * 0.5 + u * Math.PI * 3.4 + t * (1.8 + 1.8 * pull);
                double z = Math.sin(ang);
                if ((z >= 0.0) != front) continue;
                double rad = h * (0.40 - 0.34 * u) * (1.0 - 0.48 * pull);
                double sx = cx + Math.cos(ang) * rad;
                double sy = cy + (u - 0.5) * h * 0.44 * (1.0 - 0.58 * pull) + z * h * 0.05;
                int sz = u > 0.62 ? 3 : 2;
                int col = argb(a * fade * (front ? 0.92 : 0.40) * (0.35 + 0.65 * u), u > 0.7 ? 0xFFFFFF : 0x7CEEFF);
                px(ctx, (int) sx, (int) sy, sz, col);
                px(ctx, (int) (sx - Math.cos(ang) * 4), (int) (sy - 2), Math.max(1, sz - 1), argb(a * fade * 0.38, 0x3BD8FF));
            }
        }
    }

    private static void drawCocoon(class_332 ctx, double cx, double cy, int h, double t) {
        if (t < 2.95 || t >= 5.33) return;
        int step = Math.max(2, h / 110);
        if (t < 5.0) {
            double form = smooth(clamp((t - 2.95) / 0.85, 0.0, 1.0));
            double pulse = t > 3.8 ? Math.sin((t - 3.8) * (7.0 + (t - 3.8) * 10.0)) * 0.03 : 0.0;
            double crunch = t > 4.65 ? 1.0 - 0.14 * smooth((t - 4.65) / 0.35) : 1.0;
            double rx = h * (0.04 + 0.27 * form) * (1.0 + pulse) * crunch;
            double ry = h * (0.05 + 0.24 * form) * (1.0 + pulse) * crunch;
            double alpha = smooth(clamp((t - 2.95) / 0.68, 0.0, 1.0));
            for (int dy = -(int) ry; dy <= (int) ry; dy += step) {
                double ny = dy / Math.max(1.0, ry);
                int hw = (int) (rx * Math.sqrt(Math.max(0.0, 1.0 - ny * ny)));
                if (hw < 2) continue;
                int y = (int) cy + dy;
                ctx.method_25294((int) cx - hw - step, y, (int) cx + hw + step, y + step, argb(alpha * 0.68, 0x8CEFFF));
                ctx.method_25294((int) cx - hw, y, (int) cx + hw, y + step, argb(alpha, ny > 0.28 ? 0xB8CFE8 : (ny < -0.35 ? 0xFFF7EC : 0xDCEBFF)));
                int iw = (int) (hw * 0.72);
                if (iw > 1) ctx.method_25294((int) cx - iw - (int) (hw * 0.08), y, (int) cx + iw - (int) (hw * 0.08), y + step, argb(alpha, 0xFFFFFF));
            }
            for (int b = 0; b < 8; b++) {
                double ang = t * 5.2 + b * 0.79;
                int bx = (int) (cx + Math.cos(ang) * rx * 0.86), by = (int) (cy + Math.sin(ang) * ry * 0.82);
                px(ctx, bx, by, step + 1, argb(alpha * 0.9, (b & 1) == 0 ? 0x99F3FF : 0xFFE9BA));
            }
        } else {
            double p = clamp((t - 5.0) / 0.33, 0.0, 1.0);
            double ease = easeOut(p), fade = 1.0 - p;
            for (int i = 0; i < 18; i++) {
                double ang = (Math.PI * 2.0 * i) / 18.0 + (h01(i * 19) - 0.5) * 0.16;
                double dist = h * (0.04 + (0.28 + h01(i * 11) * 0.22) * ease);
                int sz = Math.max(2, (int) (h * (0.036 - 0.020 * p)));
                int sx = (int) (cx + Math.cos(ang) * dist), sy = (int) (cy + Math.sin(ang) * dist * 1.05);
                px(ctx, sx, sy, sz, argb(fade, (i & 1) == 0 ? 0xFFF7E2 : 0xFFD972));
                px(ctx, sx + sz / 4, sy + sz / 4, Math.max(1, sz / 2), argb(fade, 0xFFFFFF));
            }
        }
    }

    private static void drawGoldSparks(class_332 ctx, double cx, double cy, int h, double t) {
        if (t < 5.0 || t >= 6.65) return;
        double dt = t - 5.0, fade = 1.0 - smooth(clamp((dt - 0.25) / 1.4, 0.0, 1.0));
        for (int i = 0; i < 56; i++) {
            double ang = h01(i * 23 + 7) * Math.PI * 2.0;
            double v = h * (0.28 + h01(i * 37 + 13) * 0.62);
            double dist = v * (1.0 - Math.exp(-dt * (2.2 + h01(i * 13) * 2.4))) * 0.68;
            double gx = cx + Math.cos(ang) * dist;
            double gy = cy + Math.sin(ang) * dist + dt * dt * h * 0.025 * (h01(i * 7) > 0.5 ? 1.0 : 0.2);
            int sz = i % 5 == 0 ? 4 : (i % 2 == 0 ? 3 : 2);
            double life = fade * (0.45 + 0.55 * h01(i * 41)) * (0.65 + 0.35 * Math.sin(dt * 18.0 + i));
            int rgb = i % 4 == 0 ? 0xFFF6C8 : (i % 3 == 0 ? 0xFFD15C : 0xD98B22);
            px(ctx, (int) gx, (int) gy, sz, argb(life, rgb));
            px(ctx, (int) (gx - Math.cos(ang) * (sz + 3)), (int) (gy - Math.sin(ang) * (sz + 3)), Math.max(1, sz - 1), argb(life * 0.55, 0xC87A19));
        }
    }

    private static void drawLetterbox(class_332 ctx, class_310 mc, int w, int h, double t, double a) {
        double barK = t < 0.38 ? easeOut(t / 0.38) : (t > 6.5 ? 1.0 - smooth((t - 6.5) / 0.7) : 1.0);
        int barH = (int) (Math.max(14, Math.min(42, (int) (h * 0.085))) * barK);
        if (barH <= 0) return;
        int col = argb(0.92 * a, 0x02040B);
        ctx.method_25294(0, 0, w, barH, col);
        ctx.method_25294(0, h - barH, w, h, col);
        if (t < 2.0) {
            double hFade = t < 0.25 ? easeOut(t / 0.25) : (t > 1.55 ? 1.0 - smooth((t - 1.55) / 0.45) : 1.0);
            int hA = (int) Math.round(clamp(hFade * a, 0.0, 1.0) * 215.0);
            if (hA >= 8) ctx.method_25300(mc.field_1772, HINT, w / 2, h - barH / 2 - 4, (hA << 24) | 0xDCEBFF);
        }
    }

    private static RenderablePokemon copyRenderable(RenderablePokemon r) {
        if (r == null || r.getSpecies() == null || r.getAspects() == null || r.getHeldItem() == null) return null;
        return new RenderablePokemon(r.getSpecies(), Set.copyOf(r.getAspects()), r.getHeldItem().method_7972());
    }
    private static String safeFormName(FormData f) { return f == null ? null : f.getName(); }
    private static boolean enabled() { return !"false".equalsIgnoreCase(System.getProperty("pearl.enabled")); }
    private static boolean impactEnabled() { return Scene.fullImpact(); }
    private static void trace(String msg) { if ("true".equalsIgnoreCase(System.getProperty("pearl.trace"))) System.out.println("[pearl] " + msg); }
    private static void px(class_332 ctx, int x, int y, int s, int col) { if (s > 0 && (col >>> 24) > 0) ctx.method_25294(x, y, x + s, y + s, col); }
    private static int argb(double a, int rgb) { return ((int) Math.round(clamp(a, 0.0, 1.0) * 255.0) << 24) | (rgb & 0xFFFFFF); }
    private static double clamp(double v, double lo, double hi) { return v < lo ? lo : (v > hi ? hi : v); }
    private static double lerp(double a, double b, double t) { return a + (b - a) * t; }
    private static double easeOut(double t) { double k = 1.0 - clamp(t, 0.0, 1.0); return 1.0 - k * k * k; }
    private static double smooth(double t) { double k = clamp(t, 0.0, 1.0); return k * k * (3.0 - 2.0 * k); }
    private static double h01(int x) { int n = x * 374761393 + 668265263; n = (n ^ (n >>> 13)) * 1274126177; return ((n ^ (n >>> 16)) & 0x7FFFFFFF) / 2147483647.0; }

    static void reset() { reset("reload"); }

    private static void reset(String reason) {
        if (mode != Mode.IDLE || reason != null) trace("exit:" + reason);
        mode = Mode.IDLE;
        pendingSinceNs = startNs = 0L;
        targetUuid = null;
        oldSpeciesId = expectedSpeciesId = null;
        oldFormName = expectedFormName = null;
        targetWorld = null;
        targetPlayer = null;
        initialScreen = expectedScreen = null;
        oldRenderable = newRenderable = null;
        oldState = newState = null;
    }
}
