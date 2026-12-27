package com.cobblemonvfx.cinema;

import static org.lwjgl.opengl.GL33C.*;

final class Impact {
    private static final String VS = """
        #version 150
        out vec2 vUv;
        void main() {
            vec2 p = vec2(gl_VertexID == 1 ? 2.0 : 0.0, gl_VertexID == 2 ? 2.0 : 0.0);
            vUv = p;
            gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
        }
        """;

    private static final String FS = """
        #version 150

        in vec2 vUv;
        out vec4 fragColor;

        uniform sampler2D uScene;
        uniform vec2 uCenter;
        uniform vec2 uRes;
        uniform float uPhase;

        const float PI = 3.14159265359;
        const float TAU = 6.28318530718;
        const float INV_TAU = 0.15915494309;

        float hash11(float x) {
            x = fract(x * 0.1031);
            x *= x + 33.33;
            x *= x + x;
            return fract(x);
        }

        float angDiff(float a, float b) {
            float d = a - b;
            return d - TAU * floor((d + PI) * INV_TAU);
        }

        float triWave(float x) {
            return abs(fract(x * INV_TAU) * 2.0 - 1.0) * 2.0 - 1.0;
        }

        float angJagged(float a, float count, float seed) {
            float u = fract((a + PI) * INV_TAU);
            float fi = u * count;
            float i0 = floor(fi);
            float i1 = mod(i0 + 1.0, count);
            float f = fi - i0;
            return mix(hash11(i0 + seed * 17.31), hash11(i1 + seed * 17.31), f);
        }

        float crackSeg(vec2 p, vec2 a, vec2 b, float wA, float wB) {
            vec2 pa = p - a;
            vec2 ba = b - a;
            float denom = max(dot(ba, ba), 1e-6);
            float h = clamp(dot(pa, ba) / denom, 0.0, 1.0);
            vec2 d = pa - ba * h;
            float w = mix(wA, wB, h);
            return step(dot(d, d), w * w);
        }

        float crackBolt(vec2 p, vec2 a, vec2 b, float bend, float wA, float wB) {
            vec2 ba = b - a;
            float len = max(length(ba), 1e-5);
            vec2 nrm = vec2(-ba.y, ba.x) / len;
            vec2 mid = mix(a, b, 0.46) + nrm * bend;
            float wM = mix(wA, wB, 0.52);
            return max(crackSeg(p, a, mid, wA, wM), crackSeg(p, mid, b, wM, wB));
        }

        float arcSlash(float r, float ang, float rBase, float cAng, float halfSpan, float maxW, float skew, float tilt) {
            float da = angDiff(ang, cAng);
            float u = da / max(halfSpan, 1e-4);
            if (abs(u) >= 1.0) {
                return 0.0;
            }
            float blade = (u < skew)
                    ? (u + 1.0) / max(1.0 + skew, 0.05)
                    : (1.0 - u) / max(1.0 - skew, 0.05);
            blade = clamp(blade, 0.0, 1.0);
            float rCur = rBase + u * tilt;
            float w = maxW * blade * blade;
            return step(abs(r - rCur), w);
        }

        float splinterRay(
                float r,
                float ang,
                float rEdge,
                float maxR,
                float cAng,
                float rGap,
                float wIn,
                float wOut,
                float compSide,
                float compOff,
                float compPxW,
                float splitCut
        ) {
            float rStart = rEdge + rGap;
            float rEnd = maxR * 1.20;
            if (r < rStart || r > rEnd) {
                return 0.0;
            }
            float t = clamp((r - rStart) / max(rEnd - rStart, 0.001), 0.0, 1.0);
            float hw = mix(wIn, wOut, t);
            float da = angDiff(ang, cAng);
            float ray = step(abs(da), hw);
            if (splitCut > 0.0 && t > 0.24) {
                float splitPos = splitCut * hw;
                float splitW = 0.0032 * (0.4 + 0.6 * t);
                float carve = step(abs(da - splitPos), splitW);
                ray *= (1.0 - carve);
            }
            float comp = 0.0;
            if (r > rStart + 0.016) {
                float compAng = cAng + compSide * (hw * 1.28 + compOff);
                float daC = abs(angDiff(ang, compAng)) * r;
                float cW = compPxW * (0.55 + 0.55 * t);
                comp = step(daC, cW);
            }
            return max(ray, comp);
        }

        float shardMask(
                float r,
                float ang,
                float r0,
                float r1,
                float cAng,
                float w0,
                float w1,
                float skew,
                float padR,
                float padA
        ) {
            float rr0 = r0 - padR;
            float rr1 = r1 + padR;
            if (r < rr0 || r > rr1) {
                return 0.0;
            }
            float span = max(r1 - r0, 1e-4);
            float t = (r - r0) / span;
            float tc = clamp(t, 0.0, 1.0);
            float da = angDiff(ang, cAng + skew * tc);
            float hw = mix(w0, w1, tc) + padA;
            float cap = 1.0;
            if (t < 0.0) {
                cap = clamp(1.0 + t * 4.5, 0.0, 1.0);
            } else if (t > 1.0) {
                cap = clamp(1.0 - (t - 1.0) * 4.5, 0.0, 1.0);
            }
            return step(abs(da), hw * cap);
        }

        float notchBite(float ang, float cAng, float halfSpan, float depth) {
            float da = abs(angDiff(ang, cAng));
            return depth * clamp(1.0 - da / max(halfSpan, 1e-4), 0.0, 1.0);
        }

        float sobelEdge(vec2 uv, vec2 stepUv, vec3 centerRgb, out vec3 avgCard) {
            vec3 sTL = texture(uScene, clamp(uv + vec2(-1.0, -1.0) * stepUv, 0.0, 1.0)).rgb;
            vec3 sTC = texture(uScene, clamp(uv + vec2( 0.0, -1.0) * stepUv, 0.0, 1.0)).rgb;
            vec3 sTR = texture(uScene, clamp(uv + vec2( 1.0, -1.0) * stepUv, 0.0, 1.0)).rgb;
            vec3 sML = texture(uScene, clamp(uv + vec2(-1.0,  0.0) * stepUv, 0.0, 1.0)).rgb;
            vec3 sMR = texture(uScene, clamp(uv + vec2( 1.0,  0.0) * stepUv, 0.0, 1.0)).rgb;
            vec3 sBL = texture(uScene, clamp(uv + vec2(-1.0,  1.0) * stepUv, 0.0, 1.0)).rgb;
            vec3 sBC = texture(uScene, clamp(uv + vec2( 0.0,  1.0) * stepUv, 0.0, 1.0)).rgb;
            vec3 sBR = texture(uScene, clamp(uv + vec2( 1.0,  1.0) * stepUv, 0.0, 1.0)).rgb;
            avgCard = (sTC + sML + sMR + sBC) * 0.25;
            vec3 gx = -sTL - 2.0 * sML - sBL + sTR + 2.0 * sMR + sBR;
            vec3 gy = -sTL - 2.0 * sTC - sTR + sBL + 2.0 * sBC + sBR;
            return sqrt(dot(gx, gx) + dot(gy, gy)) * 0.25 + length(centerRgb - avgCard) * 0.12;
        }

        vec3 evalStage1(vec2 p, float r, float ang, float maxR, vec2 px, vec3 scene, float phase) {
            float st1 = clamp(phase / 0.1667, 0.0, 0.9999);
            float f1 = floor(st1 * 3.0);
            float sphereR = 0.216 + f1 * 0.0145;

            float rimJag = (angJagged(ang, 18.0, 1.7 + f1 * 2.3) - 0.5) * 0.024
                    + (angJagged(ang, 44.0, 6.1 + f1 * 1.9) - 0.5) * 0.011;
            float bites = notchBite(ang, 0.54 + f1 * 0.06, 0.18, 0.018)
                    + notchBite(ang, 2.18 - f1 * 0.05, 0.22, 0.022)
                    + notchBite(ang, -1.52 + f1 * 0.04, 0.17, 0.016);
            float rEdge = sphereR + rimJag - bites;

            float ink = 0.0;

            vec3 dummyAvg;
            float landGrad = sobelEdge(vUv, px * 1.7, scene, dummyAvg);
            float landmarks = step(0.43, landGrad) * step(rEdge + 0.026, r);
            ink = max(ink, landmarks);

            float rays = 0.0;
            float fk = (f1 - 1.0) * 0.028;
            // 4 bold chunks, 4 medium shards, 4 thin hairline streaks (asymmetric, non-sunburst)
            rays = max(rays, splinterRay(r, ang, rEdge, maxR,  0.11 + fk,        0.002, 0.007, 0.056,  1.0, 0.016, 0.0030,  0.22));
            rays = max(rays, splinterRay(r, ang, rEdge, maxR,  0.36 - fk * 0.6,  0.022, 0.002, 0.007, -1.0, 0.012, 0.0020,  0.00));
            rays = max(rays, splinterRay(r, ang, rEdge, maxR,  0.94 + fk * 0.8,  0.008, 0.004, 0.024,  1.0, 0.014, 0.0024,  0.00));
            rays = max(rays, splinterRay(r, ang, rEdge, maxR,  1.22 - fk,        0.002, 0.006, 0.048, -1.0, 0.018, 0.0028, -0.26));
            rays = max(rays, splinterRay(r, ang, rEdge, maxR,  1.62 + fk * 0.7,  0.026, 0.002, 0.006,  1.0, 0.012, 0.0019,  0.00));
            rays = max(rays, splinterRay(r, ang, rEdge, maxR,  2.40 - fk * 0.9,  0.002, 0.008, 0.064, -1.0, 0.020, 0.0032,  0.18));
            rays = max(rays, splinterRay(r, ang, rEdge, maxR,  2.69 + fk * 0.6,  0.012, 0.003, 0.020,  1.0, 0.013, 0.0023,  0.00));
            rays = max(rays, splinterRay(r, ang, rEdge, maxR, -3.05 - fk * 0.7,  0.024, 0.002, 0.008, -1.0, 0.012, 0.0020,  0.00));
            rays = max(rays, splinterRay(r, ang, rEdge, maxR, -2.19 + fk,        0.006, 0.004, 0.028,  1.0, 0.015, 0.0025,  0.00));
            rays = max(rays, splinterRay(r, ang, rEdge, maxR, -1.78 - fk * 0.5,  0.020, 0.002, 0.006, -1.0, 0.011, 0.0018,  0.00));
            rays = max(rays, splinterRay(r, ang, rEdge, maxR, -1.31 + fk * 0.9,  0.002, 0.007, 0.052,  1.0, 0.017, 0.0029, -0.20));
            rays = max(rays, splinterRay(r, ang, rEdge, maxR, -0.74 - fk * 0.8,  0.010, 0.003, 0.019, -1.0, 0.014, 0.0022,  0.00));
            ink = max(ink, rays * step(rEdge + 0.002, r));

            float arcs = 0.0;
            float aOut = f1 * 0.013;
            arcs = max(arcs, arcSlash(r, ang, sphereR + 0.044 + aOut,         0.62 + f1 * 0.05, 0.44, 0.015,  0.34,  0.022));
            arcs = max(arcs, arcSlash(r, ang, sphereR + 0.098 + aOut * 1.2,   1.18 - f1 * 0.06, 0.30, 0.006, -0.40, -0.016));
            arcs = max(arcs, arcSlash(r, ang, sphereR + 0.056 + aOut,         2.08 + f1 * 0.04, 0.56, 0.020, -0.26,  0.026));
            arcs = max(arcs, arcSlash(r, ang, sphereR + 0.142 + aOut * 1.4,   2.86 - f1 * 0.05, 0.34, 0.005,  0.46, -0.018));
            arcs = max(arcs, arcSlash(r, ang, sphereR + 0.050 + aOut,        -2.28 + f1 * 0.06, 0.48, 0.017,  0.30,  0.024));
            arcs = max(arcs, arcSlash(r, ang, sphereR + 0.114 + aOut * 1.2,  -1.04 - f1 * 0.05, 0.62, 0.010, -0.35, -0.018));
            arcs = max(arcs, arcSlash(r, ang, sphereR + 0.070 + aOut,        -0.18 + f1 * 0.07, 0.28, 0.013,  0.48,  0.014));
            arcs = max(arcs, arcSlash(r, ang, sphereR + 0.168 + aOut * 1.5,   1.64 + f1 * 0.04, 0.24, 0.004,  0.20,  0.012));
            ink = max(ink, arcs * step(rEdge + 0.014, r));

            // Keep central core ink-black; only shallow fractured edge ticks nick the outer zone
            if (r < rEdge) {
                ink = 0.0;
                if (r > sphereR * 0.64) {
                    float rimNicks = 0.0;
                    rimNicks = max(rimNicks, crackBolt(p, vec2(cos(0.11), sin(0.11)) * rEdge, vec2(cos(0.16), sin(0.16)) * (sphereR * 0.72), 0.012, 0.005, 0.001));
                    rimNicks = max(rimNicks, crackBolt(p, vec2(cos(2.40), sin(2.40)) * rEdge, vec2(cos(2.33), sin(2.33)) * (sphereR * 0.69), -0.014, 0.005, 0.001));
                    rimNicks = max(rimNicks, crackBolt(p, vec2(cos(-1.31), sin(-1.31)) * rEdge, vec2(cos(-1.25), sin(-1.25)) * (sphereR * 0.74), 0.010, 0.004, 0.001));
                    rimNicks = max(rimNicks, crackBolt(p, vec2(cos(1.22), sin(1.22)) * rEdge, vec2(cos(1.28), sin(1.28)) * (sphereR * 0.77), -0.009, 0.003, 0.001));
                    ink = rimNicks;
                }
            }

            float wSeg = angJagged(ang, 15.0, 9.3 + f1 * 3.1);
            float rimOutW = 0.004 + 0.022 * pow(max(wSeg, 0.0), 1.7);
            float rimInW = 0.002 + 0.006 * angJagged(ang, 28.0, 14.2 + f1);
            float fragKeep = step(0.19, angJagged(ang, 26.0, 21.5 + f1 * 4.7));
            float rimMain = step(rEdge - rimInW, r) * step(r, rEdge + rimOutW) * fragKeep;

            float echoKeep = step(0.62, angJagged(ang, 19.0, 33.0 + f1 * 2.1));
            float rimEcho = step(rEdge + rimOutW + 0.006, r) * step(r, rEdge + rimOutW + 0.011) * echoKeep;

            ink = max(ink, max(rimMain, rimEcho));
            return vec3(ink);
        }

        vec3 evalStage2(vec2 p, float r, float ang, vec2 px, vec3 scene, float f2) {
            float m2 = f2 * 0.5;
            float sphereR2 = mix(0.256, 0.292, m2);

            float rimJag = (angJagged(ang, 17.0, 3.2 + f2 * 2.7) - 0.5) * 0.028
                    + (angJagged(ang, 41.0, 8.4 + f2 * 2.1) - 0.5) * 0.012;
            float bites = notchBite(ang, 0.62 + f2 * 0.04, 0.20, 0.022)
                    + notchBite(ang, 2.26 - f2 * 0.05, 0.24, 0.025)
                    + notchBite(ang, -1.46 + f2 * 0.04, 0.19, 0.020);
            float rEdge2 = sphereR2 + rimJag - bites;

            float rimOutW = 0.006 + 0.022 * pow(max(angJagged(ang, 14.0, 61.0 + f2 * 2.0), 0.0), 1.4);
            float rimInW = 0.004 + 0.008 * angJagged(ang, 24.0, 67.0 + f2);
            float rimBreak = step(0.26, angJagged(ang, 18.0, 71.0 + f2 * 3.0));

            // Strictly local concentrated white collar behind the emerging silhouette (no global white/sky)
            float collarSpan = 0.030 + 0.068 * pow(max(angJagged(ang, 17.0, 41.0 + f2 * 2.1), 0.0), 1.5)
                    + 0.036 * pow(max(angJagged(ang, 37.0, 53.0 + f2 * 1.7), 0.0), 2.2);
            float whiteBg = step(rEdge2 - 0.008, r) * step(r, rEdge2 + collarSpan);

            float sMove = m2 * 0.088;
            float shardHalo = 0.0;
            float shardInk = 0.0;

            float s0r0 = sphereR2 + 0.022 + sMove;
            float s0r1 = s0r0 + 0.20 + m2 * 0.05;
            shardHalo = max(shardHalo, shardMask(r, ang, s0r0, s0r1,  0.22, 0.034, 0.004,  0.03, 0.018, 0.014));
            shardInk  = max(shardInk,  shardMask(r, ang, s0r0, s0r1,  0.22, 0.034, 0.004,  0.03, 0.000, 0.000));

            float s1r0 = sphereR2 + 0.036 + sMove * 0.85;
            float s1r1 = s1r0 + 0.14 + m2 * 0.04;
            shardHalo = max(shardHalo, shardMask(r, ang, s1r0, s1r1,  0.96, 0.022, 0.003, -0.04, 0.015, 0.012));
            shardInk  = max(shardInk,  shardMask(r, ang, s1r0, s1r1,  0.96, 0.022, 0.003, -0.04, 0.000, 0.000));

            float s2r0 = sphereR2 + 0.018 + sMove * 1.05;
            float s2r1 = s2r0 + 0.17 + m2 * 0.04;
            shardHalo = max(shardHalo, shardMask(r, ang, s2r0, s2r1,  1.74, 0.026, 0.003,  0.05, 0.016, 0.013));
            shardInk  = max(shardInk,  shardMask(r, ang, s2r0, s2r1,  1.74, 0.026, 0.003,  0.05, 0.000, 0.000));

            float s3r0 = sphereR2 + 0.028 + sMove * 1.15;
            float s3r1 = s3r0 + 0.22 + m2 * 0.06;
            shardHalo = max(shardHalo, shardMask(r, ang, s3r0, s3r1,  2.52, 0.038, 0.005, -0.03, 0.020, 0.015));
            shardInk  = max(shardInk,  shardMask(r, ang, s3r0, s3r1,  2.52, 0.038, 0.005, -0.03, 0.000, 0.000));

            float s4r0 = sphereR2 + 0.032 + sMove * 0.90;
            float s4r1 = s4r0 + 0.15 + m2 * 0.04;
            shardHalo = max(shardHalo, shardMask(r, ang, s4r0, s4r1, -2.76, 0.024, 0.003,  0.04, 0.015, 0.012));
            shardInk  = max(shardInk,  shardMask(r, ang, s4r0, s4r1, -2.76, 0.024, 0.003,  0.04, 0.000, 0.000));

            float s5r0 = sphereR2 + 0.020 + sMove * 1.00;
            float s5r1 = s5r0 + 0.19 + m2 * 0.05;
            shardHalo = max(shardHalo, shardMask(r, ang, s5r0, s5r1, -1.86, 0.030, 0.004, -0.05, 0.017, 0.013));
            shardInk  = max(shardInk,  shardMask(r, ang, s5r0, s5r1, -1.86, 0.030, 0.004, -0.05, 0.000, 0.000));

            float s6r0 = sphereR2 + 0.038 + sMove * 0.80;
            float s6r1 = s6r0 + 0.13 + m2 * 0.04;
            shardHalo = max(shardHalo, shardMask(r, ang, s6r0, s6r1, -0.78, 0.020, 0.003,  0.03, 0.014, 0.011));
            shardInk  = max(shardInk,  shardMask(r, ang, s6r0, s6r1, -0.78, 0.020, 0.003,  0.03, 0.000, 0.000));

            float val = max(whiteBg, shardHalo);
            // Invert shards to ink-black floating over concentrated white back-spill
            val *= (1.0 - shardInk);

            // Bright raised cracked shell revealing extracted texture from the real original orb
            if (r < rEdge2 + rimOutW) {
                if (r < rEdge2 - rimInW) {
                    vec3 avgCard;
                    float orbEdge = sobelEdge(vUv, px * 1.15, scene, avgCard);
                    float cyanRelief = dot(scene - avgCard, vec3(0.20, 0.48, 0.32));

                    vec2 np = clamp(p / max(sphereR2, 0.01), vec2(-1.0), vec2(1.0));
                    float nz = sqrt(max(0.0, 1.0 - dot(np, np)));
                    vec3 nrm = vec3(np, nz);
                    float ndl = dot(nrm, vec3(-0.4811, 0.5513, 0.6816));

                    float shellVal = 1.0;
                    // Hard paper-cut lower-right crescent hatching for raised 3D shell volume
                    float inShadow = step(ndl, 0.16) * step(sphereR2 * 0.54, r);
                    float hatch = step(0.50, fract((p.x * 0.85 - p.y * 0.55) * 108.0));
                    shellVal = mix(shellVal, 1.0 - hatch, inShadow);
                    shellVal *= (1.0 - step(ndl, -0.14) * step(sphereR2 * 0.68, r));

                    // Real orb edges and dark creases carved as crisp ink lines onto the bright shell
                    float orbInk = step(0.15, orbEdge) + step(cyanRelief, -0.026);
                    shellVal = mix(shellVal, 0.0, clamp(orbInk, 0.0, 1.0));
                    // Bright specular ridges from real orb highlight crests survive inside shadow hatch
                    float orbCrest = step(0.028, cyanRelief) * inShadow;
                    shellVal = max(shellVal, orbCrest);

                    // Shattering cracks across the raised shell
                    float cw = mix(0.85, 1.35, m2);
                    vec2 hub = vec2(-0.022, 0.018);
                    float crk = 0.0;
                    crk = max(crk, crackBolt(p, hub, vec2(cos(0.32), sin(0.32)) * (rEdge2 + 0.03),  0.022, 0.003 * cw, 0.011 * cw));
                    crk = max(crk, crackBolt(p, hub, vec2(cos(1.38), sin(1.38)) * (rEdge2 + 0.03), -0.020, 0.003 * cw, 0.009 * cw));
                    crk = max(crk, crackBolt(p, hub, vec2(cos(2.38), sin(2.38)) * (rEdge2 + 0.03),  0.026, 0.004 * cw, 0.012 * cw));
                    crk = max(crk, crackBolt(p, hub, vec2(cos(-2.55), sin(-2.55)) * (rEdge2 + 0.03), -0.018, 0.002 * cw, 0.008 * cw));
                    crk = max(crk, crackBolt(p, hub, vec2(cos(-1.42), sin(-1.42)) * (rEdge2 + 0.03),  0.024, 0.003 * cw, 0.010 * cw));
                    crk = max(crk, crackBolt(p, hub, vec2(cos(-0.48), sin(-0.48)) * (rEdge2 + 0.03), -0.016, 0.002 * cw, 0.007 * cw));
                    // Branching hairline cracks
                    crk = max(crk, crackBolt(p, vec2(0.08, 0.04), vec2(0.20, 0.16), -0.014, 0.0035 * cw, 0.001));
                    crk = max(crk, crackBolt(p, vec2(-0.10, 0.08), vec2(-0.24, 0.03), 0.015, 0.0035 * cw, 0.001));
                    crk = max(crk, crackBolt(p, vec2(-0.04, -0.09), vec2(0.08, -0.22), -0.012, 0.003 * cw, 0.001));

                    val = shellVal * (1.0 - crk);
                }

                // Inverted broken circular rim in pure ink-black over the white collar
                float blackRim = step(rEdge2 - rimInW, r) * step(r, rEdge2 + rimOutW) * rimBreak;
                val *= (1.0 - blackRim);
            }

            return vec3(val);
        }

        void main() {
            vec4 sceneTex = texture(uScene, vUv);
            vec3 scene = sceneTex.rgb;

            vec2 safeRes = max(uRes, vec2(1.0));
            vec2 px = 1.0 / safeRes;
            float aspect = safeRes.x / safeRes.y;

            vec2 p = (vUv - uCenter) * vec2(aspect, 1.0);
            float r = length(p);
            float ang = (r > 1e-5) ? atan(p.y, p.x) : 0.0;

            vec2 c0 = (vec2(0.0, 0.0) - uCenter) * vec2(aspect, 1.0);
            vec2 c1 = (vec2(1.0, 0.0) - uCenter) * vec2(aspect, 1.0);
            vec2 c2 = (vec2(0.0, 1.0) - uCenter) * vec2(aspect, 1.0);
            vec2 c3 = (vec2(1.0, 1.0) - uCenter) * vec2(aspect, 1.0);
            float maxR = max(max(length(c0), length(c1)), max(length(c2), length(c3)));

            float phase = clamp(uPhase, 0.0, 1.0);
            vec3 outCol;

            if (phase < 0.1667) {
                outCol = evalStage1(p, r, ang, maxR, px, scene, phase);
            } else if (phase < 0.3333) {
                float st2 = clamp((phase - 0.1667) / 0.1667, 0.0, 0.9999);
                float f2 = floor(st2 * 3.0);
                outCol = evalStage2(p, r, ang, px, scene, f2);
            } else {
                float st3 = clamp((phase - 0.3333) / 0.6667, 0.0, 1.0);
                float ease = 1.0 - pow(max(1.0 - st3, 0.0), 1.65);
                float baseR = mix(0.08, maxR + 0.24, ease);

                float jag = (angJagged(ang + st3 * 1.15, 20.0, 5.2) - 0.5) * 0.15
                        + (angJagged(ang - st3 * 0.75, 46.0, 13.4) - 0.5) * 0.065;
                float wGold = 0.020 + 0.036 * angJagged(ang - st3 * 0.90, 15.0, 29.1);

                float wipeOut = baseR + jag;
                float wipeIn = wipeOut - wGold;
                float lipW = 0.009;

                if (r < wipeIn) {
                    outCol = scene;
                } else if (r < wipeOut) {
                    vec3 goldMain = vec3(1.0, 0.78, 0.12);
                    vec3 goldShade = vec3(0.95, 0.52, 0.03);
                    vec3 goldHot = vec3(1.0, 0.96, 0.70);

                    float facet = step(0.32, triWave(10.0 * ang + st3 * 11.0));
                    vec3 gCol = mix(goldMain, goldShade, facet);

                    float flash = step(0.45, triWave(6.0 * ang - st3 * 9.0));
                    float glintW = wGold * mix(0.24, 0.50, flash);
                    float glint = step(r, wipeIn + glintW);
                    outCol = mix(gCol, goldHot, glint);
                } else if (r < wipeOut + lipW) {
                    outCol = vec3(0.0);
                } else {
                    outCol = evalStage2(p, r, ang, px, scene, 2.0);
                }
            }

            fragColor = vec4(outCol, sceneTex.a);
        }
        """;

