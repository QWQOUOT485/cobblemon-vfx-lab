package tw.astra.observer;

import java.io.BufferedWriter;
import java.io.IOException;
import java.lang.ref.Reference;
import java.lang.ref.ReferenceQueue;
import java.lang.ref.WeakReference;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.nio.charset.StandardCharsets;
import java.nio.file.FileAlreadyExistsException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.security.SecureRandom;
import java.time.Instant;
import java.time.ZoneOffset;
import java.time.format.DateTimeFormatter;
import java.util.Optional;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicLong;

public final class Trace {
    private static final int QUEUE_CAPACITY = 16384;
    private static final int BATCH_DRAIN_LIMIT = 256;
    private static final long FLUSH_INTERVAL_MS = 250L;
    private static final long SHUTDOWN_DRAIN_MS = 1500L;
    private static final long START_NANOS = System.nanoTime();
    private static final char[] HEX = "0123456789abcdef".toCharArray();
    private static final DateTimeFormatter FILE_TIME_FMT =
        DateTimeFormatter.ofPattern("yyyyMMdd'T'HHmmss'Z'").withZone(ZoneOffset.UTC);
    private static final SecureRandom RANDOM = new SecureRandom();

    private static final boolean DISABLED = isDisabled();
    private static final AtomicLong SEQ = new AtomicLong(1L);
    private static final AtomicLong DROPPED = new AtomicLong(0L);
    private static final AtomicLong ID_SEQ = new AtomicLong(1L);
    private static final AtomicInteger ID_CLEANUP_TICK = new AtomicInteger(0);

    private static final ReferenceQueue<Object> REF_QUEUE = new ReferenceQueue<>();
    private static final ConcurrentHashMap<WeakIdentityKey, String> ID_MAP = new ConcurrentHashMap<>();
    private static final Object ID_LOCK = new Object();

    private static final ArrayBlockingQueue<String> QUEUE = new ArrayBlockingQueue<>(QUEUE_CAPACITY);
    private static final Object INIT_LOCK = new Object();
    private static volatile boolean STARTED = false;
    private static volatile boolean STOPPING = false;
    private static volatile boolean FAILED = false;
    private static volatile Thread WRITER_THREAD = null;

    private static final ClassValue<ConcurrentHashMap<String, Optional<Method>>> METHOD_CACHE =
        new ClassValue<>() {
            @Override
            protected ConcurrentHashMap<String, Optional<Method>> computeValue(Class<?> type) {
                return new ConcurrentHashMap<>();
            }
        };

    private Trace() {
    }

    public static void event(String side, String event, Object token, String... pairs) {
        if (DISABLED || STOPPING || FAILED) {
            return;
        }
        try {
            ensureStarted();
            if (STOPPING || FAILED) {
                return;
            }
            String line = formatLine(side, event, id(token), pairs);
            if (!QUEUE.offer(line)) {
                DROPPED.incrementAndGet();
            }
        } catch (Throwable ignored) {
        }
    }

    public static String id(Object o) {
        if (DISABLED || o == null) {
            return "unknown";
        }
        try {
            if ((ID_CLEANUP_TICK.incrementAndGet() & 0x3F) == 0) {
                expungeStaleIds();
            }
            WeakIdentityKey lookup = new WeakIdentityKey(o, null);
            String existing = ID_MAP.get(lookup);
            if (existing != null) {
                return existing;
            }
            synchronized (ID_LOCK) {
                expungeStaleIds();
                existing = ID_MAP.get(lookup);
                if (existing != null) {
                    return existing;
                }
                String assigned = "t" + Long.toString(ID_SEQ.getAndIncrement(), 36);
                ID_MAP.put(new WeakIdentityKey(o, REF_QUEUE), assigned);
                return assigned;
            }
        } catch (Throwable ignored) {
            return "unknown";
        }
    }

