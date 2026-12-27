package music.umbra.app;

import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.LocaleList;
import android.os.Looper;
import android.provider.Settings;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.security.GeneralSecurityException;
import java.security.KeyStore;
import java.util.TimeZone;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/**
 * Between the app, which is Rust (src/platform/android), and Android. Rust calls the static
 * methods from any thread and by name; the native ones are its. What the screen was last told
 * is kept here, for the next one: the app outlives its activity while music plays.
 */
final class Bridge {
    static final Handler UI = new Handler(Looper.getMainLooper());
    static boolean darkIcons, barsHidden, takesBack, screenOn, swift;

    private Bridge() {}

    // A widget or a restarted service can be the first component in this process.
    static volatile boolean ready;

    static void start() {
        if (ready) return;
        System.loadLibrary("umbra_music");
        ready = true;
    }

    static void quit() {
        if (!ready || DownloadService.deferQuit()) return;
        ready = false;
        nativeQuit();
    }

    static void media(int what, long ms) {
        if (ready) nativeMedia(what, ms);
    }

    static long position() {
        return ready ? nativePosition() : -1;
    }

    static void wantWords(boolean on) {
        if (ready) nativeWords(on);
    }

    // ---- The screen

    static String canCapture() { return Build.VERSION.SDK_INT >= 29 ? "yes" : "no"; }
    static void startCapture(long run) { Capture.start(run); }
    static void stopCapture(long run) { Capture.stop(run); }
    static native boolean nativeCaptured(long run, byte[] pcm, int rate);

    static void setIcon(String id) { Launcher.set(id); }
    static String launcherIcon() { return Launcher.current(); }

    static void bars(boolean dark, boolean hidden) {
        UI.post(() -> {
            darkIcons = dark;
            barsHidden = hidden;
            if (MainActivity.current != null) MainActivity.current.bars();
        });
    }

    static void takeBack(boolean on) {
        UI.post(() -> {
            takesBack = on;
            if (MainActivity.current != null) MainActivity.current.takeBack();
        });
    }

    static void keepScreenOn(boolean on) {
        UI.post(() -> {
            screenOn = on;
            if (MainActivity.current != null) MainActivity.current.keepScreenOn();
        });
    }

    /** Something moves: as many pictures a second as the screen has. */
    static void swift(boolean on) {
        UI.post(() -> {
            swift = on;
            if (MainActivity.current != null) Rate.swift(MainActivity.current, on);
        });
    }

    /** How many it shows now. */
    static String hertz() {
        MainActivity of = MainActivity.current;
        android.view.Display screen = of == null ? null : Rate.screen(of);
        return screen == null ? "60" : Float.toString(screen.getRefreshRate());
    }

    /** What the phone holds Umbra at although its screen could do more; 0 when it doesn't. */
    static String heldAt() {
        MainActivity of = MainActivity.current;
        return of == null ? "0" : Integer.toString(Rate.heldAt(of));
    }

    static void leave() {
        UI.post(() -> {
            if (MainActivity.current != null) MainActivity.current.moveTaskToBack(true);
        });
    }

    /** The app ends: Rust saves and ends the process. */
    static void close() {
        ready = false;
        UI.post(() -> {
            PlaybackService.stop();
            if (MainActivity.current == null) return;
            Widget.asleep(MainActivity.current);
            MainActivity.current.finishAndRemoveTask();
        });
    }

    static void haptic(int kind) {
        UI.post(() -> {
            if (MainActivity.current != null) MainActivity.current.haptic(kind);
        });
    }

    /** 0: no field is typed into. 1: another one is. 2: it was tapped. 3: its cursor was moved. */
    static void typing(int what) {
        UI.post(() -> {
            if (MainActivity.current != null) MainActivity.current.input.typing(what);
        });
    }

    static void controls(String nodes) {
        UI.post(() -> {
            MainActivity m = MainActivity.current;
            if (m != null && m.access != null) m.access.update(nodes);
        });
    }

