package com.cobblemonvfx.cinema;

import java.util.Locale;

public final class Cue {
  public enum Mode { AUTO, STRICT, CLOCK }

  private static final String R = "cobblemon:evo_particles";
  private static final String W = "cobblemon:evo_wide_shock";
  private static final String S = "cobblemon:evo_smokeburst";

  private static boolean root, hasB, done;
  private static long b;
  private static double peak = -1.0;
  private static String src = "none";

  private Cue() {}

  static boolean triggered() { return hasB; }

  public static void reset() {
    root = hasB = done = false;
    b = 0L;
    peak = -1.0;
    src = "none";
  }

  private static Mode mode() {
    return switch (System.getProperty("pearl.timing", "auto").trim().toLowerCase(Locale.ROOT)) {
      case "strict" -> Mode.STRICT;
      case "clock" -> Mode.CLOCK;
      default -> Mode.AUTO;
    };
  }

  public static void signal(String id, long ms, double age) {
    if (id == null || done || hasB || mode() == Mode.CLOCK) return;
    if (R.equals(id)) {
      if (age >= -4.0 && age <= 1.0) {
        root = true;
        src = "root";
      }
      return;
    }
    if ((W.equals(id) || S.equals(id)) && age >= 8.0 && age <= 13.0) {
      b = ms;
      hasB = true;
      src = id;
    }
  }

  public static double sample(long now, double age) {
    if (done || !Double.isFinite(age)) return -1.0;
    if (!hasB) {
      Mode m = mode();
      if (m == Mode.STRICT || (m == Mode.AUTO && root) || age < 10.0) return -1.0;
      if (age >= 10.3) {
        done = true;
        src = "missed";
        return -1.0;
      }
      b = now;
      hasB = true;
      src = m == Mode.CLOCK ? "clock" : "fallback";
    }
    if (now < b) return peak;
    long dt = now - b;
    if (dt >= 300L) {
      done = true;
      return -1.0;
    }
    return peak = Math.max(peak, dt / 300.0);
  }

  public static String source() {
    return src;
  }
}

class CueTest {
  private static void ok(boolean c, String m) {
    if (!c) throw new AssertionError(m);
  }

  private static void eq(double a, double b, String m) {
    ok(Math.abs(a - b) < 1e-9, m + ":" + a + "!=" + b);
  }

  private static void prop(String v) {
    if (v == null) System.clearProperty("pearl.timing");
    else System.setProperty("pearl.timing", v);
  }

  public static void main(String[] args) {
    String prev = System.getProperty("pearl.timing");
    try {
      prop("auto");
      Cue.reset();
      ok("none".equals(Cue.source()), "init");
      Cue.signal("cobblemon:evo_particles", 0, -4.1);
      Cue.signal("cobblemon:evo_particles", 0, 1.1);
      Cue.signal("cobblemon:evo_wide_shock", 900, 7.9);
      Cue.signal("cobblemon:evo_smokeburst", 900, 13.1);
      eq(Cue.sample(950, 9.9), -1.0, "pre");
      Cue.signal("cobblemon:evo_wide_shock", 1000, 9.9);
      Cue.signal("cobblemon:evo_smokeburst", 1100, 10.0);
      eq(Cue.sample(999, 9.9), -1.0, "beforeB");
      eq(Cue.sample(1000, 10.0), 0.0, "start");
      eq(Cue.sample(1150, 10.15), 0.5, "mid");
      eq(Cue.sample(1100, 10.1), 0.5, "mono");
      eq(Cue.sample(990, 9.9), 0.5, "monoBack");
      eq(Cue.sample(1300, 10.3), -1.0, "end");
      eq(Cue.sample(1150, 10.15), -1.0, "noReopen");
      ok("cobblemon:evo_wide_shock".equals(Cue.source()), "srcW");

      Cue.reset();
      Cue.signal("cobblemon:evo_particles", 0, -4.0);
      ok("root".equals(Cue.source()), "srcR");
      eq(Cue.sample(10000, 10.0), -1.0, "wait10");
      eq(Cue.sample(10400, 10.4), -1.0, "wait104");
      Cue.signal("cobblemon:evo_smokeburst", 11200, 11.2);
      eq(Cue.sample(11350, 11.35), 0.5, "rootHit");
      ok("cobblemon:evo_smokeburst".equals(Cue.source()), "srcS");

      Cue.reset();
      eq(Cue.sample(2000, 10.0), 0.0, "fbStart");
      Cue.signal("cobblemon:evo_wide_shock", 2050, 10.05);
      eq(Cue.sample(2150, 10.15), 0.5, "fbWins");
      eq(Cue.sample(2300, 10.3), -1.0, "fbEnd");
      Cue.signal("cobblemon:evo_wide_shock", 2400, 10.4);
      eq(Cue.sample(2450, 10.45), -1.0, "fbNoRefire");
      ok("fallback".equals(Cue.source()), "srcFb");

      Cue.reset();
      eq(Cue.sample(3000, 10.31), -1.0, "skip");
      Cue.signal("cobblemon:evo_wide_shock", 3050, 10.35);
      eq(Cue.sample(3100, 10.4), -1.0, "skipNoRefire");
      ok("missed".equals(Cue.source()), "srcMiss");

      prop("strict");
      Cue.reset();
      eq(Cue.sample(4000, 10.0), -1.0, "strictNoFb");
      eq(Cue.sample(4400, 13.5), -1.0, "strictMiss");
      Cue.signal("cobblemon:evo_wide_shock", 5000, 10.5);
      eq(Cue.sample(5150, 10.65), 0.5, "strictHit");
      eq(Cue.sample(5300, 10.8), -1.0, "strictEnd");

      prop("clock");
      Cue.reset();
      Cue.signal("cobblemon:evo_particles", 0, 0.0);
      Cue.signal("cobblemon:evo_wide_shock", 5900, 9.5);
      eq(Cue.sample(6000, 10.0), 0.0, "clkStart");
      eq(Cue.sample(6150, 10.15), 0.5, "clkMid");
      eq(Cue.sample(6300, 10.3), -1.0, "clkEnd");
      ok("clock".equals(Cue.source()), "srcClk");
    } finally {
      prop(prev);
    }
  }
}
