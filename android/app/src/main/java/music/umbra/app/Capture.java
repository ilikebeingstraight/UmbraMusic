package music.umbra.app;

import android.Manifest;
import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageManager;
import android.content.pm.ServiceInfo;
import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioPlaybackCaptureConfiguration;
import android.media.AudioRecord;
import android.media.projection.MediaProjection;
import android.media.projection.MediaProjectionManager;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;
import android.os.SystemClock;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.concurrent.locks.LockSupport;

/** One explicit request to identify media. No virtual display, microphone, disk or saved grant. */
public final class Capture extends Service {
    private static final String CHANNEL = "identification";
    private static final String STOP = "music.umbra.app.STOP_CAPTURE";
    private static final int NOTE = 4;
    private static final int RATE = 48000;
    private static final int LIMIT = 13000;

    // On the main thread. A permission dialog can pause the activity before we have consent.
    private static MainActivity resumed;
    private static Session active;
    private static int sequence;
    private Session running;

    static void start(long run) {
        Bridge.UI.post(() -> {
            MainActivity owner = MainActivity.current;
            if (active != null && active.run == run) return;
            if (active != null) active.end(0);
            if (Build.VERSION.SDK_INT < 29 || owner == null || owner != resumed || !MainActivity.visible) {
                Bridge.nativeCaptured(run, null, -1);
                return;
            }
            Session s = new Session(owner, run);
            active = s;
            try {
                s.begin();
            } catch (RuntimeException e) {
                s.end(-1);
            }
        });
    }

    static void stop(long run) {
        Bridge.UI.post(() -> {
            if (active != null && (run == 0 || run == active.run)) active.end(0);
        });
    }

    static void resume(MainActivity owner) {
        resumed = owner;
        if (active != null && active.owner == owner) active.advance();
    }

    static void pause(MainActivity owner) {
        if (resumed == owner) resumed = null;
        if (active != null && active.owner == owner && active.approved) active.end(0);
    }

    static void gone(MainActivity owner) {
        if (resumed == owner) resumed = null;
        if (active != null && active.owner == owner) active.end(0);
    }

    static void permissions(MainActivity owner, int code, int[] grants) {
        Session s = active;
        if (s == null || s.owner != owner || s.code != code || !s.waiting) return;
        s.waiting = false;
        for (int grant : grants) {
            if (grant != PackageManager.PERMISSION_GRANTED) {
                s.end(0);
                return;
            }
        }
        if (grants.length == 0) s.end(0);
        else s.advance();
    }

    static void consent(MainActivity owner, int code, int result, Intent data) {
        Session s = active;
        if (s == null || s.owner != owner || s.code != code || !s.asked || s.approved) return;
        if (result != Activity.RESULT_OK || data == null || !s.screenOn()) {
            s.end(0);
            return;
        }
        s.approved = true;
        s.grant = data;
        // The result can precede onResume. Never hold it for a later return to the app.
        Bridge.UI.postDelayed(s.abandon, 1200);
        s.advance();
    }

    private static final class Session extends BroadcastReceiver {
        final MainActivity owner;
        final long run;
        final int code = 0x4000 + (++sequence & 0x3fff);
        final Runnable timeout = () -> end(-1);
        final Runnable abandon = () -> end(0);
        final MediaProjection.Callback revoked = new MediaProjection.Callback() {
            @Override public void onStop() { end(0); }
        };
        boolean registered, waiting, asked, approved, started;
        Intent grant;
        Capture service;
        MediaProjection projection;
        volatile boolean closed;
        Thread reader;

        Session(MainActivity owner, long run) {
            this.owner = owner;
            this.run = run;
        }

        @Override public void onReceive(Context context, Intent intent) {
            if (Intent.ACTION_SCREEN_OFF.equals(intent.getAction())) end(0);
        }

        boolean screenOn() {
            return owner.getSystemService(PowerManager.class).isInteractive();
        }

        boolean allowed(String permission) {
            return owner.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
        }

