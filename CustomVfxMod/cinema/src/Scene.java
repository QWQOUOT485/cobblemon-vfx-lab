package com.cobblemonvfx.cinema;

import com.cobblemon.mod.common.client.particle.ParticleStorm;
import com.cobblemon.mod.common.entity.pokemon.PokemonEntity;
import com.cobblemon.mod.common.pokemon.Pokemon;
import java.io.InputStream;
import java.security.MessageDigest;
import java.util.Objects;
import java.util.Optional;
import java.util.Set;
import java.util.UUID;
import net.minecraft.class_1297;
import net.minecraft.class_276;
import net.minecraft.class_2960;
import net.minecraft.class_310;
import net.minecraft.class_3298;
import net.minecraft.class_4184;
import net.minecraft.class_437;
import net.minecraft.class_638;
import net.minecraft.class_746;
import org.lwjgl.glfw.GLFW;

public final class Scene {
    private static final String EVO_ANIM = "q.bedrock_stateful('evolution', 'evolution', 'endures_primary_animations');";
    private static final String EVO_PARTICLE = "cobblemon:evo_particles";
    private static final String EVO_ANIM_PATH = "bedrock/generic/animations/evolution.animation.json";
    private static final String EVO_PARTICLE_PATH = "bedrock/particles/evo_particles.particle.json";
    private static final String SUMMARY_PREFIX = "com.cobblemon.mod.common.client.gui.summary.";

    private static final Director DIRECTOR = new Director();

    private static class_638 originWorld;
    private static class_746 originPlayer;
    private static class_437 originScreen;
    private static boolean originScreenClosed;
    private static Pokemon targetPokemon;
    private static PokemonEntity targetEntity;
    private static volatile UUID targetUuid;
    private static Object originSpecies;
    private static Object originForm;
    private static boolean prevEvolving;
    private static boolean changedSent;
    private static Director.Phase lastPhase = Director.Phase.IDLE;
    private static long tickCount;
    private static long frameCount;
    private static class_638 tracedWorld;

    private Scene() {
    }

    public static void request(Pokemon p, com.cobblemon.mod.common.api.pokemon.evolution.EvolutionDisplay display) {
        if (Studio.pending() || display == null) return;
        String evolution = display.getId();
        if (!enabled() || p == null || evolution == null) {
            return;
        }
        class_310 mc = class_310.method_1551();
        if (mc == null || mc.field_1687 == null || mc.field_1724 == null) {
            return;
        }
        long ms = nowMs();
        traceResources(mc, ms);
        if (DIRECTOR.phase() != Director.Phase.IDLE) {
            return;
        }
        UUID uuid = p.getUuid();
        if (uuid == null) {
            return;
        }
        PokemonEntity entity = resolveEntity(mc.field_1687, uuid);
        if (entity == null || entity.method_31481()) {
            log("request_no_entity", ms, null);
            Studio.request(p, display);
            return;
        }
        originWorld = mc.field_1687;
        originPlayer = mc.field_1724;
        originScreen = isEvolutionScreen(mc.field_1755) ? mc.field_1755 : null;
        originScreenClosed = false;
        targetPokemon = p;
        targetEntity = entity;
        targetUuid = uuid;
        originSpecies = p.getSpecies();
        originForm = p.getForm();
        prevEvolving = entity.isEvolving();
        changedSent = false;
        Cue.reset();
        Shot.prepare(p, display);
        DIRECTOR.request(uuid, evolution, ms);
        syncPhase(ms, "request");
    }

    public static void tick() {
        tickCount++;
        long ms = nowMs();
        class_310 mc = class_310.method_1551();
        if (mc == null) {
            return;
        }
        traceResources(mc, ms);
        if (!enabled()) {
            if (DIRECTOR.phase() != Director.Phase.IDLE) {
                abort("disabled", ms);
            }
            return;
        }
        if (DIRECTOR.phase() == Director.Phase.IDLE) {
            return;
        }
        DIRECTOR.tick(ms);
        syncPhase(ms, "tick");
        if (DIRECTOR.phase() == Director.Phase.IDLE) {
            return;
        }
        if (mc.field_1687 != originWorld || mc.field_1724 != originPlayer || targetEntity == null || targetEntity.method_31481()) {
            abort("invalid_tick", ms);
            return;
        }
        boolean evolving = targetEntity.isEvolving();
        if (Boolean.getBoolean("pearl.lab")) {
            System.out.println("[pearl.motion] " + tickCount + " " + DIRECTOR.phase() + " " + evolving + " " +
                targetEntity.getCurrentPoseType() + " " + targetEntity.method_30950(1f) + " yaw=" + targetEntity.method_36454());
        }
        if (evolving && !prevEvolving) {
            DIRECTOR.accepted(targetUuid, ms);
            syncPhase(ms, "accepted");
            closeOriginScreen(mc, ms);
        }
        prevEvolving = evolving;
        if (!changedSent && hasSpeciesOrFormChanged()) {
            changedSent = true;
            DIRECTOR.changed(targetUuid, ms);
            syncPhase(ms, "changed");
        }
    }

