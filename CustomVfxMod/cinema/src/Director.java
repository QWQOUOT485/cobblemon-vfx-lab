package com.cobblemonvfx.cinema;

import java.util.UUID;

public final class Director {
    public enum Phase { IDLE, PENDING, INTRO, PLAYING, REVEAL }

    private static final long PENDING_TIMEOUT_MS = 4000L;
    private static final long INTRO_TIMEOUT_MS = 3000L;
    private static final long CHANGED_MIN_MS = 9000L;
    private static final long IMPACT_START_MS = 10000L;
    private static final long IMPACT_DURATION_MS = 300L;
    private static final long IMPACT_END_MS = IMPACT_START_MS + IMPACT_DURATION_MS;
    private static final long REVEAL_MIN_MS = 10100L;
    private static final long DURATION_MS = 12250L;
    private static final long ORBIT_START_MS = 2000L;
    private static final long ORBIT_END_MS = 9580L;
    private static final double ORBIT_MAX_RAD = 0.43;
    private static final double BLEND_IN_MS = 650.0;
    private static final double BLEND_OUT_MS = 700.0;

    private Phase phase = Phase.IDLE;
    private long serial;
    private UUID target;
    private String evolution;
    private long pendingAtMs;
    private long acceptAtMs;
    private long animStartMs;
    private long lastNowMs;
    private boolean hasTime;
    private boolean changedSeen;

    public Phase phase() { return phase; }

    public long serial() { return serial; }

    public boolean active() {
        return phase == Phase.INTRO || phase == Phase.PLAYING || phase == Phase.REVEAL;
    }

    public UUID target() { return target; }

    public void request(UUID pokemon, String evolution, long nowMs) {
        if (pokemon == null || evolution == null || evolution.isBlank()) return;
        if (phase != Phase.IDLE) {
            tickAt(advance(nowMs));
            if (phase != Phase.IDLE) return;
        }
        long t = advance(nowMs);
        target = pokemon;
        this.evolution = evolution;
        pendingAtMs = t;
        changedSeen = false;
        serial++;
        phase = Phase.PENDING;
    }

    public void accepted(UUID pokemon, long nowMs) {
        if (phase == Phase.IDLE) return;
        long t = advance(nowMs);
        tickAt(t);
        if (phase != Phase.PENDING || !matches(pokemon)) return;
        acceptAtMs = t;
        phase = Phase.INTRO;
    }

    public void animation(UUID pokemon, long nowMs) {
        startAnimation(pokemon, nowMs);
    }

    public void root(UUID pokemon, long nowMs) {
        startAnimation(pokemon, nowMs);
    }

    public void changed(UUID pokemon, long nowMs) {
        if (phase == Phase.IDLE) return;
        long t = advance(nowMs);
        tickAt(t);
        if ((phase != Phase.PLAYING && phase != Phase.REVEAL) || !matches(pokemon)) return;
        long elapsed = t - animStartMs;
        if (elapsed < CHANGED_MIN_MS) return;
        changedSeen = true;
        if (elapsed >= REVEAL_MIN_MS) {
            phase = Phase.REVEAL;
        }
    }

    public void tick(long nowMs) {
        if (phase == Phase.IDLE) return;
        tickAt(advance(nowMs));
    }

    public void stop() {
        phase = Phase.IDLE;
        target = null;
        evolution = null;
        pendingAtMs = 0L;
        acceptAtMs = 0L;
        animStartMs = 0L;
        lastNowMs = 0L;
        hasTime = false;
        changedSeen = false;
    }

    public double age(long nowMs) {
        long t = readNow(nowMs);
        return switch (phase) {
            case IDLE, PENDING -> 0.0;
            case INTRO -> {
                long rem = INTRO_TIMEOUT_MS - (t - acceptAtMs);
                yield rem > 0L ? -rem / 1000.0 : 0.0;
            }
            case PLAYING, REVEAL -> Math.max(0L, t - animStartMs) / 1000.0;
        };
    }

    public double blend(long nowMs) {
        if (!active()) return 0.0;
        long t = readNow(nowMs);
        long sinceAccept = t - acceptAtMs;
        if (phase == Phase.INTRO) {
            return sinceAccept >= INTRO_TIMEOUT_MS ? 0.0 : smoothstep(sinceAccept / BLEND_IN_MS);
        }
        long elapsed = t - animStartMs;
        if (elapsed >= DURATION_MS) return 0.0;
        return smoothstep(sinceAccept / BLEND_IN_MS) * smoothstep((DURATION_MS - elapsed) / BLEND_OUT_MS);
    }

