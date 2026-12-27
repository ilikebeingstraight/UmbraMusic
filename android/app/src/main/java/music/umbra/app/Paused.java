package music.umbra.app;

/**
 * What a headset's "pause" means while the music stands still: some (REDMI Buds 8 Lite) go on
 * believing that it plays, and say "pause" with every press. One press then brings it back, whoever
 * had stopped it. Nothing of Android's in here. An output is its number, 0 for none.
 */
final class Paused {
    /** Sooner after it stopped it's the same press once more. */
    static final long SAME = 400;
    /** Headphones and cars say "pause" by themselves as they come and go. */
    static final long SETTLE = 2500;

    /** Since when it stands still, -1 while it plays. */
    private long since = -1;
    /** Before this, a "pause" isn't a finger's. */
    private long settled;
    /** Where the press came from that is about to bring it back, 0 for none. */
    private int asked;

    void played() {
        since = -1;
        asked = 0;
    }

    /** By the listener. Told by the key, and again once it has stopped. */
    void pause(long now) {
        if (since < 0) since = now;
    }

    /** A call, another app, or the headphones came out. */
    void halt(long now) {
        since = now;
        asked = 0;
        settled = now + SETTLE;
    }

    /** Headphones came or went. */
    void moved(long now) {
        asked = 0;
        settled = now + SETTLE;
    }

    /** "Pause" from headphones while it's paused: whether that is to bring it back. `knows`: they can say "play". */
    boolean press(long now, int output, boolean knows) {
        boolean back = output != 0 && !knows && now >= settled && (since < 0 || now - since >= SAME);
        if (since < 0) since = now;
        asked = back ? output : 0;
        return back;
    }

    /** A moment after `press`: nothing has come between. */
    boolean still(int output) {
        return asked != 0 && asked == output;
    }
}