    public static boolean pending() {
        return DIRECTOR.phase() != Director.Phase.IDLE;
    }

    public static void animation(int entityId, Set<String> expressions) {
        if (!enabled() || DIRECTOR.phase() == Director.Phase.IDLE || targetEntity == null || targetUuid == null || expressions == null) {
            return;
        }
        if (targetEntity.method_5628() != entityId || !expressions.contains(EVO_ANIM)) {
            return;
        }
        long ms = nowMs();
        DIRECTOR.animation(targetUuid, ms);
        closeOriginScreen(class_310.method_1551(), ms);
        syncPhase(ms, "animation");
    }

    public static boolean stillTarget(PokemonEntity mon) {
        UUID lockedUuid = targetUuid;
        if (lockedUuid == null || mon == null || Boolean.getBoolean("pearl.allowWalk") || !enabled() || !cameraEnabled()) {
            return false;
        }
        var pokemon = mon.getPokemon();
        return pokemon != null && lockedUuid.equals(pokemon.getUuid());
    }

    public static boolean visualStand(PokemonEntity mon) {
        return mon != null
                && mon == targetEntity
                && locked()
                && !Boolean.getBoolean("pearl.allowWalk")
                && mon.method_24828()
                && !mon.method_5765()
                && !mon.method_5782()
                && !mon.method_5799();
    }

    public static boolean levelRing(ParticleStorm storm) {
        if (!enabled() || targetEntity == null || storm == null || storm.getEntity() != targetEntity || !pending() || Boolean.getBoolean("pearl.nativeRings")) {
            return false;
        }
        var effect = storm.getEffect();
        if (effect == null) {
            return false;
        }
        var id = effect.getId();
        if (id == null) {
            return false;
        }
        return switch (id.toString()) {
            case "cobblemon:evo_wide_seal", "cobblemon:evo_wide_halo", "cobblemon:evo_wide_shock" -> true;
            default -> false;
        };
    }

    public static void shell(ParticleStorm storm) {
        if (Boolean.getBoolean("pearl.nativeShell") || storm == null) {
            return;
        }
        try {
            if (!enabled() || DIRECTOR.phase() != Director.Phase.PLAYING) {
                return;
            }
            var target = targetEntity;
            if (target == null || storm.getEntity() != target) {
                return;
            }
            var effect = storm.getEffect();
            if (effect == null) {
                return;
            }
            var effectId = effect.getId();
            if (effectId == null || !"cobblemon:evo_obscuring".equals(effectId.toString())) {
                return;
            }
            var box = target.method_5829();
            if (box == null) {
                return;
            }
            double size = Math.max(box.method_17939(), box.method_17940());
            if (Boolean.getBoolean("pearl.lab")) System.out.println("[pearl-lab] evo_obscuring size=" + size + " scale=" + target.method_55693());
            // Keep the adjustment local to this obscuring emitter. Native speed and drag
            // change discontinuously near 2 blocks. Preserve the radius for larger forms
            // with extra space for fins and other protrusions.
            if (size >= 1.55D) {
                storm.getRuntime().getEnvironment().query.addFunction("entity_size", params -> Math.max(size, 2.0D));
                double radius = Shot.shellRadius(size);
                storm.getRuntime().getEnvironment().query.addFunction("entity_radius", params -> radius);
            }
        } catch (RuntimeException | LinkageError ignored) {
        }
    }

    public static void root(ParticleStorm storm) {
        if (!enabled() || DIRECTOR.phase() == Director.Phase.IDLE || targetEntity == null || targetUuid == null || storm == null) {
            return;
        }
        if (storm.getEntity() != targetEntity || storm.getEffect() == null || storm.getEffect().getId() == null) {
            return;
        }
        String id = storm.getEffect().getId().toString();
        if (id.startsWith("cobblemon:evo_")) {
            long t = nowMs();
            Cue.signal(id,t,DIRECTOR.age(t));
            log("particle", t, id);
        }
        if (!EVO_PARTICLE.equals(id)) {
            return;
        }
        long ms = nowMs();
        log("particle_root",ms,null);
        DIRECTOR.root(targetUuid, ms);
        syncPhase(ms, "root");
    }

