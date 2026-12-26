import tw.astra.observer.Trace;

public final class TraceTest {
    private static final int EVENT_COUNT = 100;
    private static final String DEMO_VALUE = "quoted \"value\"\nnext line";

    private static final class EqualObject {
        @Override
        public boolean equals(Object obj) {
            return obj instanceof EqualObject;
        }

        @Override
        public int hashCode() {
            return 42;
        }
    }

    public static final class SampleTarget {
        public String getLabel() {
            return "ok";
        }
    }

    private static void require(boolean condition, String message) {
        if (!condition) {
            throw new AssertionError(message);
        }
    }

    public static void main(String[] args) {
        boolean disabled = Boolean.getBoolean("battlesync.off");

        EqualObject first = new EqualObject();
        EqualObject second = new EqualObject();
        require(first.equals(second), "Fixture objects must be equals()-equal");
        require(first != second, "Fixture objects must be distinct instances");

        String idFirstA = Trace.id(first);
        String idFirstB = Trace.id(first);
        String idSecond = Trace.id(second);
        if (!disabled) {
            require(idFirstA != null && !idFirstA.isEmpty(), "Trace.id returned empty for object");
            require(idFirstA.equals(idFirstB), "Trace.id must be stable for the same object");
            require(!idFirstA.equals(idSecond), "Trace.id must distinguish equal distinct objects");
        }

        SampleTarget target = new SampleTarget();
        Object missing = Trace.call(target, "noSuchGetter");
        Object onNull = Trace.call(null, "getLabel");
        Object present = Trace.call(target, "getLabel");
        require(missing == null, "Trace.call must return null for missing getter");
        require(onNull == null, "Trace.call must return null for null target");
        if (!disabled) {
            require("ok".equals(present), "Trace.call returned unexpected value: " + present);
        }

        Object stableToken = new Object();
        for (int i = 0; i < EVENT_COUNT; i++) {
            Trace.event("client", "test", stableToken, "demo", DEMO_VALUE);
        }
    }
}
