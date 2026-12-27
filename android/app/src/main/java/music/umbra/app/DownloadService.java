package music.umbra.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;

/**
 * Keeps downloads of albums and playlists going with the screen off: in front of Android, with
 * a quiet notification, until Rust says they are through. Everything here runs on the main thread.
 */
public class DownloadService extends Service {
    private static final String CHANNEL = "downloads";
    private static final int NOTE = 2;
    /** No download holds the processor longer than this without a word from Rust. */
    private static final long AT_MOST = 10 * 60 * 1000;

    private static DownloadService running;
    private static volatile boolean wanted, downloading;
    private static volatile String transfer = "";
    private static boolean spent, quitWhenDone;

    private PowerManager.WakeLock awake;

    /** Said again with each song that is through. */
    static void request(boolean on) {
        downloading = on;
        hold();
    }

    /** What a playlist transfer says in the notification. Empty: it has ended. */
    static void transfer(String title) {
        boolean changed = !title.equals(transfer);
        transfer = title;
        hold();
        if (changed) Bridge.UI.post(() -> {
            if (running != null && wanted && !spent) running.toFront();
        });
    }

    private static void hold() {
        // Publish before posting. The task can be dismissed before the main thread gets here.
        wanted = downloading || !transfer.isEmpty();
        Bridge.UI.post(DownloadService::update);
    }

    static boolean deferQuit() {
        quitWhenDone = wanted;
        return quitWhenDone;
    }

    static void foreground() {
        quitWhenDone = false;
        spent = false;
        if (wanted && running == null) update();
    }

    private static void update() {
        if (running != null) {
            if (wanted && !spent) running.awake.acquire(AT_MOST);
            else running.stopSelf();
        } else if (wanted && !spent && MainActivity.current != null) {
            // From out of sight Android refuses it: they go on while they may.
            try {
                MainActivity.current.startForegroundService(new Intent(MainActivity.current, DownloadService.class));
            } catch (RuntimeException e) {
                spent = true;
                android.util.Log.w("umbra", "no download service: " + e);
            }
        }
        if (!wanted && quitWhenDone && MainActivity.current == null && !PlaybackService.stays()) Bridge.quit();
    }

    @Override
    public void onCreate() {
        super.onCreate();
        running = this;
        NotificationChannel channel = new NotificationChannel(CHANNEL, getString(R.string.channel_downloads), NotificationManager.IMPORTANCE_LOW);
        channel.setShowBadge(false);
        getSystemService(NotificationManager.class).createNotificationChannel(channel);
        awake = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "umbra:downloading");
        awake.setReferenceCounted(false);
        awake.acquire(AT_MOST);
        // Already here: stopped before `onStartCommand` it would count as never having come, a crash.
        toFront();
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        if (!wanted || spent) stopSelf();
        return START_NOT_STICKY;
    }

    private void toFront() {
        Notification note = new Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_note)
            .setContentTitle(transfer.isEmpty() ? getString(R.string.downloading) : transfer)
            .setOnlyAlertOnce(true)
            .setContentIntent(PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE))
            .setCategory(Notification.CATEGORY_PROGRESS)
            .setProgress(0, 0, true)
            .setOngoing(true)
            .setShowWhen(false)
            .build();
        try {
            if (Build.VERSION.SDK_INT >= 29) startForeground(NOTE, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
            else startForeground(NOTE, note);
        } catch (RuntimeException e) {
            spent = true;
            stopSelf();
            android.util.Log.w("umbra", "downloads not in front: " + e);
        }
    }

    /** Android 15 gives this kind six hours a day, and ends an app that stays longer. */
    @Override
    public void onTimeout(int startId, int type) {
        spent = true;
        stopSelf();
    }

    @Override
    public void onDestroy() {
        running = null;
        if (awake.isHeld()) awake.release();
        super.onDestroy();
        // One that began while this one was on its way out gets a service of its own.
        if (wanted && !spent) update();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