    public static void frame() {
        frameCount++;
        Studio.frame();
        if (enabled() && fullImpact()) Impact.warmUp();
        long ms = nowMs();
        class_310 mc = class_310.method_1551();
        if (mc == null) {
            return;
        }
        traceResources(mc, ms);
        if (!enabled()) {
            if (DIRECTOR.phase() != Director.Phase.IDLE) {
                abort("disabled", ms);
            }
            return;
        }
        if (DIRECTOR.phase() == Director.Phase.IDLE) {
            return;
        }
        DIRECTOR.tick(ms);
        syncPhase(ms, "frame");
        if (DIRECTOR.phase() == Director.Phase.IDLE) {
            return;
        }
        if (mc.field_1687 == null || mc.field_1724 == null) {
            abort("disconnect", ms);
            return;
        }
        if (mc.field_1687 != originWorld || mc.field_1724 != originPlayer) {
            abort("world_or_player_changed", ms);
            return;
        }
        if (targetEntity == null || targetEntity.method_31481()) {
            abort("entity_removed", ms);
            return;
        }
        if (mc.method_1560() != mc.field_1724 || mc.field_1724.method_7325() || mc.method_1493() || mc.field_1724.method_29504() || !mc.field_1724.method_5805()) {
            abort("player_dead", ms);
            return;
        }
        if (mc.field_1724.method_5765()) {
            abort("player_mounted", ms);
            return;
        }
        long window = mc.method_22683().method_4490();
        if (window == 0L || !mc.method_1569()) {
            abort("focus_loss", ms);
            return;
        }
        if (GLFW.glfwGetKey(window, GLFW.GLFW_KEY_ESCAPE) == GLFW.GLFW_PRESS
                || GLFW.glfwGetKey(window, GLFW.GLFW_KEY_BACKSPACE) == GLFW.GLFW_PRESS) {
            abort("cancel_key", ms);
            return;
        }
        class_437 screen = mc.field_1755;
        if (screen != null && (screen != originScreen || originScreenClosed || DIRECTOR.active())) {
            abort("screen", ms);
        }
    }

    public static boolean locked() {
        if (!enabled() || !cameraEnabled() || !DIRECTOR.active()) {
            return false;
        }
        class_310 mc = class_310.method_1551();
        return mc != null && mc.field_1755 == null && targetEntity != null && !targetEntity.method_31481();
    }

    public static double[] camera(class_4184 cam, float partial) {
        if (!locked() || cam == null) {
            return null;
        }
        long ms = nowMs();
        double[] pose = Shot.pose(cam, targetEntity, partial, DIRECTOR, ms);
        if (pose == null) {
            abort("null_pose", ms);
            return null;
        }
        return pose;
    }

    public static void draw() {
        if (!fullImpact() || !locked()) {
            return;
        }
        long ms = nowMs();
        double phase = Cue.sample(ms, DIRECTOR.age(ms));
        if (phase < 0.0) {
            return;
        }
        class_310 mc = class_310.method_1551();
        class_276 fb = mc.method_1522();
        if (fb == null) {
            return;
        }
        log("impact",ms,Cue.source()+" phase="+phase);
        Impact.draw(fb.field_1476, fb.field_1482, fb.field_1481, (float) phase, 0.5f, 0.5f);
    }

    private static PokemonEntity resolveEntity(class_638 world, UUID uuid) {
        for (class_1297 e : world.method_18112()) {
            if (e instanceof PokemonEntity pe) {
                Pokemon ep = pe.getPokemon();
                if (ep != null && uuid.equals(ep.getUuid())) {
                    return pe;
                }
            }
        }
        return null;
    }

    private static boolean hasSpeciesOrFormChanged() {
        if (targetPokemon != null && (!Objects.equals(originSpecies, targetPokemon.getSpecies())
                || !Objects.equals(originForm, targetPokemon.getForm()))) {
            return true;
        }
        if (targetEntity != null) {
            Pokemon ep = targetEntity.getPokemon();
            return ep != null && (!Objects.equals(originSpecies, ep.getSpecies())
                    || !Objects.equals(originForm, ep.getForm()));
        }
        return false;
    }

    private static boolean isEvolutionScreen(class_437 screen) {
        return screen != null && screen.getClass().getName().startsWith(SUMMARY_PREFIX);
    }

    private static void closeOriginScreen(class_310 mc, long ms) {
        if (!originScreenClosed && originScreen != null && mc.field_1755 == originScreen && isEvolutionScreen(originScreen)) {
            originScreenClosed = true;
            mc.method_1507(null);
            log("close_screen", ms, originScreen.getClass().getName());
        }
    }

    private static void syncPhase(long ms, String event) {
        Director.Phase current = DIRECTOR.phase();
        if (current != lastPhase) {
            Director.Phase from = lastPhase;
            lastPhase = current;
            log(event, ms, from + "->" + current);
            if (current == Director.Phase.IDLE) {
                clear();
            }
        }
    }

