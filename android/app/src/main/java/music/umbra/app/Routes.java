package music.umbra.app;

import android.annotation.TargetApi;
import android.content.Context;
import android.content.Intent;
import android.media.AudioAttributes;
import android.media.AudioDeviceCallback;
import android.media.AudioDeviceInfo;
import android.media.AudioManager;
import android.media.MediaRoute2Info;
import android.media.MediaRouter;
import android.media.MediaRouter2;
import android.media.VolumeProvider;
import android.media.session.MediaSession;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.provider.Settings;
import android.view.KeyEvent;
import java.lang.ref.WeakReference;
import java.util.Objects;
import java.util.concurrent.atomic.AtomicBoolean;

/** Music follows Android's media output. Never change call audio or enumerate paired devices. */
final class Routes extends AudioDeviceCallback {
    private static Routes watching;
    private static WifiManager.MulticastLock lock;
    private static volatile String name;
    private static final AtomicBoolean failed = new AtomicBoolean();

    // Independent of the chooser. A remote session can outlive the activity.
    private static Speaker speaker;
    private static Speaker bound;
    private static WeakReference<PlaybackService> owner = new WeakReference<>(null);

    private static final class Speaker extends VolumeProvider {
        final long turn;
        private int audible;

        Speaker(long turn, int level) {
            super(VOLUME_CONTROL_ABSOLUTE, 100, level);
            this.turn = turn;
            audible = Math.max(1, level);
        }

        void mirror(int level) {
            if (level > 0) audible = level;
            if (getCurrentVolume() != level) setCurrentVolume(level);
        }

        private void request(int level) {
            int next = Math.max(0, Math.min(getMaxVolume(), level));
            if (this != speaker || next == getCurrentVolume()) return;
            // Count held keys immediately, even before the receiver replies.
            mirror(next);
            Bridge.nativeSpeakerVolume(turn, next);
        }

        void adjust(int direction) {
            int now = getCurrentVolume();
            switch (direction) {
                case AudioManager.ADJUST_RAISE: request(now + 2); break;
                case AudioManager.ADJUST_LOWER: request(now - 2); break;
                case AudioManager.ADJUST_MUTE: request(0); break;
                case AudioManager.ADJUST_UNMUTE: if (now == 0) request(audible); break;
                case AudioManager.ADJUST_TOGGLE_MUTE: request(now == 0 ? audible : 0); break;
            }
        }

        @Override public void onAdjustVolume(int direction) {
            Bridge.UI.post(() -> adjust(direction));
        }

        @Override public void onSetVolumeTo(int level) {
            Bridge.UI.post(() -> request(level));
        }
    }

    static void volumeStream(MainActivity activity) {
        activity.setVolumeControlStream(speaker == null ? AudioManager.STREAM_MUSIC : AudioManager.USE_DEFAULT_STREAM_TYPE);
    }

    static boolean volumeKey(KeyEvent event) {
        if (speaker == null) return false;
        int direction;
        switch (event.getKeyCode()) {
            case KeyEvent.KEYCODE_VOLUME_UP: direction = AudioManager.ADJUST_RAISE; break;
            case KeyEvent.KEYCODE_VOLUME_DOWN: direction = AudioManager.ADJUST_LOWER; break;
            case KeyEvent.KEYCODE_VOLUME_MUTE: direction = AudioManager.ADJUST_TOGGLE_MUTE; break;
            default: return false;
        }
        if (event.getAction() == KeyEvent.ACTION_DOWN &&
                (direction != AudioManager.ADJUST_TOGGLE_MUTE || event.getRepeatCount() == 0)) {
            speaker.adjust(direction);
        }
        return true;
    }

    static void speakerLevel(long turn, int level) {
        if (turn == 0) {
            speaker = null;
        } else if (speaker == null || speaker.turn != turn) {
            speaker = new Speaker(turn, level);
        } else {
            speaker.mirror(level);
        }
        if (MainActivity.current != null) volumeStream(MainActivity.current);
        bindSpeaker();
    }

    // PlaybackService starts asynchronously. Never poll for it in the background.
    private static final Runnable afterStart = () -> {
        if (PlaybackService.running != null) bindSpeaker();
    };

    static void bindSpeaker() {
        PlaybackService service = PlaybackService.running;
        if (speaker == null && bound == null) return;
        if (service != null && owner.get() == service && bound == speaker) return;
        Bridge.UI.removeCallbacks(afterStart);
        if (service == null) {
            bound = null;
            if (speaker != null) Bridge.UI.postDelayed(afterStart, 250);
            return;
        }
        try {
            // Umbra exposes its running service, but keeps its sole MediaSession private.
            // Only inspect our app class. Never create a competing system session.
            java.lang.reflect.Field field = PlaybackService.class.getDeclaredField("session");
            field.setAccessible(true);
            MediaSession session = (MediaSession) field.get(service);
            if (speaker != null) {
                session.setPlaybackToRemote(speaker);
            } else {
                session.setPlaybackToLocal(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build());
            }
            bound = speaker;
            owner = new WeakReference<>(service);
        } catch (ReflectiveOperationException | RuntimeException unavailable) {
            // Foreground key forwarding and the in-app slider still reach the receiver.
            android.util.Log.w("umbra", "Media session volume unavailable", unavailable);
        }
    }

