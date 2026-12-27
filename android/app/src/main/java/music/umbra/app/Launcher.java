package music.umbra.app;

import android.content.ComponentName;
import android.content.Context;
import android.content.pm.PackageManager;
import android.os.Build;
import java.util.ArrayList;

/** Only the aliases can be switched. MainActivity must stay alive and reachable by the player. */
final class Launcher {
    private static final String[] IDS = {"classic", "eclipse", "smoke", "midnight", "silver", "noir"};

    private Launcher() {}

    private static ComponentName alias(Context context, int index) {
        return new ComponentName(context, context.getPackageName() + ".Launcher_" + IDS[index]);
    }

    private static boolean enabled(PackageManager pm, Context context, int index) {
        int state = pm.getComponentEnabledSetting(alias(context, index));
        return state == PackageManager.COMPONENT_ENABLED_STATE_ENABLED
            || (state == PackageManager.COMPONENT_ENABLED_STATE_DEFAULT && index == 0);
    }

    /** Read Android's choice, including after a settings import. Ambiguous changes don't count. */
    static String current() {
        Context context = Widget.context();
        if (context == null) return null;
        PackageManager pm = context.getPackageManager();
        String current = null;
        for (int i = 0; i < IDS.length; i++) {
            if (!enabled(pm, context, i)) continue;
            if (current != null) return null;
            current = IDS[i];
        }
        return current;
    }

    private static int state(int index, int chosen) {
        if ((index == chosen) == (index == 0)) return PackageManager.COMPONENT_ENABLED_STATE_DEFAULT;
        return index == chosen ? PackageManager.COMPONENT_ENABLED_STATE_ENABLED : PackageManager.COMPONENT_ENABLED_STATE_DISABLED;
    }

    static void set(String id) {
        Context context = MainActivity.current;
        if (context == null || !MainActivity.visible) return;
        int chosen = 0;
        while (chosen < IDS.length && !IDS[chosen].equals(id)) chosen++;
        if (chosen == IDS.length) return;
        PackageManager pm = context.getPackageManager();
        if (Build.VERSION.SDK_INT >= 33) {
            together(pm, context, chosen);
            return;
        }

        // On older phones there is no batch operation. Never leave the phone with no entry.
        ComponentName next = alias(context, chosen);
        int before = pm.getComponentEnabledSetting(next);
        pm.setComponentEnabledSetting(next, state(chosen, chosen), PackageManager.DONT_KILL_APP);
        if (!enabled(pm, context, chosen)) return;
        for (int i = 0; i < IDS.length; i++) {
            if (i == chosen || !enabled(pm, context, i)) continue;
            try {
                pm.setComponentEnabledSetting(alias(context, i), state(i, chosen), PackageManager.DONT_KILL_APP);
            } catch (RuntimeException e) {
                if (enabled(pm, context, i)) pm.setComponentEnabledSetting(next, before, PackageManager.DONT_KILL_APP);
                throw e;
            }
        }
    }

    @android.annotation.TargetApi(33)
    private static void together(PackageManager pm, Context context, int chosen) {
        ArrayList<PackageManager.ComponentEnabledSetting> changes = new ArrayList<>();
        for (int i = 0; i < IDS.length; i++) {
            changes.add(new PackageManager.ComponentEnabledSetting(alias(context, i), state(i, chosen), PackageManager.DONT_KILL_APP));
        }
        pm.setComponentEnabledSettings(changes);
    }
}