    private static void abort(String reason, long ms) {
        if (DIRECTOR.phase() != Director.Phase.IDLE) {
            Director.Phase from = DIRECTOR.phase();
            DIRECTOR.stop();
            lastPhase = DIRECTOR.phase();
            log("abort", ms, "reason=" + reason + " " + from + "->" + lastPhase);
        }
        clear();
    }

    private static void clear() {
        originWorld = null;
        originPlayer = null;
        originScreen = null;
        originScreenClosed = false;
        targetPokemon = null;
        targetEntity = null;
        targetUuid = null;
        originSpecies = null;
        originForm = null;
        prevEvolving = false;
        changedSent = false;
        lastPhase = Director.Phase.IDLE;
    }

    private static void traceResources(class_310 mc, long ms) {
        if (mc.field_1687 == null) tracedWorld = null;
        if (!trace() || mc.field_1687 == null || mc.field_1687 == tracedWorld) {
            return;
        }
        tracedWorld = mc.field_1687;
        traceResource(mc, EVO_ANIM_PATH, ms);
        traceResource(mc, EVO_PARTICLE_PATH, ms);
    }

    private static void traceResource(class_310 mc, String path, long ms) {
        try {
            Optional<class_3298> opt = mc.method_1478().method_14486(class_2960.method_60655("cobblemon", path));
            if (opt.isEmpty()) {
                log("resource", ms, "id=cobblemon:" + path + " missing");
                return;
            }
            class_3298 res = opt.get();
            MessageDigest md = MessageDigest.getInstance("SHA-256");
            try (InputStream in = res.method_14482()) {
                byte[] buf = new byte[8192];
                int n;
                while ((n = in.read(buf)) >= 0) {
                    md.update(buf, 0, n);
                }
            }
            byte[] digest = md.digest();
            StringBuilder hex = new StringBuilder(16);
            for (int i = 0; i < 8 && i < digest.length; i++) {
                hex.append(String.format("%02x", digest[i] & 0xFF));
            }
            log("resource", ms, "id=cobblemon:" + path + " pack=" + res.method_14480() + " sha256=" + hex);
        } catch (Exception e) {
            log("resource_err", ms, "id=cobblemon:" + path + " err=" + e.getClass().getSimpleName());
        }
    }

    private static void log(String event, long ms, String detail) {
        if (!trace()) {
            return;
        }
        System.out.println("[pearl] serial=" + DIRECTOR.serial()
                + " ms=" + ms
                + " tick=" + tickCount
                + " frame=" + frameCount
                + " phase=" + DIRECTOR.phase()
                + " event=" + event
                + (detail == null || detail.isEmpty() ? "" : " " + detail));
    }

    private static long nowMs() {
        return System.nanoTime() / 1_000_000L;
    }

    private static boolean enabled() {
        return Boolean.parseBoolean(System.getProperty("pearl.enabled", "true"));
    }

    private static boolean cameraEnabled() {
        return Boolean.parseBoolean(System.getProperty("pearl.camera", "true"));
    }

    public static void reload() {
        abort("reload", nowMs());
        Studio.reset();
        tracedWorld = null;
    }

    public static boolean fullImpact() {
        return "true".equalsIgnoreCase(System.getProperty("pearl.impact", "true").trim());
    }

    private static boolean trace() {
        return Boolean.parseBoolean(System.getProperty("pearl.trace", "false"));
    }
    private static boolean hintSeen;
    private static long hintSerial;
    private static long hintStartMs;

    private static double smoothstep(double edge0, double edge1, double x) {
        double t = Math.clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
        return t * t * (3.0 - 2.0 * t);
    }

    public static double bars() {
        if (!locked()) {
            return 0.0;
        }
        long ms = nowMs();
        double blend = DIRECTOR.blend(ms);
        if (blend <= 0.0) {
            return 0.0;
        }
        double age = DIRECTOR.age(ms);
        if (!Double.isFinite(age)) {
            return 0.0;
        }
        double barFactor;
        if (age < 9.40 || age >= 10.85) {
            barFactor = 1.0;
        } else if (age < 9.88) {
            barFactor = 1.0 - smoothstep(9.40, 9.88, age);
        } else if (age < 10.37) {
            barFactor = 0.0;
        } else {
            barFactor = smoothstep(10.37, 10.85, age);
        }
        return blend * barFactor;
    }

    public static boolean hint() {
        if (!locked() || !DIRECTOR.active()) {
            return false;
        }
        long ms = nowMs();
        if (DIRECTOR.age(ms) >= 2.0) {
            return false;
        }
        long serial = DIRECTOR.serial();
        if (!hintSeen || serial != hintSerial) {
            hintSeen = true;
            hintSerial = serial;
            hintStartMs = ms;
        }
        long elapsed = ms - hintStartMs;
        return elapsed >= 0L && elapsed < 2500L;
    }

    public static void close() { Impact.close(); }
}