        void begin() {
            if (!screenOn()) {
                end(0);
                return;
            }
            IntentFilter filter = new IntentFilter(Intent.ACTION_SCREEN_OFF);
            if (Build.VERSION.SDK_INT >= 33) owner.registerReceiver(this, filter, Context.RECEIVER_NOT_EXPORTED);
            else owner.registerReceiver(this, filter);
            registered = true;
            Bridge.UI.postDelayed(timeout, 75000);
            NotificationChannel channel = new NotificationChannel(CHANNEL, owner.getString(R.string.capture_channel), NotificationManager.IMPORTANCE_LOW);
            channel.setShowBadge(false);
            owner.getSystemService(NotificationManager.class).createNotificationChannel(channel);
            ArrayList<String> missing = new ArrayList<>();
            if (Build.VERSION.SDK_INT >= 33 && !allowed(Manifest.permission.POST_NOTIFICATIONS)) missing.add(Manifest.permission.POST_NOTIFICATIONS);
            if (!allowed(Manifest.permission.RECORD_AUDIO)) missing.add(Manifest.permission.RECORD_AUDIO);
            waiting = !missing.isEmpty();
            if (waiting) owner.requestPermissions(missing.toArray(new String[0]), code);
            else advance();
        }

        boolean permitted() {
            NotificationManager notes = owner.getSystemService(NotificationManager.class);
            NotificationChannel channel = notes.getNotificationChannel(CHANNEL);
            return screenOn() && allowed(Manifest.permission.RECORD_AUDIO)
                && (Build.VERSION.SDK_INT < 33 || allowed(Manifest.permission.POST_NOTIFICATIONS))
                && notes.areNotificationsEnabled() && channel != null && channel.getImportance() != NotificationManager.IMPORTANCE_NONE;
        }

        void advance() {
            if (closed || waiting || started || resumed != owner) return;
            try {
                if (!permitted()) {
                    end(0);
                } else if (!asked) {
                    asked = true;
                    Intent ask = owner.getSystemService(MediaProjectionManager.class).createScreenCaptureIntent();
                    owner.startActivityForResult(ask, code);
                } else if (approved) {
                    started = true;
                    // While resumed, so an abort before delivery needs no foreground promotion.
                    owner.startService(new Intent(owner, Capture.class).putExtra("run", run));
                }
            } catch (RuntimeException e) {
                end(-1);
            }
        }

        void end(int reason) {
            if (active != this) return;
            active = null;
            closed = true;
            LockSupport.unpark(reader);
            reader = null;
            grant = null;
            Bridge.UI.removeCallbacks(timeout);
            Bridge.UI.removeCallbacks(abandon);
            if (registered) {
                try { owner.unregisterReceiver(this); } catch (IllegalArgumentException ignored) {}
            }
            if (projection != null) {
                try { projection.unregisterCallback(revoked); } catch (RuntimeException ignored) {}
                try { projection.stop(); } catch (RuntimeException ignored) {}
            }
            if (service != null) {
                service.running = null;
                service.stopForeground(STOP_FOREGROUND_REMOVE);
                service.stopSelf();
            }
            Bridge.nativeCaptured(run, null, reason);
        }

