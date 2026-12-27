package music.umbra.app;

import android.app.NativeActivity;
import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Insets;
import android.os.Build;
import android.os.Bundle;
import android.provider.Settings;
import android.view.HapticFeedbackConstants;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.window.BackEvent;
import android.window.OnBackAnimationCallback;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * The app's one screen. NativeActivity runs the Rust library, which draws everything; this adds
 * what it lacks: the edges under Android's bars, Back as a gesture, and a view the keyboard
 * types into.
 */
public class MainActivity extends NativeActivity {
    /** From a widget, when the app wasn't running: the last song plays on. */
    private static final String RESUME = "music.umbra.app.RESUME";

    static Intent resume(Context context) {
        return new Intent(RESUME).setClassName(context, "music.umbra.app.ResumeActivity").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
    }

    static volatile MainActivity current;
    static volatile boolean visible;
    TextInput input;
    Access access;
    private Object back;
    private PowerWatch power;
    private CoverNetwork network;

    @Override
    protected void onCreate(Bundle saved) {
        // Load before NativeActivity opens it by itself, which Java's native methods don't see.
        Bridge.start();
        current = this;
        config();
        super.onCreate(saved);
        Window window = getWindow();
        Routes.volumeStream(this);
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_HIDDEN | WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        // Drawn to the screen's edges, behind the bars and beside the camera.
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams at = window.getAttributes();
            at.layoutInDisplayCutoutMode = Build.VERSION.SDK_INT >= 30
                ? WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                : WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            window.setAttributes(at);
        }
        if (Build.VERSION.SDK_INT >= 29) window.setNavigationBarContrastEnforced(false);
        if (Build.VERSION.SDK_INT >= 30) window.setDecorFitsSystemWindows(false);

        Rate.swift(this, Bridge.swift);

