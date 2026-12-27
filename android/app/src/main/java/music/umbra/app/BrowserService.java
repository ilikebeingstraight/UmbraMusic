package music.umbra.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.net.Uri;
import android.os.Build;
import android.os.IBinder;

// Main thread only. The URL and the verifier never travel in a service Intent.
public final class BrowserService extends Service {
    private static final String CHANNEL = "spotify-login";
    private static final int NOTE = 37;
    private static BrowserService running;
    private static long latest;
    private static Uri pending;
    private final Runnable expire = this::finish;

    static void request(long turn, String page) {
        if (turn < latest) return;
        if (page.isEmpty()) {
            if (turn == latest) {
                pending = null;
                if (running != null) running.finish();
            }
            return;
        }
        MainActivity screen = MainActivity.current;
        if (turn <= latest) return;
        latest = turn;
        if (screen == null || !MainActivity.visible) {
            Bridge.nativeBrowserFailed(turn);
            return;
        }
        pending = Uri.parse(page);
        try {
            screen.startForegroundService(new Intent(screen, BrowserService.class).putExtra("turn", turn));
        } catch (RuntimeException denied) {
            pending = null;
            // Keep the ordinary browser available even on a restricted device.
            if (!show(screen, Uri.parse(page))) Bridge.nativeBrowserFailed(turn);
        }
    }

    private static boolean show(MainActivity screen, Uri page) {
        Intent view = new Intent(Intent.ACTION_VIEW, page).addCategory(Intent.CATEGORY_BROWSABLE);
        // Resolve an ordinary HTTPS page so an installed Spotify app cannot take this link.
        view.setSelector(new Intent(Intent.ACTION_VIEW, Uri.parse("https://example.invalid/"))
            .addCategory(Intent.CATEGORY_BROWSABLE));
        try {
            screen.startActivity(view);
            return true;
        } catch (RuntimeException unavailable) {
            // Keep URLs out of logs. Umbra still offers its own sign-in page and Cancel.
            return false;
        }
    }

    @Override public void onCreate() {
        super.onCreate();
        running = this;
        NotificationChannel channel = new NotificationChannel(CHANNEL, getString(R.string.spotify_login), NotificationManager.IMPORTANCE_LOW);
        channel.setShowBadge(false);
        getSystemService(NotificationManager.class).createNotificationChannel(channel);
    }

    @Override public int onStartCommand(Intent intent, int flags, int id) {
        Notification note = new Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_note)
            .setContentTitle(getString(R.string.spotify_login))
            .setContentText(getString(R.string.spotify_return))
            .setContentIntent(PendingIntent.getActivity(this, NOTE, new Intent(this, MainActivity.class),
                PendingIntent.FLAG_IMMUTABLE))
            .setOngoing(true).setShowWhen(false).build();
        boolean foreground = true;
        try {
            if (Build.VERSION.SDK_INT >= 34) startForeground(NOTE, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_SHORT_SERVICE);
            else startForeground(NOTE, note);
        } catch (RuntimeException denied) {
            foreground = false;
        }
        if (pending == null || intent == null) {
            finish();
        } else if (intent.getLongExtra("turn", -1) == latest) {
            Uri page = pending;
            pending = null;
            MainActivity screen = MainActivity.current;
            if (screen == null || !MainActivity.visible || !show(screen, page)) {
                Bridge.nativeBrowserFailed(latest);
                finish();
            } else if (!foreground) {
                finish();
            } else {
                Bridge.UI.removeCallbacks(expire);
                Bridge.UI.postDelayed(expire, 150_000);
            }
        }
        return START_NOT_STICKY;
    }

    private void finish() {
        Bridge.UI.removeCallbacks(expire);
        stopForeground(STOP_FOREGROUND_REMOVE);
        stopSelf();
    }

    @Override public void onTimeout(int id) { finish(); }
    @Override public void onTimeout(int id, int type) { finish(); }
    @Override public IBinder onBind(Intent intent) { return null; }

    @Override public void onDestroy() {
        Bridge.UI.removeCallbacks(expire);
        if (running == this) running = null;
        super.onDestroy();
    }
}