    public static Object call(Object obj, String getter) {
        if (DISABLED || obj == null || getter == null || getter.isEmpty()) {
            return null;
        }
        try {
            Class<?> cls = obj.getClass();
            ConcurrentHashMap<String, Optional<Method>> cache = METHOD_CACHE.get(cls);
            Optional<Method> resolved = cache.get(getter);
            if (resolved == null) {
                Method m = resolveNoArgMethod(cls, getter);
                resolved = Optional.ofNullable(m);
                cache.putIfAbsent(getter, resolved);
            }
            if (resolved.isEmpty()) {
                return null;
            }
            return resolved.get().invoke(obj);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static boolean isDisabled() {
        try {
            return Boolean.getBoolean("battlesync.off");
        } catch (Throwable ignored) {
            return false;
        }
    }

    private static void ensureStarted() {
        if (STARTED) {
            return;
        }
        synchronized (INIT_LOCK) {
            if (STARTED || STOPPING || FAILED) {
                return;
            }
            STARTED = true;
            Thread writer = new Thread(Trace::runWriter, "battlesync-trace-writer");
            writer.setDaemon(true);
            WRITER_THREAD = writer;
            try {
                Runtime.getRuntime().addShutdownHook(
                    new Thread(Trace::shutdown, "battlesync-trace-shutdown")
                );
            } catch (Throwable ignored) {
            }
            try {
                writer.start();
            } catch (Throwable ignored) {
                FAILED = true;
            }
        }
    }

    private static void shutdown() {
        STOPPING = true;
        Thread writer = WRITER_THREAD;
        if (writer == null) {
            return;
        }
        try {
            writer.interrupt();
            writer.join(SHUTDOWN_DRAIN_MS);
        } catch (Throwable ignored) {
        }
    }

    private static void runWriter() {
        BufferedWriter writer = null;
        long lastReportedDropped = 0L;
        long lastFlushNanos = System.nanoTime();
        long flushIntervalNanos = TimeUnit.MILLISECONDS.toNanos(FLUSH_INTERVAL_MS);
        boolean dirty = false;

        try {
            writer = openLogWriter();
            while (!STOPPING) {
                String line;
                try {
                    line = QUEUE.poll(FLUSH_INTERVAL_MS, TimeUnit.MILLISECONDS);
                } catch (InterruptedException ignored) {
                    if (STOPPING) {
                        break;
                    }
                    continue;
                }

                if (line != null) {
                    writer.write(line);
                    writer.newLine();
                    dirty = true;

                    for (int i = 0; i < BATCH_DRAIN_LIMIT; i++) {
                        String next = QUEUE.poll();
                        if (next == null) {
                            break;
                        }
                        writer.write(next);
                        writer.newLine();
                    }
                }

                long now = System.nanoTime();
                long currentDropped = DROPPED.get();
                if (currentDropped > lastReportedDropped && (now - lastFlushNanos >= flushIntervalNanos || line == null)) {
                    writer.write(formatDroppedLine(currentDropped));
                    writer.newLine();
                    lastReportedDropped = currentDropped;
                    dirty = true;
                }

                if (dirty && (line == null || now - lastFlushNanos >= flushIntervalNanos)) {
                    writer.flush();
                    lastFlushNanos = now;
                    dirty = false;
                }
            }
        } catch (Throwable ignored) {
            FAILED = true;
            QUEUE.clear();
        } finally {
            if (writer != null) {
                try {
                    long drainDeadline = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(SHUTDOWN_DRAIN_MS);
                    while (System.nanoTime() < drainDeadline) {
                        String line = QUEUE.poll();
                        if (line == null) {
                            break;
                        }
                        writer.write(line);
                        writer.newLine();
                    }
                    long finalDropped = DROPPED.get();
                    if (finalDropped > lastReportedDropped) {
                        writer.write(formatDroppedLine(finalDropped));
                        writer.newLine();
                    }
                    writer.flush();
                } catch (Throwable ignored) {
                }
                try {
                    writer.close();
                } catch (Throwable ignored) {
                }
            }
        }
    }

    private static BufferedWriter openLogWriter() throws IOException {
        Path dir = Path.of("logs", "battle-sync");
        Files.createDirectories(dir);
        String ts = FILE_TIME_FMT.format(Instant.now());
        long pid = safePid();
        for (int attempt = 0; attempt < 8; attempt++) {
            String suffix = Integer.toHexString(RANDOM.nextInt());
            Path file = dir.resolve("run-" + ts + "-p" + pid + "-" + suffix + ".jsonl");
            try {
                return Files.newBufferedWriter(
                    file,
                    StandardCharsets.UTF_8,
                    StandardOpenOption.CREATE_NEW,
                    StandardOpenOption.WRITE
                );
            } catch (FileAlreadyExistsException ignored) {
            }
        }
        throw new IOException("Unable to create unique trace log file");
    }

    private static long safePid() {
        try {
            return ProcessHandle.current().pid();
        } catch (Throwable ignored) {
            return 0L;
        }
    }

    private static String formatDroppedLine(long totalDropped) {
        return formatLine("meta", "dropped", "unknown", "count", Long.toString(totalDropped));
    }

    private static String formatLine(String side, String event, String tokenId, String... pairs) {
        long seq = SEQ.getAndIncrement();
        long monoUs = Math.max(0L, (System.nanoTime() - START_NANOS) / 1000L);
        StringBuilder sb = new StringBuilder(128);
        sb.append("{\"seq\":").append(seq)
            .append(",\"monoUs\":").append(monoUs)
            .append(",\"side\":\"").append(normalizeSide(side))
            .append("\",\"event\":\"");
        appendEscaped(sb, normalizeEvent(event));
        sb.append("\",\"token\":\"");
        appendEscaped(sb, tokenId == null ? "unknown" : tokenId);
        sb.append('"');
        if (pairs != null && pairs.length >= 2) {
            int limit = pairs.length - 1;
            for (int i = 0; i < limit; i += 2) {
                String k = pairs[i];
                if (k == null || k.isEmpty() || isReservedKey(k)) {
                    continue;
                }
                String v = pairs[i + 1];
                sb.append(",\"");
                appendEscaped(sb, k);
                sb.append("\":\"");
                appendEscaped(sb, v == null ? "unknown" : v);
                sb.append('"');
            }
        }
        sb.append('}');
        return sb.toString();
    }

    private static boolean isReservedKey(String key) {
        return "seq".equals(key)
            || "monoUs".equals(key)
            || "side".equals(key)
            || "event".equals(key)
            || "token".equals(key);
    }

    private static String normalizeSide(String side) {
        if ("server".equals(side) || "client".equals(side) || "meta".equals(side)) {
            return side;
        }
        return "unknown";
    }

    private static String normalizeEvent(String event) {
        if (event == null || event.isEmpty()) {
            return "unknown";
        }
        return event;
    }

    private static void appendEscaped(StringBuilder sb, String s) {
        if (s == null) {
            sb.append("unknown");
            return;
        }
        int len = s.length();
        for (int i = 0; i < len; i++) {
            char c = s.charAt(i);
            switch (c) {
                case '"' -> sb.append("\\\"");
                case '\\' -> sb.append("\\\\");
                case '\b' -> sb.append("\\b");
                case '\f' -> sb.append("\\f");
                case '\n' -> sb.append("\\n");
                case '\r' -> sb.append("\\r");
                case '\t' -> sb.append("\\t");
                default -> {
                    if (c < 0x20) {
                        sb.append("\\u00");
                        sb.append(HEX[(c >>> 4) & 0x0F]);
                        sb.append(HEX[c & 0x0F]);
                    } else {
                        sb.append(c);
                    }
                }
            }
        }
    }

    private static void expungeStaleIds() {
        Reference<?> ref;
        while ((ref = REF_QUEUE.poll()) != null) {
            ID_MAP.remove(ref);
        }
    }

    private static Method resolveNoArgMethod(Class<?> cls, String getter) {
        try {
            Method m = cls.getMethod(getter);
            if (!Modifier.isPublic(m.getDeclaringClass().getModifiers())) {
                m.setAccessible(true);
            }
            return m;
        } catch (Throwable ignored) {
        }
        Class<?> current = cls;
        while (current != null && current != Object.class) {
            try {
                Method m = current.getDeclaredMethod(getter);
                if (!Modifier.isPublic(m.getModifiers())
                    || !Modifier.isPublic(m.getDeclaringClass().getModifiers())) {
                    m.setAccessible(true);
                }
                return m;
            } catch (NoSuchMethodException ignored) {
                current = current.getSuperclass();
            } catch (Throwable ignored) {
                return null;
            }
        }
        return null;
    }

    private static final class WeakIdentityKey extends WeakReference<Object> {
        private final int hash;

        WeakIdentityKey(Object referent, ReferenceQueue<Object> queue) {
            super(referent, queue);
            this.hash = System.identityHashCode(referent);
        }

        @Override
        public int hashCode() {
            return hash;
        }

        @Override
        public boolean equals(Object obj) {
            if (this == obj) {
                return true;
            }
            if (!(obj instanceof WeakIdentityKey other)) {
                return false;
            }
            Object a = this.get();
            Object b = other.get();
            return a != null && a == b;
        }
    }
}
