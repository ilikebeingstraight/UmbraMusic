package music.umbra.app;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.os.Build;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;

/** Auditions use the song's focus when possible. An empty queue needs no playback service. */
final class PreviewFocus {
    private static final int INTERRUPT = 12, CANCEL_PENDING = 13; // src/platform/android/media.rs
    private static PlaybackService borrowed;
    private static AudioManager manager;
    private static AudioFocusRequest temporary;
    private static long generation;
    private static MainActivity watching;

    // Cover a pending stream too. The playback service takes over when it starts.
    private static final BroadcastReceiver unplugged = new BroadcastReceiver() {
        @Override public void onReceive(Context context, Intent intent) {
            if (watching == null || !AudioManager.ACTION_AUDIO_BECOMING_NOISY.equals(intent.getAction())) return;
            if (temporary != null) interrupt();
            else Bridge.media(CANCEL_PENDING, 0);
        }
    };

    static void watch(MainActivity screen) {
        if (screen == null || !MainActivity.visible || PlaybackService.running != null || watching == screen) return;
        unwatch(watching);
        IntentFilter noisy = new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
        if (Build.VERSION.SDK_INT >= 33) screen.registerReceiver(unplugged, noisy, Context.RECEIVER_NOT_EXPORTED);
        else screen.registerReceiver(unplugged, noisy);
        watching = screen;
    }

    static void unwatch(MainActivity screen) {
        if (watching != null && watching == screen) {
            if (temporary != null && !MainActivity.visible) interrupt();
            watching.unregisterReceiver(unplugged);
            watching = null;
        }
    }

    /** Called on the command thread, never the mixer. A late answer must not start sound. */
    static String acquire() {
        FutureTask<Boolean> answer = new FutureTask<>(PreviewFocus::take);
        if (!Bridge.UI.post(answer)) return null;
        try {
            return answer.get(1, TimeUnit.SECONDS) ? "yes" : null;
        } catch (Exception e) {
            answer.cancel(false);
            Bridge.UI.post(() -> release(false));
            if (e instanceof InterruptedException) Thread.currentThread().interrupt();
            return null;
        }
    }

    private static boolean take() {
        if (!MainActivity.visible || MainActivity.current == null) return false;
        if (borrowed != null || temporary != null) return true;
        PlaybackService service = PlaybackService.running;
        if (service != null) {
            if (!service.previewFocus()) return false;
            borrowed = service;
            return true;
        }
        if (watching == null) return false;
        AudioManager audio = watching.getSystemService(AudioManager.class);
        long id = ++generation;
        AudioFocusRequest request = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
            .setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
            .setWillPauseWhenDucked(true)
            .setOnAudioFocusChangeListener(change -> {
                if (temporary != null && generation == id && change < 0) interrupt();
            }, Bridge.UI)
            .build();
        if (audio.requestAudioFocus(request) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) return false;
        manager = audio;
        temporary = request;
        return true;
    }

    static boolean holds(PlaybackService service) {
        return borrowed == service;
    }

    static void interrupt() {
        Bridge.media(INTERRUPT, 0);
        release(false);
    }

    static void release(boolean playing) {
        if (borrowed != null) {
            if (!playing) borrowed.endPreviewFocus();
            borrowed = null;
        }
        if (temporary != null) {
            manager.abandonAudioFocusRequest(temporary);
            temporary = null;
            manager = null;
        }
    }
}