        @android.annotation.TargetApi(29)
        void record(long until) {
            int reason = -1;
            AudioRecord audio = null;
            boolean recording = false;
            try {
                if (closed) return;
                AudioPlaybackCaptureConfiguration media = new AudioPlaybackCaptureConfiguration.Builder(projection)
                    .addMatchingUsage(AudioAttributes.USAGE_MEDIA).build();
                AudioFormat format = new AudioFormat.Builder().setSampleRate(RATE).setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                    .setChannelMask(AudioFormat.CHANNEL_IN_STEREO).build();
                int min = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_STEREO, AudioFormat.ENCODING_PCM_16BIT);
                if (min <= 0) return;
                audio = new AudioRecord.Builder().setAudioPlaybackCaptureConfig(media).setAudioFormat(format)
                    .setBufferSizeInBytes(Math.max(2 * min, RATE)).build();
                // Audio service calls can stall. The lifecycle thread only closes
                // the projection and wakes this worker, even during startup.
                if (audio.getState() != AudioRecord.STATE_INITIALIZED || closed) return;
                audio.startRecording();
                recording = true;
                if (closed || audio.getRecordingState() != AudioRecord.RECORDSTATE_RECORDING) return;
                short[] stereo = new short[RATE / 10];
                byte[] mono = new byte[stereo.length];
                int remaining = 0;
                while (!closed && SystemClock.elapsedRealtime() < until) {
                    int count = audio.read(stereo, 0, stereo.length, AudioRecord.READ_NON_BLOCKING);
                    if (count < 0 || closed || SystemClock.elapsedRealtime() >= until) break;
                    if (count < 2) {
                        LockSupport.parkNanos(40_000_000L);
                        continue;
                    }
                    // A notification channel can be silenced from the shade without leaving the app.
                    if (remaining <= 0) {
                        if (!permitted()) {
                            reason = 0;
                            break;
                        }
                        remaining = RATE;
                    }
                    int n = downmix(stereo, count, mono);
                    remaining -= n / 2;
                    byte[] samples = n == mono.length ? mono : Arrays.copyOf(mono, n);
                    if (closed || !Bridge.nativeCaptured(run, samples, RATE)) {
                        reason = 0;
                        break;
                    }
                }
            } catch (RuntimeException e) {
                reason = -1;
            } finally {
                if (audio != null) {
                    if (recording) {
                        try { audio.stop(); } catch (RuntimeException ignored) {}
                    }
                    try { audio.release(); } catch (RuntimeException ignored) {}
                }
                int result = reason;
                if (!closed) Bridge.UI.post(() -> end(result));
            }
        }
    }

    static int downmix(short[] stereo, int count, byte[] mono) {
        int n = count & ~1;
        for (int i = 0; i < n; i += 2) {
            int sample = (stereo[i] + stereo[i + 1]) / 2;
            mono[i] = (byte) sample;
            mono[i + 1] = (byte) (sample >> 8);
        }
        return n;
    }

    private Notification notification(Session s) {
        Intent stop = new Intent(this, Capture.class).setAction(STOP).putExtra("run", s.run);
        PendingIntent action = PendingIntent.getService(this, s.code, stop, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_ONE_SHOT);
        Notification.Builder note = new Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_note).setOngoing(true).setShowWhen(false)
            .setDeleteIntent(action)
            .setContentTitle(getString(R.string.capture_running)).setContentText(getString(R.string.capture_detail))
            .addAction(new Notification.Action.Builder(null, getString(R.string.capture_stop), action).build());
        if (Build.VERSION.SDK_INT >= 31) note.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        return note.build();
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        Session s = active;
        if (s == null || intent == null || intent.getLongExtra("run", -1) != s.run) {
            if (running == null) stopSelfResult(startId);
        } else if (STOP.equals(intent.getAction())) {
            s.end(0);
        } else if (running == null) {
            running = s;
            s.service = this;
            Bridge.UI.removeCallbacks(s.abandon);
            try {
                if (Build.VERSION.SDK_INT < 29 || !s.started || s.grant == null || resumed != s.owner || !s.permitted()) {
                    s.end(0);
                    return START_NOT_STICKY;
                }
                startForeground(NOTE, notification(s), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION);
                s.projection = getSystemService(MediaProjectionManager.class).getMediaProjection(Activity.RESULT_OK, s.grant);
                s.grant = null;
                s.projection.registerCallback(s.revoked, Bridge.UI);
                long until = SystemClock.elapsedRealtime() + LIMIT;
                Bridge.UI.removeCallbacks(s.timeout);
                Bridge.UI.postDelayed(s.timeout, LIMIT);
                s.reader = new Thread(() -> s.record(until), "identify-media");
                s.reader.start();
            } catch (RuntimeException e) {
                s.end(-1);
            }
        }
        return START_NOT_STICKY;
    }

    @Override public void onDestroy() {
        if (running != null) running.end(0);
        super.onDestroy();
    }

    @Override public IBinder onBind(Intent intent) {
        return null;
    }
}
