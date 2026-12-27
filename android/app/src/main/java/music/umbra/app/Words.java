package music.umbra.app;

import java.util.Arrays;

/**
 * A song's timed words and which of them are sung at a time, as `lines` in
 * src/mobile/homescreen.rs writes them: a line each, with when it begins, its text and its pieces,
 * `from:till:letters`. Nothing of Android's in here.
 */
final class Words {
    // The launcher needs a little wall time to show a picture sent over Binder.
    private static final long DELIVERY = 80;
    private static final long PREVIEW = 4000;

    static final Words NONE = new Words("");
    /** Where nobody sings for a while: it fills up until somebody does (src/mobile/homescreen.rs). */
    static final String NOTE = "\u266a";

    private final long[] starts;
    private final String[] text;
    /** Of each line, one piece after another: when it begins, when it ends, and the line's letters sung by then. */
    private final long[][] pieces;

    Words(String all) {
        String[] each = all.isEmpty() ? new String[0] : all.split("\n");
        starts = new long[each.length];
        text = new String[each.length];
        pieces = new long[each.length][];
        for (int i = 0; i < each.length; i++) {
            String[] of = each[i].split("\t", -1);
            starts[i] = Long.parseLong(of[0]);
            text[i] = of[1];
            String[] numbers = of[2].isEmpty() ? new String[0] : of[2].split("[: ]");
            pieces[i] = new long[numbers.length];
            for (int k = 0; k < numbers.length; k++) pieces[i][k] = Long.parseLong(numbers[k]);
        }
    }

    boolean none() {
        return starts.length == 0;
    }

    /** The line that began last, -1 before the first. */
    private int at(long now) {
        int i = Arrays.binarySearch(starts, now);
        // Of two that begin together the later one, unless it's an empty marker.
        while (i >= 0 && i + 1 < starts.length && starts[i + 1] == now) i++;
        if (i < 0) i = -i - 2;
        while (i > 0 && text[i].isEmpty() && starts[i - 1] == starts[i]) i--;
        return i;
    }

    /** The one to show: what's being sung, or where nobody sings what comes within `soon`; -1 for none. */
    int shown(long now, long soon) {
        int i = at(now);
        if (i >= 0 && !text[i].isEmpty()) return i;
        int next = after(i);
        return next >= 0 && starts[next] - now <= soon ? next : -1;
    }

    /** The next line with words, and the one before; -1 for none. */
    int after(int i) {
        for (i++; i < text.length; i++) if (sings(i)) return i;
        return -1;
    }

    int before(int i) {
        for (i = Math.min(i, text.length) - 1; i >= 0; i--) if (sings(i)) return i;
        return -1;
    }

    private boolean sings(int i) {
        return !text[i].isEmpty() && !text[i].equals(NOTE);
    }

    int last() {
        return before(text.length);
    }

    String line(int i) {
        return i < 0 ? null : text[i];
    }

    static long atLauncher(long now, float speed) {
        return now < 0 ? -1 : now + Math.round(DELIVERY * speed);
    }

    int widget(long at) {
        return shown(at, PREVIEW);
    }

    /** Wall time to the next visible change, including the preview after a break. */
    long waitFor(long now, float speed) {
        if (now < 0 || speed <= 0 || none()) return -1;
        long shown = atLauncher(now, speed), next = next(shown);
        if (next < 0) return -1;
        if (widget(shown) < 0) {
            int coming = after(at(shown));
            if (coming >= 0) next = Math.min(next, starts[coming] - PREVIEW);
        }
        return Math.max(1, (long) Math.ceil((next - shown) / (double) speed));
    }

    /**
     * How much of a line was sung, 0 to 1 of its letters. `whole`: a word has all of its light as
     * soon as it begins, for a widget that is drawn once with each.
     */
    float sung(int i, long now, boolean whole) {
        long[] p = pieces[i];
        if (p.length == 0) return now >= starts[i] ? 1 : 0;
        float letters = 0;
        for (int k = 0; k < p.length; k += 3) {
            if (p[k] > now) continue;
            float from = k == 0 ? 0 : p[k - 1], share = whole || p[k + 1] <= p[k] ? 1 : Math.min(1, (now - p[k]) / (float) (p[k + 1] - p[k]));
            letters = Math.max(letters, from + (p[k + 2] - from) * share);
        }
        return letters / p[p.length - 1];
    }

    /**
     * What of a line is still to be sung, in at most `most` pieces for a launcher that lights them
     * by itself: of each when it begins, in ms of the song from `now`, and up to which share of the
     * line's letters it goes. The first is only where they begin.
     */
    float[][] plan(int i, long now, int most) {
        long[] p = pieces[i];
        float all = p.length == 0 ? 1 : p[p.length - 1];
        java.util.List<double[]> left = new java.util.ArrayList<>();
        double from = 0;
        for (int k = 0; k < p.length; k += 3) {
            if (p[k + 1] > now || p[k] > now) left.add(new double[] {Math.max(p[k], now), Math.max(p[k + 1], p[k] + 1), left.isEmpty() ? from : p[k - 1], p[k + 2]});
            else from = p[k + 2];
        }
        while (left.size() > most) {
            int brief = 0;
            for (int k = 1; k + 1 < left.size(); k++) if (left.get(k + 1)[1] - left.get(k)[0] < left.get(brief + 1)[1] - left.get(brief)[0]) brief = k;
            double[] next = left.remove(brief + 1), one = left.get(brief);
            one[1] = next[1];
            one[3] = next[3];
        }
        while (!left.isEmpty() && left.size() < most) {
            int held = 0;
            for (int k = 1; k < left.size(); k++) if (left.get(k)[1] - left.get(k)[0] > left.get(held)[1] - left.get(held)[0]) held = k;
            double[] one = left.get(held);
            if (one[1] - one[0] < 300) break;
            double middle = (one[0] + one[1]) / 2, half = (one[2] + one[3]) / 2;
            left.add(held + 1, new double[] {middle, one[1], half, one[3]});
            one[1] = middle;
            one[3] = half;
        }
        float[][] plan = new float[2][left.size() + 1];
        plan[1][0] = (float) (left.isEmpty() ? 1 : left.get(0)[2] / all);
        for (int k = 0; k < left.size(); k++) {
            plan[0][k + 1] = (float) (left.get(k)[0] - now);
            plan[1][k + 1] = (float) (left.get(k)[3] / all);
        }
        return plan;
    }

    /** When the next word or line begins, -1 after the last. */
    long next(long now) {
        int i = at(now);
        int next = i + 1;
        while (next < starts.length && starts[next] <= now) next++;
        long soonest = next < starts.length ? starts[next] : Long.MAX_VALUE;
        if (i >= 0) for (int k = 0; k < pieces[i].length; k += 3) if (pieces[i][k] > now) soonest = Math.min(soonest, pieces[i][k]);
        return soonest == Long.MAX_VALUE ? -1 : soonest;
    }

    /** Whether a word is being sung right now, and so moves where it fills up. */
    boolean moves(long now) {
        int i = at(now);
        if (i >= 0) for (int k = 0; k < pieces[i].length; k += 3) if (pieces[i][k] <= now && now < pieces[i][k + 1]) return true;
        return false;
    }
}