        Access over = access = new Access(this);
        input = new TextInput(this);
        over.addView(input, new FrameLayout.LayoutParams(1, 1));
        addContentView(over, new ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        View decor = window.getDecorView();
        decor.setOnApplyWindowInsetsListener((view, insets) -> {
            if (!sliding) insets(insets);
            return view.onApplyWindowInsets(insets);
        });
        if (Build.VERSION.SDK_INT >= 30) decor.setWindowInsetsAnimationCallback(new Sliding(this));
        bars();
        takeBack();
        keepScreenOn();
        // Not again when Android only makes the screen anew, or opens it from the recent apps.
        if (saved == null) link(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        link(intent);
    }

    /** What another app shared: often a few words with the link among them. */
    private void link(Intent intent) {
        if (!Bridge.ready || (intent.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return;
        if (RESUME.equals(intent.getAction()) && resume(this).getComponent().equals(intent.getComponent())) Bridge.media(PlaybackService.RESUME, 0);
        if (Intent.ACTION_VIEW.equals(intent.getAction())) {
            android.net.Uri uri = intent.getData();
            if (uri != null && "https".equals(uri.getScheme()) && "aerimusic.app".equals(uri.getEncodedAuthority())
                    && "/jam/".equals(uri.getEncodedPath())) {
                String code = uri.getQueryParameter("c");
                if (code != null && code.matches("[A-Za-z0-9]{6}")) Bridge.nativeLink("https://aerimusic.app/jam/?c=" + code);
            }
            return;
        }
        if (!Intent.ACTION_SEND.equals(intent.getAction())) return;
        CharSequence text;
        try {
            text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT);
        } catch (RuntimeException unreadable) {
            // Something of the other app's own is in there.
            return;
        }
        if (text == null) return;
        Matcher link = Pattern.compile("https://\\S+").matcher(text);
        Bridge.nativeLink(link.find() ? link.group() : "");
    }

    private boolean sliding;

    /** The keyboard on its way in or out: what stands on it moves with it. */
    private static final class Sliding extends WindowInsetsAnimation.Callback {
        private final MainActivity screen;

        Sliding(MainActivity screen) {
            super(DISPATCH_MODE_CONTINUE_ON_SUBTREE);
            this.screen = screen;
        }

        /** Before Android says where it ends: until then only the steps on the way count. */
        @Override
        public void onPrepare(WindowInsetsAnimation slide) {
            screen.sliding = true;
        }

        @Override
        public WindowInsets onProgress(WindowInsets insets, List<WindowInsetsAnimation> running) {
            screen.insets(insets);
            return insets;
        }

        @Override
        public void onEnd(WindowInsetsAnimation slide) {
            screen.sliding = false;
            WindowInsets now = screen.getWindow().getDecorView().getRootWindowInsets();
            if (now != null) screen.insets(now);
        }
    }

    private void insets(WindowInsets insets) {
        float density = getResources().getDisplayMetrics().density;
        if (Build.VERSION.SDK_INT >= 30) {
            Insets bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            Insets edges = insets.getInsets(WindowInsets.Type.systemGestures());
            Bridge.nativeInsets(bars.left, bars.top, bars.right, bars.bottom,
                insets.getInsets(WindowInsets.Type.ime()).bottom, Math.max(edges.left, edges.right), density);
            return;
        }
        // Before Android 11 the keyboard is part of the bottom; the stable one is the bar alone.
        int bottom = insets.getSystemWindowInsetBottom();
        int bar = Math.min(bottom, insets.getStableInsetBottom());
        int edge = Build.VERSION.SDK_INT >= 29 ? Math.max(insets.getSystemGestureInsets().left, insets.getSystemGestureInsets().right) : 0;
        Bridge.nativeInsets(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(), insets.getSystemWindowInsetRight(),
            bar, bottom > bar ? bottom : 0, edge, density);
    }

    // The animation scale can change while the player stays visible in split screen.
    private final android.database.ContentObserver motion = new android.database.ContentObserver(Bridge.UI) {
        @Override public void onChange(boolean selfChange) {
            if (visible && current == MainActivity.this) config();
        }
    };

    private void config() {
        boolean still = Settings.Global.getFloat(getContentResolver(), Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f;
        Bridge.nativeConfig(getResources().getConfiguration().fontScale, still);
    }

    void bars() {
        View decor = getWindow().getDecorView();
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController bars = decor.getWindowInsetsController();
            if (bars == null) return;
            int dark = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            bars.setSystemBarsAppearance(Bridge.darkIcons ? dark : 0, dark);
            bars.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            if (Bridge.barsHidden) bars.hide(WindowInsets.Type.systemBars());
            else bars.show(WindowInsets.Type.systemBars());
            return;
        }
        int flags = View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION;
        if (Bridge.darkIcons) flags |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
        if (Bridge.barsHidden) flags |= View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
        decor.setSystemUiVisibility(flags);
    }

    void keepScreenOn() {
        if (Bridge.screenOn) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    }

    /** Android's own constant, or the nearest one an older phone has. */
    void haptic(int kind) {
        int sdk = Build.VERSION.SDK_INT;
        if (sdk < 34) {
            if (kind == 21 || kind == 22) kind = HapticFeedbackConstants.VIRTUAL_KEY;
            if (kind == 23 || kind == 24 || kind == 26) kind = HapticFeedbackConstants.CLOCK_TICK;
            if (kind == 25) kind = HapticFeedbackConstants.LONG_PRESS;
        }
        if (sdk < 30) {
            if (kind == 16) kind = HapticFeedbackConstants.VIRTUAL_KEY;
            if (kind == 13 || kind == 17) return;
        }
        getWindow().getDecorView().performHapticFeedback(kind);
    }

    // ---- Back. Taken only while it does something in the app: otherwise Android's own, home.

    void takeBack() {
        // Before Android 13 it is a key (below).
        if (Build.VERSION.SDK_INT < 33 || Bridge.takesBack == (back != null)) return;
        if (back != null) {
            getOnBackInvokedDispatcher().unregisterOnBackInvokedCallback((OnBackInvokedCallback) back);
            back = null;
            return;
        }
        OnBackInvokedCallback taken = Build.VERSION.SDK_INT >= 34 ? new Gesture() : () -> Bridge.nativeBack(3, 1f);
        getOnBackInvokedDispatcher().registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, taken);
        back = taken;
    }

    private static final class Gesture implements OnBackAnimationCallback {
        @Override
        public void onBackStarted(BackEvent at) {
            Bridge.nativeBack(0, 0f);
        }

        @Override
        public void onBackProgressed(BackEvent at) {
            Bridge.nativeBack(1, at.getProgress());
        }

        @Override
        public void onBackCancelled() {
            Bridge.nativeBack(2, 0f);
        }

        @Override
        public void onBackInvoked() {
            Bridge.nativeBack(3, 1f);
        }
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        if (Routes.volumeKey(event)) return true;
        if (event.getKeyCode() != KeyEvent.KEYCODE_BACK) return super.dispatchKeyEvent(event);
        if (event.getAction() == KeyEvent.ACTION_UP && !event.isCanceled()) {
            if (Bridge.takesBack) Bridge.nativeBack(3, 1f);
            else moveTaskToBack(true);
        }
        return true;
    }

    // ---- Its life

    @Override
    public void onRequestPermissionsResult(int code, String[] permissions, int[] grants) {
        super.onRequestPermissionsResult(code, permissions, grants);
        Capture.permissions(this, code, grants);
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        if (Documents.result(this, code, result, data)) return;
        super.onActivityResult(code, result, data);
        Capture.consent(this, code, result, data);
    }

    @Override
    protected void onResume() {
        super.onResume();
        Capture.resume(this);
        if (PlaybackService.running != null && Looks.get(this).style[WidgetArt.BAR] != null) {
            PlaybackService.running.show();
        }
    }

    @Override
    protected void onPause() {
        Capture.pause(this);
        super.onPause();
    }

    @Override
    public void onConfigurationChanged(Configuration config) {
        super.onConfigurationChanged(config);
        config();
        getWindow().getDecorView().requestApplyInsets();
    }

    @Override
    protected void onStart() {
        super.onStart();
        getContentResolver().registerContentObserver(Settings.Global.getUriFor(Settings.Global.ANIMATOR_DURATION_SCALE), false, motion);
        config();
        visible = true;
        DownloadService.foreground();
        PreviewFocus.watch(this);
        network = new CoverNetwork(this);
        power = new PowerWatch(this);
        // Known before the first song, whose notification would else bring up the phone's own bar.
        if (Looks.get(this).style[WidgetArt.BAR] != null) Island.can(this);
        PlaybackService.surfaces();
        Bridge.nativeDocuments(0, Documents.available(this) ? 0 : 2, "");
        Bridge.nativeVisible(true);
        Rate.watch(this, true);
    }

    @Override
    protected void onStop() {
        getContentResolver().unregisterContentObserver(motion);
        // Started over in its task, the next one is on the screen before this one leaves it.
        boolean last = current == this;
        if (last) {
            Routes.stop();
            visible = false;
        }
        PreviewFocus.unwatch(this);
        network.stop();
        network = null;
        power.stop();
        power = null;
        if (last) {
            Rate.watch(this, false);
            Bridge.nativeVisible(false);
            // Where they stand is about to be seen.
            Widget.update(this);
            PlaybackService.surfaces();
        }
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        Documents.lost(this);
        Capture.gone(this);
        super.onDestroy();
        if (current != this) return;
        boolean ends = isFinishing() && !PlaybackService.stays();
        if (ends) Widget.asleep(this);
        current = null;
        // Music plays on without a screen, and the next one takes the running app over; so it
        // does when Android only wanted the memory. Otherwise there is nothing to stay for.
        if (ends) Bridge.quit();
    }
}