    private final Context app;
    private final AudioManager audio;
    private Runnable unwatchController;

    private Routes(Context app) {
        this.app = app;
        audio = app.getSystemService(AudioManager.class);
    }

    /** Read on the Rust thread. A name is always trimmed. A lone newline reports a failed launch once. */
    static String route() {
        return failed.getAndSet(false) ? "\n" : name;
    }

    static void run(int action) {
        Bridge.UI.post(() -> {
            if (action == 0) {
                unwatch();
                return;
            }
            MainActivity activity = MainActivity.current;
            if (activity == null || !MainActivity.visible || activity.isFinishing()) return;
            if (action == 1 && watching == null) {
                watching = new Routes(activity.getApplicationContext());
                watching.start();
            } else if (action == 2 && !choose(activity)) {
                failed.set(true);
                Bridge.nativeRoutes();
            }
        });
    }

    private static boolean choose(MainActivity activity) {
        if (Build.VERSION.SDK_INT >= 34) {
            try {
                if (MediaRouter2.getInstance(activity).showSystemOutputSwitcher()) return true;
            } catch (RuntimeException ignored) {}
        }
        for (String action : new String[] { Settings.ACTION_BLUETOOTH_SETTINGS, Settings.ACTION_SOUND_SETTINGS, Settings.ACTION_SETTINGS }) {
            try {
                activity.startActivity(new Intent(action));
                return true;
            } catch (RuntimeException ignored) {}
        }
        return false;
    }

    private void start() {
        try {
            if (audio != null) audio.registerAudioDeviceCallback(this, Bridge.UI);
        } catch (RuntimeException ignored) {}
        if (Build.VERSION.SDK_INT >= 30) {
            try {
                unwatchController = observe();
            } catch (RuntimeException ignored) {}
        }
        changed();
    }

    /** Also hear a switch between two outputs which were already connected. No route scan. */
    @TargetApi(30)
    private Runnable observe() {
        MediaRouter2 router = MediaRouter2.getInstance(app);
        MediaRouter2.ControllerCallback listener = new MediaRouter2.ControllerCallback() {
            @Override
            public void onControllerUpdated(MediaRouter2.RoutingController controller) {
                changed();
            }
        };
        router.registerControllerCallback(app.getMainExecutor(), listener);
        return () -> router.unregisterControllerCallback(listener);
    }

    private CharSequence selected() {
        if (Build.VERSION.SDK_INT >= 33 && audio != null) {
            try {
                AudioAttributes music = new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build();
                for (AudioDeviceInfo d : audio.getAudioDevicesForAttributes(music)) {
                    if (d.getType() != AudioDeviceInfo.TYPE_BUILTIN_SPEAKER && d.getProductName() != null) return d.getProductName();
                }
            } catch (RuntimeException ignored) {}
        }
        if (Build.VERSION.SDK_INT >= 30) {
            try {
                for (MediaRoute2Info r : MediaRouter2.getInstance(app).getSystemController().getSelectedRoutes()) {
                    if (r.getName() != null) return r.getName();
                }
            } catch (RuntimeException ignored) {}
        }
        try {
            MediaRouter router = app.getSystemService(MediaRouter.class);
            MediaRouter.RouteInfo current = router == null ? null : router.getSelectedRoute(MediaRouter.ROUTE_TYPE_LIVE_AUDIO);
            return current == null ? null : current.getName();
        } catch (RuntimeException ignored) {
            return null;
        }
    }

    private void changed() {
        if (watching != this || !MainActivity.visible) return;
        CharSequence value = selected();
        String next = value == null ? null : value.toString().trim();
        if (Objects.equals(next, name)) return;
        name = next;
        Bridge.nativeRoutes();
    }

    @Override public void onAudioDevicesAdded(AudioDeviceInfo[] added) { changed(); }
    @Override public void onAudioDevicesRemoved(AudioDeviceInfo[] removed) { changed(); }

    private static void unwatch() {
        Routes old = watching;
        watching = null;
        name = null;
        failed.set(false);
        if (old == null) return;
        try {
            if (old.audio != null) old.audio.unregisterAudioDeviceCallback(old);
        } catch (RuntimeException ignored) {}
        try {
            if (old.unwatchController != null) old.unwatchController.run();
        } catch (RuntimeException ignored) {}
    }

    /** Only while the user has enabled network discovery and its listener is active. */
    static void multicast(boolean on) {
        Bridge.UI.post(() -> {
            MainActivity activity = MainActivity.current;
            if (!on || activity == null || !MainActivity.visible || activity.isFinishing()) {
                release();
                return;
            }
            if (lock != null) return;
            try {
                WifiManager wifi = activity.getApplicationContext().getSystemService(WifiManager.class);
                if (wifi == null) return;
                WifiManager.MulticastLock listen = wifi.createMulticastLock("Umbra:discovery");
                listen.setReferenceCounted(false);
                listen.acquire();
                lock = listen;
            } catch (RuntimeException ignored) {
                // Some phones deliver multicast without the lock.
            }
        });
    }

    private static void release() {
        WifiManager.MulticastLock held = lock;
        lock = null;
        try {
            if (held != null && held.isHeld()) held.release();
        } catch (RuntimeException ignored) {}
    }

    /** onStop, even when Android is replacing the activity and the player stays up. */
    static void stop() {
        unwatch();
        release();
    }
}
