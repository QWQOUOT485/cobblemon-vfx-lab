package tw.astra.observer;

import java.io.InputStream;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.security.MessageDigest;
import java.util.HashMap;
import java.util.HexFormat;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Optional;
import java.util.concurrent.atomic.AtomicLong;

/**
 * Records lookup-candidate resource snapshots on ActionEffects reload.
 * LOOKUP candidate only — not proof of the actual bytes loaded/parsed by the mod.
 * Retains no references to game objects, managers, registries, or resources.
 */
public final class SourceSnapshot {
    private static final int MAX_HASH_BYTES = 256 * 1024;
    private static final AtomicLong GENERATION = new AtomicLong(0L);
    private static final String NAMESPACE = "cobblemon";
    private static final String[] KEYS = {
        "flamethrower",
        "flamethrower_mewtwo",
        "watershuriken",
        "watershuriken_greninja",
        "aurasphere_lucario",
        "lightofruin"
    };
    private static final String[] KNOWN_PACKS = {
        "iris_moves",
        "legend_moves",
        "cobblemon",
        "fkm_move_fx",
        "zamega",
        "jostar"
    };

    private SourceSnapshot() {
    }

    public static void record(Object registry, Object manager) {
        try {
            if (Boolean.getBoolean("battlesync.off")) {
                return;
            }
            String generation = Long.toString(GENERATION.incrementAndGet());
            Map<String, Object> effects = snapshotEffectsMap(registry);

            ClassLoader loader = pickClassLoader(manager, registry);
            Class<?> idClass = tryLoadClass("net.minecraft.class_2960", loader);
            Method idOf = idClass != null ? tryGetMethod(idClass, "method_60655", String.class, String.class) : null;
            Class<?> factoryClass = tryLoadClass("net.minecraft.class_5912", loader);
            Method getResource = (factoryClass != null && idClass != null)
                ? tryGetMethod(factoryClass, "method_14486", idClass)
                : null;
            Class<?> managerClass = tryLoadClass("net.minecraft.class_3300", loader);
            Method getAllResources = (managerClass != null && idClass != null)
                ? tryGetMethod(managerClass, "method_14489", idClass)
                : null;

            for (String key : KEYS) {
                Object timeline = effects.get(NAMESPACE + ":" + key);
                String pack = "unknown";
                String sha256 = "unknown";
                String stack = "unknown";
                String status = "unknown";

                try {
                    if (manager != null && idOf != null && getResource != null) {
                        Object id = idOf.invoke(null, NAMESPACE, "action_effects/moves/" + key + ".json");
                        if (id != null) {
                            if (getAllResources != null) {
                                try {
                                    Object stackObj = getAllResources.invoke(manager, id);
                                    if (stackObj instanceof List<?> list) {
                                        stack = Integer.toString(list.size());
                                    }
                                } catch (Throwable ignored) {
                                    stack = "unknown";
                                }
                            }

                            Object optObj = getResource.invoke(manager, id);
                            if (optObj instanceof Optional<?> opt) {
                                if (opt.isEmpty()) {
                                    pack = "none";
                                    sha256 = "none";
                                    status = "missing";
                                } else {
                                    Object resource = opt.get();
                                    pack = safePackLabel(resource);
                                    HashResult hashResult = boundedSha256(resource);
                                    sha256 = hashResult.sha256;
                                    status = hashResult.status;
                                }
                            }
                        }
                    }
                } catch (Throwable ignored) {
                    status = "unknown";
                }

                Trace.event(
                    "meta",
                    "source_snapshot",
                    timeline,
                    "key", key,
                    "pack", pack,
                    "sha256", sha256,
                    "stack", stack,
                    "generation", generation,
                    "status", status
                );
            }
        } catch (Throwable ignored) {
            // Never disrupt ActionEffects reload.
        }
    }