    private static int program, vao, tex, texW, texH;
    private static int uScene = -1, uPhase = -1, uCenter = -1, uRes = -1;
    private static boolean disabled;

    private Impact() {}

    static void draw(int framebuffer, int w, int h, double phase, float cx, float cy) {
        if (disabled || framebuffer < 0 || w <= 0 || h <= 0 || !Double.isFinite(phase) || phase < 0.0 || phase >= 1.0) return;
        float scx = Float.isFinite(cx) ? cx : 0.5f;
        float scy = Float.isFinite(cy) ? cy : 0.5f;
        int prevActive = glGetInteger(GL_ACTIVE_TEXTURE);
        glActiveTexture(GL_TEXTURE0);
        int prevTex0 = glGetInteger(GL_TEXTURE_BINDING_2D);
        boolean samplers = org.lwjgl.opengl.GL.getCapabilities().glBindSampler != 0L;
        int prevSampler0 = samplers ? glGetInteger(GL_SAMPLER_BINDING) : 0;
        int prevReadFbo = glGetInteger(GL_READ_FRAMEBUFFER_BINDING);
        int prevDrawFbo = glGetInteger(GL_DRAW_FRAMEBUFFER_BINDING);
        int prevProg = glGetInteger(GL_CURRENT_PROGRAM);
        int prevVao = glGetInteger(GL_VERTEX_ARRAY_BINDING);
        int[] prevVp = new int[4], prevCm = new int[4];
        glGetIntegerv(GL_VIEWPORT, prevVp);
        glGetIntegerv(GL_COLOR_WRITEMASK, prevCm);
        boolean prevDepth = glIsEnabled(GL_DEPTH_TEST);
        boolean prevDepthMask = glGetBoolean(GL_DEPTH_WRITEMASK);
        boolean prevBlend = glIsEnabled(GL_BLEND);
        boolean prevCull = glIsEnabled(GL_CULL_FACE);
        boolean prevScissor = glIsEnabled(GL_SCISSOR_TEST);
        boolean prevStencil = glIsEnabled(GL_STENCIL_TEST);
        int prevReadBuf = 0;
        boolean readBufSaved = false;
        try {
            if (!ensureInit() || !ensureTexture(w, h)) return;
            glBindFramebuffer(GL_READ_FRAMEBUFFER, framebuffer);
            prevReadBuf = glGetInteger(GL_READ_BUFFER);
            readBufSaved = true;
            glReadBuffer(framebuffer == 0 ? GL_BACK : GL_COLOR_ATTACHMENT0);
            glBindTexture(GL_TEXTURE_2D, tex);
            if (samplers) glBindSampler(0, 0);
            glCopyTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, 0, 0, w, h);
            glBindFramebuffer(GL_DRAW_FRAMEBUFFER, framebuffer);
            glViewport(0, 0, w, h);
            glDisable(GL_DEPTH_TEST);
            glDepthMask(false);
            glDisable(GL_BLEND);
            glDisable(GL_CULL_FACE);
            glDisable(GL_SCISSOR_TEST);
            glDisable(GL_STENCIL_TEST);
            glColorMask(true, true, true, true);
            glUseProgram(program);
            glUniform1i(uScene, 0);
            glUniform1f(uPhase, (float) phase);
            glUniform2f(uCenter, scx, scy);
            glUniform2f(uRes, (float) w, (float) h);
            glBindVertexArray(vao);
            glDrawArrays(GL_TRIANGLES, 0, 3);
        } catch (RuntimeException e) {
            fail("Draw error: " + e.getMessage());
        } finally {
            if (readBufSaved) {
                glBindFramebuffer(GL_READ_FRAMEBUFFER, framebuffer);
                glReadBuffer(prevReadBuf);
            }
            glBindFramebuffer(GL_READ_FRAMEBUFFER, prevReadFbo);
            glBindFramebuffer(GL_DRAW_FRAMEBUFFER, prevDrawFbo);
            glUseProgram(prevProg);
            glBindVertexArray(prevVao);
            glViewport(prevVp[0], prevVp[1], prevVp[2], prevVp[3]);
            if (prevDepth) glEnable(GL_DEPTH_TEST); else glDisable(GL_DEPTH_TEST);
            glDepthMask(prevDepthMask);
            glColorMask(prevCm[0] != 0, prevCm[1] != 0, prevCm[2] != 0, prevCm[3] != 0);
            if (prevBlend) glEnable(GL_BLEND); else glDisable(GL_BLEND);
            if (prevCull) glEnable(GL_CULL_FACE); else glDisable(GL_CULL_FACE);
            if (prevScissor) glEnable(GL_SCISSOR_TEST); else glDisable(GL_SCISSOR_TEST);
            if (prevStencil) glEnable(GL_STENCIL_TEST); else glDisable(GL_STENCIL_TEST);
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, prevTex0);
            if (samplers) glBindSampler(0, prevSampler0);
            glActiveTexture(prevActive);
        }
    }

    private static boolean ensureInit() {
        if (program != 0 && vao != 0) return true;
        int vs = 0, fs = 0, p = 0;
        try {
            vs = compile(GL_VERTEX_SHADER, VS, "VS");
            fs = compile(GL_FRAGMENT_SHADER, FS, "FS");
            if (vs == 0 || fs == 0) return fail("Shader compile failed");
            p = glCreateProgram();
            if (p == 0) return fail("glCreateProgram returned 0");
            glAttachShader(p, vs);
            glAttachShader(p, fs);
            glBindFragDataLocation(p, 0, "fragColor");
            glLinkProgram(p);
            if (glGetProgrami(p, GL_LINK_STATUS) == GL_FALSE) {
                String log = glGetProgramInfoLog(p);
                glDeleteProgram(p);
                p = 0;
                return fail("Program link failed: " + log);
            }
            vao = glGenVertexArrays();
            if (vao == 0) {
                glDeleteProgram(p);
                p = 0;
                return fail("glGenVertexArrays returned 0");
            }
            program = p;
            p = 0;
            uScene = glGetUniformLocation(program, "uScene");
            uPhase = glGetUniformLocation(program, "uPhase");
            uCenter = glGetUniformLocation(program, "uCenter");
            uRes = glGetUniformLocation(program, "uRes");
            return true;
        } finally {
            if (vs != 0) { if (p != 0) glDetachShader(p, vs); glDeleteShader(vs); }
            if (fs != 0) { if (p != 0) glDetachShader(p, fs); glDeleteShader(fs); }
            if (p != 0) glDeleteProgram(p);
        }
    }

    private static int compile(int type, String src, String tag) {
        int s = glCreateShader(type);
        if (s == 0) { System.err.println("Impact: glCreateShader failed (" + tag + ")"); return 0; }
        glShaderSource(s, src);
        glCompileShader(s);
        if (glGetShaderi(s, GL_COMPILE_STATUS) == GL_FALSE) {
            System.err.println("Impact " + tag + " compile error: " + glGetShaderInfoLog(s));
            glDeleteShader(s);
            return 0;
        }
        return s;
    }

    private static boolean ensureTexture(int w, int h) {
        if (tex != 0 && texW == w && texH == h) return true;
        if (tex == 0) {
            tex = glGenTextures();
            if (tex == 0) return fail("glGenTextures returned 0");
            glBindTexture(GL_TEXTURE_2D, tex);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_BASE_LEVEL, 0);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAX_LEVEL, 0);
        } else {
            glBindTexture(GL_TEXTURE_2D, tex);
        }
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, 0L);
        texW = w;
        texH = h;
        return true;
    }

    private static boolean fail(String msg) {
        System.err.println("Impact disabled: " + msg);
        close();
        disabled = true;
        return false;
    }

    static void close() {
        if (program != 0) glDeleteProgram(program);
        if (vao != 0) glDeleteVertexArrays(vao);
        if (tex != 0) glDeleteTextures(tex);
        program = vao = tex = texW = texH = 0;
        uScene = uPhase = uCenter = uRes = -1;
        disabled = false;
    }

    private static boolean once;

    static void warmUp() {
        if (once) {
            return;
        }
        once = true;


        int prevActiveTexture = glGetInteger(GL_ACTIVE_TEXTURE);
        int prevReadFbo = glGetInteger(GL_READ_FRAMEBUFFER_BINDING);
        int prevDrawFbo = glGetInteger(GL_DRAW_FRAMEBUFFER_BINDING);
        int prevUnpackBuffer = glGetInteger(GL_PIXEL_UNPACK_BUFFER_BINDING);
        int prevTexture = glGetInteger(GL_TEXTURE_BINDING_2D);

        int tex = 0;
        int fbo = 0;
        try {
            tex = glGenTextures();
            glBindTexture(GL_TEXTURE_2D, tex);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            glBindBuffer(GL_PIXEL_UNPACK_BUFFER, 0);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, 8, 8, 0, GL_RGBA, GL_UNSIGNED_BYTE, (java.nio.ByteBuffer) null);

            fbo = glGenFramebuffers();
            glBindFramebuffer(GL_FRAMEBUFFER, fbo);
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex, 0);
            glDrawBuffer(GL_COLOR_ATTACHMENT0);
            glReadBuffer(GL_COLOR_ATTACHMENT0);

            if (glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE) {
                draw(fbo, 8, 8, 0.01, 0.5f, 0.5f);
            }
        } finally {
            if (fbo != 0) {
                glDeleteFramebuffers(fbo);
            }
            if (tex != 0) {
                glDeleteTextures(tex);
            }
            glActiveTexture(prevActiveTexture);
            glBindTexture(GL_TEXTURE_2D, prevTexture);
            glBindBuffer(GL_PIXEL_UNPACK_BUFFER, prevUnpackBuffer);
            glBindFramebuffer(GL_READ_FRAMEBUFFER, prevReadFbo);
            glBindFramebuffer(GL_DRAW_FRAMEBUFFER, prevDrawFbo);
        }
    }
}