    // ---- The phone

    static String timeZone() {
        return TimeZone.getDefault().getID();
    }

    /** As the phone's settings list them, `pt-PT,en-US`. */
    static String languages() {
        return LocaleList.getDefault().toLanguageTags();
    }

    static void copy(String text, boolean sensitive, String failed, String copied) {
        UI.post(() -> {
            MainActivity screen = MainActivity.current;
            if (screen == null) return;
            boolean ok = copyText(screen, text, sensitive);
            // Android 13 and later show their own confirmation.
            if (ok && Build.VERSION.SDK_INT >= 33) return;
            try {
                android.widget.Toast.makeText(screen, ok ? copied : failed, android.widget.Toast.LENGTH_SHORT).show();
            } catch (RuntimeException refused) {
                android.util.Log.w("umbra", "clipboard notice unavailable");
            }
        });
    }

    private static boolean copyText(Context screen, String text, boolean sensitive) {
        // The Binder buffer is shared with other transactions. Count UTF-16 units.
        if (text == null || text.length() > 64 * 1024) return false;
        try {
            ClipboardManager clipboard = (ClipboardManager) screen.getSystemService(Context.CLIPBOARD_SERVICE);
            if (clipboard == null) return false;
            ClipData clip = ClipData.newPlainText("Umbra", text);
            if (sensitive) {
                android.os.PersistableBundle extras = new android.os.PersistableBundle();
                extras.putBoolean(android.content.ClipDescription.EXTRA_IS_SENSITIVE, true);
                clip.getDescription().setExtras(extras);
            }
            clipboard.setPrimaryClip(clip);
            return true;
        } catch (RuntimeException refused) {
            return false;
        }
    }

    static String paste() {
        MainActivity screen = MainActivity.current;
        if (screen == null) return null;
        try {
            ClipboardManager clipboard = (ClipboardManager) screen.getSystemService(Context.CLIPBOARD_SERVICE);
            ClipData clip = clipboard == null ? null : clipboard.getPrimaryClip();
            if (clip == null || clip.getItemCount() == 0) return null;
            CharSequence text = clip.getItemAt(0).coerceToText(screen);
            return text == null ? null : text.toString();
        } catch (RuntimeException refused) {
            return null;
        }
    }