    public double orbit(long nowMs) {
        if (phase != Phase.PLAYING && phase != Phase.REVEAL) return 0.0;
        long elapsed = readNow(nowMs) - animStartMs;
        if (elapsed >= DURATION_MS || elapsed <= ORBIT_START_MS) return 0.0;
        if (elapsed >= ORBIT_END_MS) return ORBIT_MAX_RAD;
        return (elapsed - ORBIT_START_MS) / (double) (ORBIT_END_MS - ORBIT_START_MS) * ORBIT_MAX_RAD;
    }

    public double impact(long nowMs) {
        if (phase != Phase.PLAYING && phase != Phase.REVEAL) return -1.0;
        long elapsed = readNow(nowMs) - animStartMs;
        if (elapsed >= IMPACT_START_MS && elapsed < IMPACT_END_MS) {
            return (elapsed - IMPACT_START_MS) / (double) IMPACT_DURATION_MS;
        }
        return -1.0;
    }

    private void startAnimation(UUID pokemon, long nowMs) {
        if (phase == Phase.IDLE) return;
        long t = advance(nowMs);
        tickAt(t);
        if ((phase != Phase.PENDING && phase != Phase.INTRO) || !matches(pokemon)) return;
        if (phase == Phase.PENDING) {
            acceptAtMs = t;
        }
        animStartMs = t;
        phase = Phase.PLAYING;
    }

    private void tickAt(long t) {
        switch (phase) {
            case IDLE -> { }
            case PENDING -> {
                if (t - pendingAtMs > PENDING_TIMEOUT_MS) stop();
            }
            case INTRO -> {
                if (t - acceptAtMs >= INTRO_TIMEOUT_MS) stop();
            }
            case PLAYING, REVEAL -> {
                long elapsed = t - animStartMs;
                if (elapsed >= DURATION_MS) {
                    stop();
                } else if (phase == Phase.PLAYING && changedSeen && elapsed >= REVEAL_MIN_MS) {
                    phase = Phase.REVEAL;
                }
            }
        }
    }

    private boolean matches(UUID pokemon) {
        return target != null && target.equals(pokemon);
    }

    private long advance(long nowMs) {
        long t = hasTime ? Math.max(nowMs, lastNowMs) : nowMs;
        hasTime = true;
        lastNowMs = t;
        return t;
    }

    private long readNow(long nowMs) {
        return hasTime ? Math.max(nowMs, lastNowMs) : nowMs;
    }

    private static double smoothstep(double x) {
        double c = Math.max(0.0, Math.min(1.0, x));
        return c * c * (3.0 - 2.0 * c);
    }
}

class DirectorTest {
    public static void main(String[] args) {
        UUID a = UUID.fromString("00000000-0000-0000-0000-000000000001");
        UUID b = UUID.fromString("00000000-0000-0000-0000-000000000002");

        testIdleAndUnrelated(a);
        testPendingTimeoutAndBoundary(a, b);
        testIntroTimeoutAndNegativeAge(a, b);
        testDuplicatesAndRootFirst(a, b);
        testSkipAccepted(a, b);
        testChangedAndNoIndefiniteWait(a, b);
        testCurves(a);
        testStopAndMonotonic(a);
        testFps(a, 30);
        testFps(a, 60);
        testFps(a, 144);
        testDroppedFramesNeverReplay(a);
    }

    private static void testIdleAndUnrelated(UUID a) {
        Director d = new Director();
        check(d.phase() == Director.Phase.IDLE && d.serial() == 0L && !d.active() && d.target() == null, "init");
        check(d.age(0) == 0.0 && d.blend(0) == 0.0 && d.orbit(0) == 0.0 && d.impact(0) == -1.0, "idle queries");
        d.accepted(a, 100);
        d.animation(a, 110);
        d.root(a, 120);
        d.changed(a, 130);
        d.tick(200);
        check(d.phase() == Director.Phase.IDLE && d.serial() == 0L, "unrelated ignored");
        d.request(null, "evo", 100);
        d.request(a, null, 100);
        d.request(a, "   ", 100);
        check(d.phase() == Director.Phase.IDLE && d.serial() == 0L, "invalid request ignored");
    }

