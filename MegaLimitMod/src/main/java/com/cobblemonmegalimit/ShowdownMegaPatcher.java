package com.cobblemonmegalimit;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import net.fabricmc.loader.api.FabricLoader;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

public final class ShowdownMegaPatcher {
    private static final Logger LOGGER = LoggerFactory.getLogger("CobblemonMegaLimit");
    private static final String MARK_START = "/* cobblemon_mega_limit:start */";
    private static final String MARK_END = "/* cobblemon_mega_limit:end */";

    private static final Pattern MARKED_BLOCK_PATTERN = Pattern.compile(
            Pattern.quote(MARK_START) + ".*?" + Pattern.quote(MARK_END),
            Pattern.DOTALL
    );

    private static final Pattern BATTLE_ACTIONS_ORIGINAL_PATTERN = Pattern.compile(
            "const\\s+wasMega\\s*=\\s*!!pokemon\\.canMegaEvo;"
                    + "\\s*pokemon\\.side\\.hasMegaEvolved\\s*=\\s*true;"
                    + "\\s*for\\s*\\(\\s*const\\s+ally\\s+of\\s+pokemon\\.side\\.pokemon\\s*\\)\\s*\\{"
                    + "\\s*wasMega\\s*\\?\\s*ally\\.canMegaEvo\\s*=\\s*null\\s*:\\s*ally\\.canUltraBurst\\s*=\\s*null;"
                    + "\\s*\\}"
    );

    private static final Pattern SIDE_ORIGINAL_PATTERN = Pattern.compile(
            "if\\s*\\(\\s*mega\\s*&&\\s*this\\.choice\\.mega\\s*\\)\\s*\\{"
                    + "\\s*return\\s+this\\.emitChoiceError\\(`Can't move: You can only mega-evolve once per battle`\\);"
                    + "\\s*\\}"
    );

    private ShowdownMegaPatcher() {
    }

    public static void apply(int maxMegas) {
        applyToDir(resolveShowdownSimDir(), maxMegas);
    }

    private static Path resolveShowdownSimDir() {
        try {
            return FabricLoader.getInstance().getGameDir().resolve("showdown").resolve("sim");
        } catch (Throwable ignored) {
            return Path.of("showdown", "sim");
        }
    }

    public static void applyToDir(Path simDir, int maxMegas) {
        int limit = MegaLimitConfig.clamp(maxMegas);
        if (!Files.isDirectory(simDir)) {
            LOGGER.warn("Showdown sim directory not found at {}, skipping Mega limit patch.", simDir);
            return;
        }
        patchFile(
                simDir.resolve("battle-actions.js"),
                BATTLE_ACTIONS_ORIGINAL_PATTERN,
                buildBattleActionsBlock(limit),
                "battle-actions.js",
                limit
        );
        patchFile(
                simDir.resolve("side.js"),
                SIDE_ORIGINAL_PATTERN,
                buildSideBlock(limit),
                "side.js",
                limit
        );
    }

    private static String buildBattleActionsBlock(int limit) {
        return MARK_START + "\n"
                + "\t\tconst wasMega = !!pokemon.canMegaEvo;\n"
                + "\t\tif (wasMega) {\n"
                + "\t\t\tpokemon.canMegaEvo = null;\n"
                + "\t\t\tpokemon.side.megaEvoCount = (pokemon.side.megaEvoCount || 0) + 1;\n"
                + "\t\t\tif (pokemon.side.megaEvoCount >= " + limit + ") {\n"
                + "\t\t\t\tpokemon.side.hasMegaEvolved = true;\n"
                + "\t\t\t\tfor (const ally of pokemon.side.pokemon) {\n"
                + "\t\t\t\t\tally.canMegaEvo = null;\n"
                + "\t\t\t\t}\n"
                + "\t\t\t}\n"
                + "\t\t} else {\n"
                + "\t\t\tfor (const ally of pokemon.side.pokemon) {\n"
                + "\t\t\t\tally.canUltraBurst = null;\n"
                + "\t\t\t}\n"
                + "\t\t}\n"
                + "\t\t" + MARK_END;
    }

    private static String buildSideBlock(int limit) {
        return MARK_START + "\n"
                + "    const megaChosen = this.choice.actions.filter(a => a.mega && a.pokemon && a.pokemon.canMegaEvo).length;\n"
                + "    if (mega && ((this.megaEvoCount || 0) + megaChosen >= " + limit + ")) {\n"
                + "      return this.emitChoiceError(`Can't move: You can only mega-evolve up to " + limit + " times per battle`);\n"
                + "    }\n"
                + "    " + MARK_END;
    }

    private static void patchFile(Path file, Pattern originalPattern, String replacementBlock, String label, int limit) {
        if (!Files.exists(file)) {
            LOGGER.warn("Expected Showdown file not found: {}", file);
            return;
        }
        try {
            String original = Files.readString(file, StandardCharsets.UTF_8);
            boolean useCrlf = original.contains("\r\n");
            String block = useCrlf ? replacementBlock.replace("\n", "\r\n") : replacementBlock;

            String updated;
            Matcher marked = MARKED_BLOCK_PATTERN.matcher(original);
            if (marked.find()) {
                String existing = marked.group();
                if (existing.equals(block)) {
                    LOGGER.info("Showdown {} already patched for max_megas={}.", label, limit);
                    return;
                }
                updated = marked.replaceFirst(Matcher.quoteReplacement(block));
            } else {
                Matcher orig = originalPattern.matcher(original);
                if (!orig.find()) {
                    LOGGER.warn("Could not find expected Mega limit snippet in {}; leaving file unchanged.", label);
                    return;
                }
                updated = orig.replaceFirst(Matcher.quoteReplacement(block));
            }

            if (!updated.equals(original)) {
                Files.writeString(file, updated, StandardCharsets.UTF_8);
                LOGGER.info("Patched Showdown {} for max_megas={}.", label, limit);
            }
        } catch (IOException e) {
            LOGGER.error("Failed to patch Showdown {}: {}", label, e.getMessage(), e);
        }
    }
}
