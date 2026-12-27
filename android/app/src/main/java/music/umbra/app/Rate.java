package music.umbra.app;

import android.Manifest;
import android.app.Activity;
import android.content.Context;
import android.content.pm.PackageManager;
import android.database.ContentObserver;
import android.net.Uri;
import android.os.Build;
import android.os.PowerManager;
import android.os.SystemClock;
import android.provider.Settings;
import android.view.Display;
import android.view.WindowManager;

/**
 * How many pictures a second the screen shows. Asked for its highest rate, most phones give it. A
 * Xiaomi holds every app that isn't on a list of its own at 60, whatever it asks for and whatever
 * its settings say: it writes that into a setting as an app comes to the front. Umbra may write
 * there too once a permission was given from a computer, and does while it is on screen:
 * `adb shell pm grant music.umbra.app android.permission.WRITE_SECURE_SETTINGS`
 */
final class Rate {
    private static final String CAP = "miui_refresh_rate";
    /** Lifted this long after the last movement. */
    private static final long REST = 15_000;
    private static long since;
    private static int times;
    private static int previous, raised;

    private Rate() {}

    static Display screen(Activity of) {
        return Build.VERSION.SDK_INT >= 30 ? of.getDisplay() : of.getWindowManager().getDefaultDisplay();
    }

    /** The mode with the most pictures a second at the size the screen is set to: 90, 120, 144, 165. */
    private static Display.Mode best(Display screen) {
        Display.Mode now = screen.getMode(), best = now;
        for (Display.Mode mode : screen.getSupportedModes())
            if (mode.getPhysicalWidth() == now.getPhysicalWidth() && mode.getPhysicalHeight() == now.getPhysicalHeight() && mode.getRefreshRate() > best.getRefreshRate()) best = mode;
        return best;
    }

    /** On: as many as it can. Off: as the phone likes, which saves its battery. */
    static void swift(Activity of, boolean on) {
        Display screen = screen(of);
        if (screen == null) return;
        WindowManager.LayoutParams at = of.getWindow().getAttributes();
        int wanted = on ? best(screen).getModeId() : 0;
        if (at.preferredDisplayModeId != wanted) {
            at.preferredDisplayModeId = wanted;
            of.getWindow().setAttributes(at);
        }
        if (of instanceof LockActivity) return;
        Bridge.UI.removeCallbacks(LOWER);
        if (on) lift(of);
        else if (MainActivity.visible && raised != 0) Bridge.UI.postDelayed(LOWER, REST);
    }

    // ---- The cap

    private static int cap(Context context) {
        return Settings.Secure.getInt(context.getContentResolver(), CAP, 0);
    }

    private static int most(Activity of) {
        Display screen = screen(of);
        return screen == null ? 0 : Math.round(best(screen).getRefreshRate());
    }

    private static boolean may(Context context) {
        return context.checkSelfPermission(Manifest.permission.WRITE_SECURE_SETTINGS) == PackageManager.PERMISSION_GRANTED;
    }

    /** What the phone holds Umbra at although its screen could do more; 0 when it doesn't, or needn't. */
    static int heldAt(Activity of) {
        int cap = cap(of);
        return cap > 0 && cap < most(of) && !may(of) ? cap : 0;
    }

    private static void lift(Activity of) {
        int cap = cap(of), most = most(of);
        if (cap <= 0 || cap >= most || !MainActivity.visible || !may(of) || of.getSystemService(PowerManager.class).isPowerSaveMode()) return;
        // The phone does it once as Umbra comes to the front. Should it insist, it has its way.
        long now = SystemClock.uptimeMillis();
        if (now - since > 10_000) {
            since = now;
            times = 0;
        }
        if (++times <= 5 && write(of, most)) {
            if (raised == 0) previous = cap;
            raised = most;
        }
    }

    private static final Runnable LOWER = () -> {
        MainActivity of = MainActivity.current;
        if (of != null && MainActivity.visible && !Bridge.swift) restore(of);
    };

    private static void restore(Context context) {
        if (raised != 0 && may(context) && cap(context) == raised) write(context, previous);
        raised = 0;
    }

    private static boolean write(Context context, int rate) {
        try {
            return Settings.Secure.putInt(context.getContentResolver(), CAP, rate);
        } catch (RuntimeException e) {
            android.util.Log.w("umbra", "the screen's rate stays: " + e);
            return false;
        }
    }

    /** The phone's own word on it, as Umbra comes to the front. */
    private static final ContentObserver HEARD = new ContentObserver(Bridge.UI) {
        @Override
        public void onChange(boolean self) {
            MainActivity of = MainActivity.current;
            if (of == null || !MainActivity.visible) return;
            // It writes its own over ours as Umbra comes to the front: that one is to be put back later.
            if (raised != 0 && cap(of) != raised) raised = 0;
            if (Bridge.swift) lift(of);
        }
    };

    static void watch(Activity of, boolean on) {
        if (!on) {
            Bridge.UI.removeCallbacks(LOWER);
            of.getContentResolver().unregisterContentObserver(HEARD);
            restore(of);
        }
        else if (cap(of) > 0 && may(of)) of.getContentResolver().registerContentObserver(Settings.Secure.getUriFor(CAP), false, HEARD);
        if (on && Bridge.swift) lift(of);
    }
}
