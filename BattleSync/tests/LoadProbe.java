package lab;

import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import net.fabricmc.loader.api.entrypoint.PreLaunchEntrypoint;

/**
 * Isolated JVM verification-only Fabric pre-launch probe.
 * Never ship this test class in production builds.
 */
public final class LoadProbe implements PreLaunchEntrypoint {
    private static final String TARGETS_PROPERTY = "lab.targets";
    private static final Path EXPORT_ROOT = Path.of(".mixin.out", "class");
    private static final Path LATEST_LOG = Path.of("logs", "latest.log");
    private static final String ACTION_EFFECTS_TARGET =
            "com.cobblemon.mod.common.api.moves.animations.ActionEffects";
    private static final String MARKER_PREFIX = "battlesync$";
    private static final String MARKER_TRACE = "tw/astra/observer/Trace";
    private static final String MARKER_SOURCE_SNAPSHOT = "tw/astra/observer/SourceSnapshot";
    private static final String MIXIN_FAILURE_MARKER = "Mixin apply for mod astra_battle_observer failed";
    private static final String MARKER_PREFIX_LOWER = MARKER_PREFIX.toLowerCase(Locale.ROOT);
    private static final String MARKER_TRACE_LOWER = MARKER_TRACE.toLowerCase(Locale.ROOT);
    private static final String MARKER_SOURCE_SNAPSHOT_LOWER =
            MARKER_SOURCE_SNAPSHOT.toLowerCase(Locale.ROOT);

    @Override
    public void onPreLaunch() {
        List<String> targets = parseTargets();
        ClassLoader loader = getClass().getClassLoader();

        for (String target : targets) {
            try {
                Class.forName(target, false, loader);
            } catch (ClassNotFoundException e) {
                throw new IllegalStateException("Failed to load target class: " + target, e);
            }

            String binaryPath = target.replace('.', '/');
            Path exported = EXPORT_ROOT.resolve(binaryPath + ".class");
            if (!Files.isRegularFile(exported)) {
                throw new IllegalStateException(
                        "Expected exported class file does not exist: " + exported
                                + " (ensure -Dmixin.debug.export=true)");
            }

            byte[] bytes;
            try {
                bytes = Files.readAllBytes(exported);
            } catch (IOException e) {
                throw new UncheckedIOException("Failed to read exported class file: " + exported, e);
            }

            String decoded = new String(bytes, StandardCharsets.ISO_8859_1).toLowerCase(Locale.ROOT);
            List<String> missing = new ArrayList<>();
            if (!decoded.contains(MARKER_PREFIX_LOWER)) {
                missing.add(MARKER_PREFIX);
            }
            boolean isActionEffects = ACTION_EFFECTS_TARGET.equals(target);
            String requiredOwner = isActionEffects ? MARKER_SOURCE_SNAPSHOT : MARKER_TRACE;
            String requiredOwnerLower = isActionEffects ? MARKER_SOURCE_SNAPSHOT_LOWER : MARKER_TRACE_LOWER;
            if (!decoded.contains(requiredOwnerLower)) {
                missing.add(requiredOwner);
            }
            if (!missing.isEmpty()) {
                throw new IllegalStateException(
                        "Missing expected marker(s) " + missing
                                + " in exported class " + exported
                                + " for target " + target);
            }

            System.out.println("PASS: " + target + " (" + exported + ")");
        }

        checkLatestLog();

        System.out.println("OBSERVER_MIXINS_CHECKED");
        System.out.flush();
        System.exit(0);
    }

    private static void checkLatestLog() {
        if (!Files.isRegularFile(LATEST_LOG)) {
            return;
        }
        String content;
        try {
            content = new String(Files.readAllBytes(LATEST_LOG), StandardCharsets.UTF_8);
        } catch (IOException e) {
            throw new UncheckedIOException("Failed to read log file: " + LATEST_LOG, e);
        }
        if (content.contains(MIXIN_FAILURE_MARKER)) {
            throw new IllegalStateException(
                    "Detected mixin failure in " + LATEST_LOG + ": " + MIXIN_FAILURE_MARKER);
        }
    }

    private static List<String> parseTargets() {
        String rawTargets = System.getProperty(TARGETS_PROPERTY);
        if (rawTargets == null || rawTargets.isBlank()) {
            throw new IllegalStateException(
                    "System property -D" + TARGETS_PROPERTY
                            + " must be set to a comma-separated list of binary class names.");
        }

        List<String> targets = new ArrayList<>();
        for (String entry : rawTargets.split(",")) {
            String trimmed = entry.trim();
            if (!trimmed.isEmpty()) {
                targets.add(trimmed);
            }
        }
        if (targets.isEmpty()) {
            throw new IllegalStateException(
                    "System property -D" + TARGETS_PROPERTY
                            + " contains no valid target class names.");
        }
        return targets;
    }
}