    private static void testPendingTimeoutAndBoundary(UUID a, UUID b) {
        Director d = new Director();
        d.request(a, "ivysaur", 1000);
        check(d.phase() == Director.Phase.PENDING && d.serial() == 1L && !d.active() && a.equals(d.target()), "pending");
        d.request(b, "wartortle", 1500);
        check(a.equals(d.target()) && d.serial() == 1L, "other request blocked");
        d.accepted(b, 2000);
        check(d.phase() == Director.Phase.PENDING, "wrong uuid accepted");
        d.tick(5000);
        check(d.phase() == Director.Phase.PENDING, "pending valid at 4s");
        d.tick(5001);
        check(d.phase() == Director.Phase.IDLE && d.target() == null, "pending expired >4s");

        d.request(a, "ivysaur", 1000);
        d.accepted(a, 5000);
        check(d.phase() == Director.Phase.INTRO && d.serial() == 2L, "accepted at exact 4s");
    }

    private static void testIntroTimeoutAndNegativeAge(UUID a, UUID b) {
        Director d = new Director();
        d.request(a, "ivysaur", 0);
        d.accepted(a, 100);
        check(d.phase() == Director.Phase.INTRO && d.active(), "intro active");
        check(d.age(100) < 0.0 && d.age(1600) < 0.0 && d.age(1600) > d.age(100), "intro age negative rising");
        check(d.orbit(1500) == 0.0 && d.impact(1500) == -1.0, "intro orbit/impact");
        d.animation(b, 500);
        d.root(b, 600);
        d.changed(a, 700);
        check(d.phase() == Director.Phase.INTRO, "wrong uuid/changed ignored in intro");
        d.tick(3099);
        check(d.phase() == Director.Phase.INTRO && d.age(3099) < 0.0, "intro still alive at 2999ms");
        d.tick(3100);
        check(d.phase() == Director.Phase.IDLE && !d.active(), "intro expires at 3000ms");
    }

    private static void testDuplicatesAndRootFirst(UUID a, UUID b) {
        Director d = new Director();
        d.request(a, "ivysaur", 100);
        d.request(a, "ivysaur", 200);
        check(d.serial() == 1L, "dup request");
        d.accepted(a, 500);
        d.accepted(a, 900);
        near(d.blend(1150), 1.0, "dup accepted keeps acceptAtMs");
        d.root(a, 1000);
        check(d.phase() == Director.Phase.PLAYING, "root starts playing");
        d.animation(a, 2000);
        d.root(a, 2500);
        d.animation(b, 2600);
        near(d.age(3000), 2.0, "dup animation/root cannot reset start");
    }

    private static void testSkipAccepted(UUID a, UUID b) {
        Director d = new Director();
        d.request(a, "ivysaur", 100);
        d.animation(b, 200);
        check(d.phase() == Director.Phase.PENDING, "wrong uuid animation in pending");
        d.animation(a, 400);
        check(d.phase() == Director.Phase.PLAYING && d.active(), "skip accepted via animation");
        near(d.age(400), 0.0, "age 0 at start");
        near(d.blend(725), 0.5, "blend midpoint from skip");
        d.accepted(a, 500);
        near(d.blend(1050), 1.0, "late accepted ignored");
        d.stop();

        d.request(a, "charmeleon", 1000);
        d.root(a, 1500);
        check(d.phase() == Director.Phase.PLAYING, "skip accepted via root");
        near(d.age(2500), 1.0, "root skip age");
    }

    private static void testChangedAndNoIndefiniteWait(UUID a, UUID b) {
        Director d = new Director();
        d.request(a, "ivysaur", 0);
        d.accepted(a, 0);
        d.animation(a, 1000);
        d.changed(a, 9999);
        d.tick(11100);
        check(d.phase() == Director.Phase.PLAYING, "changed before 9.0 ignored");
        d.changed(b, 11200);
        check(d.phase() == Director.Phase.PLAYING, "wrong uuid changed ignored");
        d.changed(a, 10000); // clamped to 11200 >= 10.1s
        check(d.phase() == Director.Phase.REVEAL, "changed promoted via clamped monotonic time");
        d.tick(13249);
        check(d.phase() == Director.Phase.REVEAL, "reveal alive at 12.249s");
        d.tick(13250);
        check(d.phase() == Director.Phase.IDLE, "exit at 12.25s");

        // Buffered between 9.0 and 10.1
        d.request(a, "venusaur", 0);
        d.accepted(a, 0);
        d.animation(a, 1000);
        d.changed(a, 10000);
        check(d.phase() == Director.Phase.PLAYING, "changed at 9.0 waits for 10.1");
        d.tick(11099);
        check(d.phase() == Director.Phase.PLAYING, "still playing at 10.099");
        d.tick(11100);
        check(d.phase() == Director.Phase.REVEAL, "reveal at 10.1");
        d.stop();

        // No changed ever -> no indefinite wait
        d.request(a, "blastoise", 0);
        d.accepted(a, 0);
        d.animation(a, 0);
        d.tick(12249);
        check(d.phase() == Director.Phase.PLAYING, "still playing without changed");
        d.tick(12250);
        check(d.phase() == Director.Phase.IDLE, "exits without changed at 12.25s");
        d.animation(a, 12260);
        d.root(a, 12270);
        d.changed(a, 12280);
        check(d.phase() == Director.Phase.IDLE, "no replay after exit");
    }

