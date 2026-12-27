package music.umbra.app;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.os.Build;
import android.os.PowerManager;

/** One watch per visible stretch. Both callbacks run on the main thread. */
final class PowerWatch extends BroadcastReceiver {
    private MainActivity screen;
    private final PowerManager power;
    private Runnable detach;
    private boolean hot;

    PowerWatch(MainActivity screen) {
        this.screen = screen;
        power = screen.getApplicationContext().getSystemService(PowerManager.class);
        IntentFilter saver = new IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED);
        if (Build.VERSION.SDK_INT >= 33) screen.registerReceiver(this, saver, Context.RECEIVER_NOT_EXPORTED);
        else screen.registerReceiver(this, saver);
        if (Build.VERSION.SDK_INT >= 29) {
            try {
                detach = Thermal.listen(power, this);
                hot = power.getCurrentThermalStatus() >= PowerManager.THERMAL_STATUS_SEVERE;
            } catch (RuntimeException unavailable) {
                // Battery Saver still works if the thermal service is unavailable.
            }
        }
        report();
    }

    @Override public void onReceive(Context context, Intent intent) {
        report();
    }

    private void report() {
        if (screen != null && screen == MainActivity.current && MainActivity.visible)
            Bridge.nativePower(power.isPowerSaveMode(), hot);
    }

    void stop() {
        MainActivity old = screen;
        screen = null; // A thermal callback may already be queued.
        old.unregisterReceiver(this);
        if (detach != null) {
            try {
                detach.run();
            } catch (RuntimeException unavailable) {
                // The system service went away.
            }
        }
    }

    /** Keep the listener type out of classes loaded before Android 10. */
    private static final class Thermal {
        static Runnable listen(PowerManager power, PowerWatch watch) {
            PowerManager.OnThermalStatusChangedListener listener = status -> {
                watch.hot = status >= PowerManager.THERMAL_STATUS_SEVERE;
                watch.report();
            };
            power.addThermalStatusListener(listener);
            return () -> power.removeThermalStatusListener(listener);
        }
    }
}
