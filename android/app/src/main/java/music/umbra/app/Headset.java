package music.umbra.app;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.media.AudioDeviceInfo;
import android.os.SystemClock;
import android.view.KeyEvent;

/**
 * The buttons of headphones, cars and keyboards. Bluetooth ones say what they want, play or pause,
 * by what the phone told them last; a cable has one button, whose presses are counted here. As a
 * receiver it's for presses that come while Umbra has no player: long paused, or closed.
 */
public final class Headset extends BroadcastReceiver {
    /** No further press within this: that was all of them. */
    private static final long MORE = 350;
    private static final int STEP = 10_000;
    private static int presses;
    private static long lastDown = -1;
    private static int lastDevice;
    private static final Runnable COUNTED = () -> {
        int all = presses;
        presses = 0;
        PlaybackService.pressed(all == 1 ? PlaybackService.TOGGLE : all == 2 ? PlaybackService.NEXT : PlaybackService.PREVIOUS);
    };

    /** Whether it was one of ours. On the main thread. */
    static boolean key(KeyEvent key) {
        boolean first = key.getAction() == KeyEvent.ACTION_DOWN && key.getRepeatCount() == 0 && !key.isCanceled();
        if (first) {
            if (key.getDownTime() > 0 && key.getDownTime() <= lastDown && lastDevice == key.getDeviceId()) return true;
            lastDown = key.getDownTime();
            lastDevice = key.getDeviceId();
        }
        switch (key.getKeyCode()) {
            case KeyEvent.KEYCODE_HEADSETHOOK:
            case KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE:
                if (!first) return true;
                PlaybackService.stayAwake();
                Bridge.UI.removeCallbacks(COUNTED);
                presses++;
                if (presses >= 3) COUNTED.run();
                else Bridge.UI.postDelayed(COUNTED, MORE);
                return true;
            case KeyEvent.KEYCODE_MEDIA_PLAY:
                if (!first) return true;
                if (!PlaybackService.playing() && !keyboard(key)) knows(true);
                PlaybackService.pressed(PlaybackService.PLAY);
                return true;
            case KeyEvent.KEYCODE_MEDIA_PAUSE:
                if (first) pause(key);
                return true;
            case KeyEvent.KEYCODE_MEDIA_STOP:
                if (first) PlaybackService.pressed(PlaybackService.PAUSE);
                return true;
            case KeyEvent.KEYCODE_MEDIA_NEXT:
                if (first) PlaybackService.pressed(PlaybackService.NEXT);
                return true;
            case KeyEvent.KEYCODE_MEDIA_PREVIOUS:
                if (first) PlaybackService.pressed(PlaybackService.PREVIOUS);
                return true;
            case KeyEvent.KEYCODE_MEDIA_FAST_FORWARD:
            case KeyEvent.KEYCODE_MEDIA_SKIP_FORWARD:
            case KeyEvent.KEYCODE_MEDIA_STEP_FORWARD:
                if (first) PlaybackService.moved(PlaybackService.FORWARD, STEP);
                return true;
            case KeyEvent.KEYCODE_MEDIA_REWIND:
            case KeyEvent.KEYCODE_MEDIA_SKIP_BACKWARD:
            case KeyEvent.KEYCODE_MEDIA_STEP_BACKWARD:
                if (first) PlaybackService.moved(PlaybackService.BACK, STEP);
                return true;
            default:
                return false;
        }
    }

    /** Counted from the key, not from the later frame reporting a pause. */
    private static long lastPause = -Paused.SAME;

    private static void pause(KeyEvent key) {
        long now = SystemClock.elapsedRealtime();
        if (now - lastPause < Paused.SAME) return;
        lastPause = now;
        if (PlaybackService.playing()) {
            PlaybackService.pressed(PlaybackService.PAUSE);
            PlaybackService.paused();
        } else if (!keyboard(key) && PlaybackService.meansPlay(knows(false))) {
            // A case can send PAUSE just before the route disappears.
            PlaybackService.stayAwake();
            Bridge.UI.postDelayed(RESUME, 250);
        }
    }

    private static final Runnable RESUME = () -> {
        if (PlaybackService.mayResume()) PlaybackService.pressed(PlaybackService.PLAY);
    };

    static void cancel() {
        presses = 0;
        Bridge.UI.removeCallbacks(COUNTED);
        Bridge.UI.removeCallbacks(RESUME);
    }

    /** One with letters: its "pause" is never a "play". */
    private static boolean keyboard(KeyEvent key) {
        android.view.InputDevice from = key.getDevice();
        return from != null && !from.isVirtual() && from.getKeyboardType() == android.view.InputDevice.KEYBOARD_TYPE_ALPHABETIC;
    }

    /** Whether the headphones in use have ever said "play" while it was paused; `now`: they just did. */
    private static boolean knows(boolean now) {
        Context context = Widget.context();
        AudioDeviceInfo output = context == null ? null : PlaybackService.headphones(context);
        if (output == null) return false;
        String name = String.valueOf(output.getProductName());
        // A keyboard's PLAY while the buds were connected may have been stored under their name.
        if (buds(output)) return false;
        android.content.SharedPreferences kept = context.getSharedPreferences("headphones", Context.MODE_PRIVATE);
        if (now && !kept.getBoolean(name, false)) kept.edit().putBoolean(name, true).apply();
        return now || kept.getBoolean(name, false);
    }

    static boolean buds(AudioDeviceInfo output) {
        return "REDMI Buds 8 Lite".equalsIgnoreCase(String.valueOf(output.getProductName()).trim());
    }

    static KeyEvent of(Intent intent) {
        if (intent == null || !Intent.ACTION_MEDIA_BUTTON.equals(intent.getAction())) return null;
        try {
            if (android.os.Build.VERSION.SDK_INT >= 33) return intent.getParcelableExtra(Intent.EXTRA_KEY_EVENT, KeyEvent.class);
            android.os.Parcelable key = intent.getParcelableExtra(Intent.EXTRA_KEY_EVENT);
            return key instanceof KeyEvent ? (KeyEvent) key : null;
        } catch (RuntimeException invalid) {
            return null;
        }
    }

    @Override
    public void onReceive(Context context, Intent intent) {
        KeyEvent key = of(intent);
        if (key == null) return;
        // Umbra is there, only its player had gone: playing brings that back.
        if (Bridge.ready && (PlaybackService.running != null || MainActivity.current != null)) {
            key(key);
            return;
        }
        int code = key.getKeyCode();
        boolean plays = code == KeyEvent.KEYCODE_MEDIA_PLAY || code == KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE || code == KeyEvent.KEYCODE_HEADSETHOOK;
        if (!plays || key.getAction() != KeyEvent.ACTION_DOWN || key.getRepeatCount() > 0 || key.isCanceled()) return;
        try {
            context.startActivity(MainActivity.resume(context));
        } catch (RuntimeException e) {
            // Most phones don't let an app open from out of sight.
            android.util.Log.w("umbra", "not opened by a headset: " + e);
        }
    }
}
