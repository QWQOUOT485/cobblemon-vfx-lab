package com.cobblemonmegalimit;

import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Properties;
import net.fabricmc.loader.api.FabricLoader;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

public final class MegaLimitConfig {
    private static final Logger LOGGER = LoggerFactory.getLogger("CobblemonMegaLimit");
    private static final Path CONFIG_PATH = resolveConfigPath();
    private static final String KEY_MAX_MEGAS = "max_megas";
    private static final int DEFAULT_MAX_MEGAS = 3;
    private static final int MIN_MEGAS = 1;
    private static final int MAX_MEGAS = 6;

    private static volatile boolean loaded = false;
    private static volatile int maxMegas = DEFAULT_MAX_MEGAS;

    private MegaLimitConfig() {
    }

    public static int getMaxMegas() {
        if (!loaded) {
            synchronized (MegaLimitConfig.class) {
                if (!loaded) {
                    load();
                }
            }
        }
        return maxMegas;
    }

    public static synchronized void load() {
        int value = DEFAULT_MAX_MEGAS;
        try {
            if (!Files.exists(CONFIG_PATH)) {
                writeDefaultConfig(DEFAULT_MAX_MEGAS);
            } else {
                Properties props = new Properties();
                try (InputStream in = Files.newInputStream(CONFIG_PATH)) {
                    props.load(in);
                }
                String raw = props.getProperty(KEY_MAX_MEGAS);
                if (raw != null && !raw.isBlank()) {
                    try {
                        value = clamp(Integer.parseInt(raw.trim()));
                    } catch (NumberFormatException e) {
                        LOGGER.warn("Invalid {}='{}' in {}, falling back to {}", KEY_MAX_MEGAS, raw, CONFIG_PATH, DEFAULT_MAX_MEGAS);
                        value = DEFAULT_MAX_MEGAS;
                    }
                } else {
                    appendDefaultKey(DEFAULT_MAX_MEGAS);
                }
            }
        } catch (IOException e) {
            LOGGER.warn("Failed to read {}: {} (using default max_megas={})", CONFIG_PATH, e.getMessage(), DEFAULT_MAX_MEGAS);
            value = DEFAULT_MAX_MEGAS;
        }
        maxMegas = value;
        loaded = true;
        LOGGER.info("Loaded Mega Evolution limit: max_megas={}", maxMegas);
    }

    private static void writeDefaultConfig(int defaultValue) throws IOException {
        Path parent = CONFIG_PATH.getParent();
        if (parent != null) {
            Files.createDirectories(parent);
        }
        String content = "# Cobblemon Mega Limit Configuration\n"
                + "# Maximum number of Mega Evolutions allowed per battle (Showdown) and outside battle (Mega Showdown).\n"
                + "# Allowed range: 1 to 6 (default: 3)\n"
                + KEY_MAX_MEGAS + "=" + defaultValue + "\n";
        Files.writeString(CONFIG_PATH, content, StandardCharsets.UTF_8);
        LOGGER.info("Created default config at {} (max_megas={})", CONFIG_PATH, defaultValue);
    }

    private static void appendDefaultKey(int defaultValue) throws IOException {
        String existing = Files.readString(CONFIG_PATH, StandardCharsets.UTF_8);
        String sep = existing.isEmpty() || existing.endsWith("\n") ? "" : "\n";
        Files.writeString(CONFIG_PATH, existing + sep + KEY_MAX_MEGAS + "=" + defaultValue + "\n", StandardCharsets.UTF_8);
        LOGGER.info("Appended missing {}={} to {} (preserved existing entries).", KEY_MAX_MEGAS, defaultValue, CONFIG_PATH);
    }

    private static Path resolveConfigPath() {
        try {
            return FabricLoader.getInstance().getConfigDir().resolve("cobblemon-mega-limit.properties");
        } catch (Throwable ignored) {
            return Path.of("config", "cobblemon-mega-limit.properties");
        }
    }

    static int clamp(int value) {
        return Math.max(MIN_MEGAS, Math.min(MAX_MEGAS, value));
    }
}