    static void share(String text) {
        start(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null));
    }

    static void openUrl(String url) {
        Uri link = Uri.parse(url);
        if (!"https".equals(link.getScheme()) && !"http".equals(link.getScheme())) return;
        start(new Intent(Intent.ACTION_VIEW, link).addCategory(Intent.CATEGORY_BROWSABLE));
    }

    private static void start(Intent intent) {
        UI.post(() -> {
            if (MainActivity.current == null) return;
            try {
                MainActivity.current.startActivity(intent);
            } catch (ActivityNotFoundException | SecurityException e) {
                android.util.Log.w("umbra", "nothing opens this: " + e);
            }
        });
    }

    // ---- Android's document picker

    static void documents(long turn, String kind, boolean many, String source, String name, String warning, String retry) {
        if (!UI.post(() -> Documents.open(turn, kind, many, source, name, warning, retry))) {
            nativeDocuments(turn, 2, "");
        }
    }

    static void cancelDocuments(long turn) {
        UI.post(() -> Documents.cancel(turn));
    }

    static native void nativeDocuments(long turn, int status, String text);

    static native void nativeBrowserFailed(long turn);
    static native void nativeProxyChanged();
    static byte[] systemProxy(byte[] origin) { return ProxySettings.select(origin); }

    static native void nativeRoutes();
    static native void nativeSpeakerVolume(long turn, int percent);
    static void speakerLevel(long turn, int percent) { UI.post(() -> Routes.speakerLevel(turn, percent)); }
    static String route() { return Routes.route(); }
    static void routes(int action) { Routes.run(action); }
    static void multicast(boolean on) { Routes.multicast(on); }

    static String downloadVolumes() {
        return DownloadFolder.volumes();
    }

    // ---- Signing in

    static void spotifyBrowser(long turn, String page) {
        UI.post(() -> BrowserService.request(turn, page));
    }

    static void signIn(String title, String start, String home, String cookiesOf, String cookie) {
        UI.post(() -> {
            if (!ready) return;
            MainActivity screen = MainActivity.current;
            if (screen == null || screen.isFinishing()) {
                nativeSignedIn(LoginActivity.CLOSED, null);
                return;
            }
            try {
                screen.startActivity(new Intent(screen, LoginActivity.class).putExtra("title", title)
                    .putExtra("start", start).putExtra("home", home).putExtra("cookiesOf", cookiesOf).putExtra("cookie", cookie));
            } catch (RuntimeException unavailable) {
                nativeSignedIn(LoginActivity.FAILED, screen.getString(R.string.login_unavailable));
            }
        });
    }

    /** What the sign-in page left: the app's own copy, sealed, is the only one kept. */
    static void signOut() {
        UI.post(() -> LoginActivity.clear(null));
    }

    // ---- Secrets, sealed with a key that is made in Android's Keystore and never leaves it

    private static final int NONCE = 12;

    static byte[] seal(byte[] plain) throws GeneralSecurityException, IOException {
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.ENCRYPT_MODE, key());
        byte[] sealed = cipher.doFinal(plain);
        return ByteBuffer.allocate(NONCE + sealed.length).put(cipher.getIV()).put(sealed).array();
    }

    static byte[] unseal(byte[] sealed) throws GeneralSecurityException, IOException {
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.DECRYPT_MODE, key(), new GCMParameterSpec(128, sealed, 0, NONCE));
        return cipher.doFinal(sealed, NONCE, sealed.length - NONCE);
    }

    private static synchronized SecretKey key() throws GeneralSecurityException, IOException {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        SecretKey key = (SecretKey) store.getKey("umbra", null);
        if (key != null) return key;
        KeyGenerator maker = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        maker.init(new KeyGenParameterSpec.Builder("umbra", KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).setKeySize(256).build());
        return maker.generateKey();
    }

    // ---- The music

    static void song(String title, String artist, String album, String cover, long length) {
        UI.post(() -> PlaybackService.song(title, artist, album, cover, length));
    }

    /** 0: nothing. 1: paused. 2: playing. */
    static void playback(int state, long at) {
        UI.post(() -> {
            if (ready) PlaybackService.playback(state, at);
            Routes.bindSpeaker();
        });
    }

    /** For the buttons beside the usual ones. `liked` 0: signed out. 1: it isn't. 2: it is. */
    static void marks(int liked, boolean shuffled) {
        UI.post(() -> PlaybackService.marks(liked, shuffled));
    }

    /** How fast songs play, in thousandths. */
    static void tempo(int speed) {
        UI.post(() -> PlaybackService.tempo(speed / 1000f));
    }

    /** The covers of the songs beside this one, so that they're here when it's their turn. */
    static void beside(String before, String after) {
        UI.post(() -> {
            Covers.want(after);
            Covers.want(before);
        });
    }

    /** What's repeated (0: nothing. 1: all songs. 2: this one.), and the song after this one. */
    static void coming(int repeat, String title, String artist) {
        UI.post(() -> PlaybackService.coming(repeat, title, artist));
    }

    /** The song's words with their times (`Words`), for what shows them outside the app; none: empty. */
    static void lines(String all) {
        UI.post(() -> PlaybackService.lines(all));
    }

    /** Whether songs are being downloaded, which goes on with the screen off. */
    static void transferStatus(String title) {
        DownloadService.transfer(title);
    }

    static void working(boolean on) {
        DownloadService.request(on);
    }

    // ---- Widgets, and Umbra's lock screen

    /** How they look and what the shadow does (`Looks`). */
    static void looks(String all) {
        UI.post(() -> {
            Context context = Widget.context();
            if (context == null) return;
            Looks.set(context, all);
            if (Looks.get(context).style[WidgetArt.LOCK] == null) LockActivity.close();
            Widget.update(context);
            PlaybackService.surfaces();
            if (PlaybackService.running != null) PlaybackService.running.show();
        });
    }

    /** `p`: widgets can be put on the home screen from here. `l`: the lock screen may be shown. `m`: the maker has a page of its own for that. `s`: Umbra's lock screen has been seen. `n`: a widget that was asked for hasn't come. `i`: the bar at the camera can be ours. `b`: notifications are allowed, which that takes. Then a space, and a number that is another one with another song or cover. */
    static String rights() {
        Context context = Widget.context();
        if (context == null) return "";
        return (Widget.pins(context) ? "p" : "") + (LockActivity.allowed(context) ? "l" : "") + (LockActivity.makersPage(context) != null ? "m" : "")
            + (Looks.lockWorked(context) ? "s" : "") + (Widget.refused(context) ? "n" : "") + (Island.can(context) ? "i" : "") + (Island.allowed(context) ? "b" : "")
            + " " + java.util.Objects.hash(PlaybackService.title, System.identityHashCode(PlaybackService.look));
    }

    static void pin(int type) {
        UI.post(() -> {
            if (MainActivity.visible && MainActivity.current != null) Widget.pin(MainActivity.current, type);
        });
    }

    /** To Android's switch for the lock screen, or the maker's page. */
    static void askLock(boolean makers) {
        UI.post(() -> {
            if (MainActivity.current != null) LockActivity.ask(MainActivity.current, makers);
        });
    }

    /** Android asks whether notifications may be shown; once it was refused, its settings do. */
    static void askNotes() {
        UI.post(() -> {
            MainActivity screen = MainActivity.current;
            if (screen == null) return;
            if (Island.blocked(screen)) start(new Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS)
                .putExtra(Settings.EXTRA_APP_PACKAGE, screen.getPackageName()).putExtra(Settings.EXTRA_CHANNEL_ID, Island.CHANNEL));
            else if (Build.VERSION.SDK_INT >= 33 && !askedNotes) screen.requestPermissions(new String[] {"android.permission.POST_NOTIFICATIONS"}, 1);
            else start(new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, screen.getPackageName()));
            askedNotes = true;
        });
    }

    private static boolean askedNotes;

    /** A picture of a widget (`Widget.preview`); empty when there can't be one. */
    static byte[] picture(byte[] ask) {
        Context context = Widget.context();
        return context == null ? new byte[0] : Widget.preview(context, ask);
    }

    // ---- To Rust (src/platform/android/bridge.rs)

    static native void nativeInsets(int left, int top, int right, int bottom, int keyboard, int backEdge, float density);
    static native void nativeConfig(float fontScale, boolean noAnimations);
    static native void nativePower(boolean saver, boolean hot);
    static native void nativeNetwork(boolean online, boolean metered);

    static String previewFocus() { return PreviewFocus.acquire(); }
    static void endPreviewFocus(boolean playing) { UI.post(() -> PreviewFocus.release(playing)); }
    static native void nativeVisible(boolean on);
    /** 0: a back gesture starts. 1: how far it is. 2: let go of. 3: done. */
    static native void nativeBack(int phase, float progress);
    static native void nativeType(int what, String text, int before, int after);
    static native void nativeAccess(int what, int id, float value);
    static native void nativeMedia(int what, long ms);
    /** Where the song is, in ms, as it's heard; under 0 while it loads. From any thread. */
    static native long nativePosition();
    static native void nativeWords(boolean wanted);
    static native void nativeSignedIn(int how, String text);
    /** A link another app shared with this one. */
    static native void nativeLink(String link);
    static native void nativeQuit();
}