    private static void testCurves(UUID a) {
        Director d = new Director();
        d.request(a, "raichu", 0);
        d.accepted(a, 100);
        near(d.blend(100), 0.0, "blend start");
        near(d.blend(425), 0.5, "blend in mid");
        near(d.blend(750), 1.0, "blend in end");
        d.animation(a, 1000);
        near(d.orbit(3000), 0.0, "orbit start");
        near(d.orbit(6790), 0.215, "orbit mid");
        near(d.orbit(10580), 0.43, "orbit end");
        near(d.orbit(12000), 0.43, "orbit hold");
        check(d.impact(10999) == -1.0, "impact before");
        near(d.impact(11000), 0.0, "impact start inclusive");
        near(d.impact(11150), 0.5, "impact mid");
        double last = d.impact(11299);
        check(last > 0.99 && last < 1.0, "impact end exclusive");
        check(d.impact(11300) == -1.0, "impact after");
        near(d.blend(12550), 1.0, "blend out start");
        near(d.blend(12900), 0.5, "blend out mid");
        near(d.blend(13250), 0.0, "blend out end");
        near(d.orbit(13250), 0.0, "orbit after exit");
    }

    private static void testStopAndMonotonic(UUID a) {
        Director d = new Director();
        d.request(a, "pichu", 500);
        d.accepted(a, 600);
        d.stop();
        check(d.phase() == Director.Phase.IDLE && !d.active() && d.target() == null, "stopped");
        d.animation(a, 700);
        check(d.phase() == Director.Phase.IDLE, "no start after stop");
        d.request(a, "pikachu", 0);
        check(d.serial() == 2L && d.phase() == Director.Phase.PENDING, "new request after stop");
        d.accepted(a, 0);
        d.animation(a, 100);
        d.tick(10400);
        check(d.impact(10100) == -1.0, "backwards time never replays impact");
    }

    private static void testFps(UUID a, int fps) {
        Director d = new Director();
        long start = 1000L;
        d.request(a, "evo", 0);
        d.accepted(a, 500);
        d.animation(a, start);
        boolean inPulse = false;
        int episodes = 0;
        long firstPulseAt = -1L;
        double firstPulseVal = -1.0;
        double prevPulse = -1.0;
        int pulseFrames = 0;
        for (int frame = 0; ; frame++) {
            long t = start + Math.round(frame * 1000.0 / fps);
            d.tick(t);
            double imp = d.impact(t);
            if (imp >= 0.0) {
                check(imp < 1.0, "impact < 1 at " + fps + "fps");
                if (!inPulse) {
                    inPulse = true;
                    episodes++;
                    firstPulseAt = t;
                    firstPulseVal = imp;
                } else {
                    check(imp >= prevPulse, "impact monotonic at " + fps + "fps");
                }
                prevPulse = imp;
                pulseFrames++;
            } else {
                inPulse = false;
            }
            if (t >= start + 12250L) break;
        }
        check(d.phase() == Director.Phase.IDLE, "finished at " + fps + "fps");
        check(episodes == 1, "one episode at " + fps + "fps, got " + episodes);
        check(pulseFrames > 0, "pulse rendered at " + fps + "fps");
        check(firstPulseAt == start + 10000L, "first peak at 10s for " + fps + "fps");
        near(firstPulseVal, 0.0, "first peak value 0 at " + fps + "fps");
    }

    private static void testDroppedFramesNeverReplay(UUID a) {
        Director d = new Director();
        d.request(a, "evo", 0);
        d.accepted(a, 0);
        d.animation(a, 1000);
        d.tick(10990);
        check(d.impact(10990) == -1.0, "before drop");
        d.tick(11400);
        check(d.impact(11400) == -1.0, "after drop");
        d.animation(a, 11450);
        d.root(a, 11460);
        d.tick(11500);
        check(d.impact(11500) == -1.0, "dropped pulse never replays");
    }

    private static void near(double actual, double expected, String msg) {
        check(Math.abs(actual - expected) <= 1e-9, msg + " expected=" + expected + " actual=" + actual);
    }

    private static void check(boolean ok, String msg) {
        if (!ok) throw new AssertionError(msg);
    }
}
