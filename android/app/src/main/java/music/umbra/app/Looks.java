package music.umbra.app;

import android.content.Context;
import android.provider.Settings;

/**
 * How the widgets and the lock screen look and what the shadow does, as the settings page wrote it
 * (`src/mobile/widgets.rs`): `horizon=card;…;lock=off;bar=off;skip=1,dissolve,1.00;pause=…;back=…`. Kept
 * here too, for a widget that is drawn while the app isn't running.
 */
final class Looks {
    private static final String KEPT = "looks";
    private static final String[] TYPES = {"horizon", "eclipse", "square", "strip", "lock", "bar"}, PRESSES = {"skip", "pause", "back"};
    private static Looks now;

    /** By type; the last two, lock screen and camera bar, are `null` while the phone shows its own. */
    final String[] style = new String[6];
    /** By what was pressed: whether he comes, how, and how fast. */
    private final boolean[] on = {true, true, true};
    final String[] how = {"dissolve", "appears", "gather"};
    private final float[] speed = {1, 1, 1};

    static synchronized Looks get(Context context) {
        if (now == null) now = new Looks(context.getSharedPreferences(KEPT, Context.MODE_PRIVATE).getString("all", ""));
        return now;
    }

    /** Umbra's lock screen has stood there: the phone lets it, whatever its maker's switches are called. */
    static void lockWorks(Context context) {
        context.getSharedPreferences(KEPT, Context.MODE_PRIVATE).edit().putBoolean("lock", true).apply();
    }

    static boolean lockWorked(Context context) {
        return context.getSharedPreferences(KEPT, Context.MODE_PRIVATE).getBoolean("lock", false);
    }

    static synchronized void set(Context context, String all) {
        now = new Looks(all);
        context.getSharedPreferences(KEPT, Context.MODE_PRIVATE).edit().putString("all", all).apply();
    }

    private Looks(String all) {
        for (int i = 0; i < 4; i++) style[i] = WidgetArt.STYLES[i][0];
        for (String one : all.split(";")) {
            int at = one.indexOf('=');
            if (at < 0) continue;
            String key = one.substring(0, at), value = one.substring(at + 1);
            for (int i = 0; i < TYPES.length; i++) if (TYPES[i].equals(key) && WidgetArt.has(i, value)) style[i] = value;
            for (int i = 0; i < PRESSES.length; i++) {
                String[] parts = value.split(",");
                if (!PRESSES[i].equals(key) || parts.length != 3) continue;
                on[i] = parts[0].equals("1");
                how[i] = parts[1];
                try {
                    speed[i] = Math.max(0.25f, Math.min(4, Float.parseFloat(parts[2])));
                } catch (NumberFormatException e) {
                    speed[i] = 1;
                }
            }
        }
    }

    boolean shadow(Context context, int press) {
        // Not for one who has switched off the phone's own animations.
        return on[press] && Settings.Global.getFloat(context.getContentResolver(), Settings.Global.ANIMATOR_DURATION_SCALE, 1) > 0;
    }

    /** How long he's there, in ms. */
    int time(int press) {
        return Math.round(420 / speed[press]);
    }
}