    private static Map<String, Object> snapshotEffectsMap(Object registry) {
        Map<String, Object> result = new HashMap<>();
        if (registry == null) {
            return result;
        }
        try {
            Object raw = Trace.call(registry, "getActionEffects");
            if (raw instanceof Map<?, ?> map) {
                for (Map.Entry<?, ?> entry : map.entrySet()) {
                    Object k = entry.getKey();
                    if (k != null) {
                        result.put(String.valueOf(k), entry.getValue());
                    }
                }
            }
        } catch (Throwable ignored) {
            // Return empty map on failure.
        }
        return result;
    }

    private static String safePackLabel(Object resource) {
        try {
            Object rawName = invokePublicNoArg(resource, "method_14480");
            if (rawName == null) {
                return "unknown";
            }
            String normalized = String.valueOf(rawName).toLowerCase(Locale.ROOT);
            if (normalized.isEmpty()) {
                return "unknown";
            }
            for (String label : KNOWN_PACKS) {
                if (normalized.contains(label)) {
                    return label;
                }
            }
            return "other";
        } catch (Throwable ignored) {
            return "unknown";
        }
    }

    private static HashResult boundedSha256(Object resource) {
        try {
            Object streamObj = invokePublicNoArg(resource, "method_14482");
            if (!(streamObj instanceof InputStream in)) {
                return new HashResult("unknown", "unknown");
            }
            try (InputStream stream = in) {
                MessageDigest digest = MessageDigest.getInstance("SHA-256");
                byte[] buffer = new byte[8192];
                int total = 0;
                while (total < MAX_HASH_BYTES) {
                    int toRead = Math.min(buffer.length, MAX_HASH_BYTES - total);
                    int read = stream.read(buffer, 0, toRead);
                    if (read < 0) {
                        return new HashResult(HexFormat.of().formatHex(digest.digest()), "found");
                    }
                    if (read > 0) {
                        digest.update(buffer, 0, read);
                        total += read;
                    }
                }
                int extra = stream.read();
                if (extra >= 0) {
                    return new HashResult("truncated", "truncated");
                }
                return new HashResult(HexFormat.of().formatHex(digest.digest()), "found");
            }
        } catch (Throwable ignored) {
            return new HashResult("unknown", "unknown");
        }
    }

    private static Object invokePublicNoArg(Object target, String methodName) throws Exception {
        if (target == null) {
            return null;
        }
        Class<?> cls = target.getClass();
        Method direct = cls.getMethod(methodName);
        if (Modifier.isPublic(direct.getDeclaringClass().getModifiers())) {
            return direct.invoke(target);
        }
        for (Class<?> cur = cls; cur != null; cur = cur.getSuperclass()) {
            if (Modifier.isPublic(cur.getModifiers())) {
                try {
                    return cur.getMethod(methodName).invoke(target);
                } catch (NoSuchMethodException ignored) {
                    // Continue searching hierarchy.
                }
            }
            for (Class<?> iface : cur.getInterfaces()) {
                if (Modifier.isPublic(iface.getModifiers())) {
                    try {
                        return iface.getMethod(methodName).invoke(target);
                    } catch (NoSuchMethodException ignored) {
                        // Continue searching interfaces.
                    }
                }
            }
        }
        return direct.invoke(target);
    }

    private static ClassLoader pickClassLoader(Object primary, Object secondary) {
        if (primary != null && primary.getClass().getClassLoader() != null) {
            return primary.getClass().getClassLoader();
        }
        if (secondary != null && secondary.getClass().getClassLoader() != null) {
            return secondary.getClass().getClassLoader();
        }
        return SourceSnapshot.class.getClassLoader();
    }

    private static Class<?> tryLoadClass(String name, ClassLoader loader) {
        try {
            return Class.forName(name, false, loader);
        } catch (Throwable ignored) {
            try {
                return Class.forName(name);
            } catch (Throwable ignoredAgain) {
                return null;
            }
        }
    }

    private static Method tryGetMethod(Class<?> cls, String name, Class<?>... paramTypes) {
        try {
            return cls.getMethod(name, paramTypes);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static final class HashResult {
        final String sha256;
        final String status;

        HashResult(String sha256, String status) {
            this.sha256 = sha256;
            this.status = status;
        }
    }
}
