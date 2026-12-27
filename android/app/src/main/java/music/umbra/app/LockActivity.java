package music.umbra.app;

import android.app.Activity;
import android.app.KeyguardManager;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.RectF;
import android.media.AudioManager;
import android.os.Build;
import android.os.Bundle;
import android.os.PowerManager;
import android.os.SystemClock;
import android.provider.Settings;
import android.text.format.DateFormat;
import android.text.format.DateUtils;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeProvider;
import java.util.Date;

/**
 * Umbra's own player over the lock screen, while music plays and if the listener chose one. It
 * unlocks nothing: a swipe up, or Back, leaves the phone's own lock screen. Android only lets an
 * app open it from out of sight with "Display over other apps".
 */
public class LockActivity extends Activity {
    private static LockActivity current;
    private static boolean opening;
    private Player player;

    static boolean allowed(Context context) {
        return Settings.canDrawOverlays(context);
    }

    /** Xiaomi's phones have two switches more, "Show on Lock screen" and the one for windows from out of sight. */
    static Intent makersPage(Context context) {
        Intent page = new Intent("miui.intent.action.APP_PERM_EDITOR").putExtra("extra_pkgname", context.getPackageName());
        return page.resolveActivity(context.getPackageManager()) != null ? page : null;
    }

    static void ask(Activity from, boolean makers) {
        Intent page = makers ? makersPage(from) : new Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, android.net.Uri.parse("package:" + from.getPackageName()));
        try {
            if (page != null) from.startActivity(page);
        } catch (RuntimeException e) {
            android.util.Log.w("umbra", "no such settings: " + e);
        }
    }

    private static boolean available(Context context) {
        return PlaybackService.running != null && Bridge.ready && !PlaybackService.title.isEmpty()
            && Looks.get(context).style[WidgetArt.LOCK] != null && allowed(context)
            && context.getSystemService(AudioManager.class).getMode() == AudioManager.MODE_NORMAL;
    }

    /** The screen has gone dark: it's there when it lights up again. */
    static void open(Context context) {
        if (current != null || !available(context) || context.getSystemService(PowerManager.class).isInteractive()) return;
        opening = true;
        try {
            context.startActivity(new Intent(context, LockActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_NO_ANIMATION));
        } catch (RuntimeException e) {
            opening = false;
            android.util.Log.w("umbra", "no lock screen: " + e);
        }
    }

    static void close() {
        opening = false;
        if (current != null) current.finish();
    }

    static void dark() {
        if (current != null) current.player.rest();
    }

    static void update() {
        if (current != null) current.player.stale();
    }

    static void pressed(int kind, String how, int time) {
        if (current != null) current.player.shadow(kind, how, time);
    }

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        // An unlock, a call or the end of playback may have overtaken the launch.
        if (!opening || !PlaybackService.playing() || !available(this) || getSystemService(PowerManager.class).isInteractive()) {
            opening = false;
            finish();
            return;
        }
        opening = false;
        current = this;
        if (Build.VERSION.SDK_INT >= 27) setShowWhenLocked(true);
        else getWindow().addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED);
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams at = getWindow().getAttributes();
            at.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            getWindow().setAttributes(at);
        }
        if (Build.VERSION.SDK_INT >= 30) getWindow().setDecorFitsSystemWindows(false);
        else getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        player = new Player(this);
        setContentView(player);
    }

    private boolean mayStay() {
        return available(this) && (!getSystemService(PowerManager.class).isInteractive() || getSystemService(KeyguardManager.class).isKeyguardLocked());
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (isFinishing() || !mayStay()) {
            finish();
            return;
        }
        player.active = true;
        player.stale();
        if (getSystemService(KeyguardManager.class).isKeyguardLocked()) Looks.lockWorks(this);
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (!isFinishing() && getSystemService(PowerManager.class).isInteractive() && (!focused || !mayStay())) finish();
    }

    @Override
    protected void onPause() {
        player.active = false;
        player.rest();
        if (getSystemService(PowerManager.class).isInteractive()) finish();
        super.onPause();
    }

    /** Out of sight: its pictures are as large as the screen. */
    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (level < TRIM_MEMORY_UI_HIDDEN || player == null || player.active) return;
        player.forget();
        Widget.forgetPoses();
    }

    @Override
    protected void onDestroy() {
        if (current == this) current = null;
        super.onDestroy();
    }

    static void clock(Context context, WidgetArt.Song song) {
        long now = System.currentTimeMillis();
        song.clock = DateFormat.getTimeFormat(context).format(new Date(now)).replaceAll("\\s?[AaPp]\\.?[Mm]\\.?$", "");
        song.date = DateUtils.formatDateTime(context, now, DateUtils.FORMAT_SHOW_WEEKDAY | DateUtils.FORMAT_SHOW_DATE | DateUtils.FORMAT_NO_YEAR);
    }

    /**
     * Two pictures, what's behind him and what's before him, drawn again only when something in
     * them changes. What goes on with the song, its words and its line, is drawn over them each time.
     */
    private static final class Player extends View {
        /** So long a new line takes to come up into its place, in ms. */
        private static final float RISE = 280;
        /** The line goes on in steps of this while no word is sung. */
        private static final long STEP = 250;
        /** After letting go of the line it stays there until the player has followed, at most this long. */
        private static final long FOLLOW = 700;

        private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
        private float density = getResources().getDisplayMetrics().density;
        private Bitmap back, front, him, previous;
        private long changedAt, playAt;
        private float pauseFrom, pause;
        private boolean swift, animate, active;
        private WidgetArt art;
        private WidgetArt.Song song;
        private boolean stale = true;
        private int kind, time, top, bottom;
        private String how;
        private long since = -1;
        private float down, moved, sought = -1;
        private long letGo = -1;
        /** The button a finger is on, -1 none, and where that is: it may be drawn anew under it. */
        private int press = -1;
        private RectF held;
        private final Controls controls = new Controls();
        /** What the two were drawn for, and the minute the clock shows. */
        private String drawn, over;
        private long minute;
        /** The line that's sung, of which song, and since when it is there. */
        private int line = -1;
        private String of;
        private long came;

        Player(Context context) {
            super(context);
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_YES);
            Widget.letters(context);
        }

        void stale() {
            stale = true;
            if (active && PlaybackService.lit()) invalidate();
        }

        void rest() {
            removeCallbacks(again);
            press = -1;
            moved = 0;
            sought = letGo = -1;
            previous = null;
            since = -1;
            swift(false);
        }

        /** Drawn anew when it's seen again. */
        void forget() {
            back = front = him = previous = null;
            art = null;
            song = null;
            drawn = over = null;
            stale = true;
        }

        @Override
        protected void onConfigurationChanged(android.content.res.Configuration config) {
            super.onConfigurationChanged(config);
            float now = getResources().getDisplayMetrics().density;
            if (now == density) return;
            density = now;
            rest();
            forget();
            requestApplyInsets();
            invalidate();
        }

        private void swift(boolean on) {
            if (swift == on) return;
            swift = on;
            Rate.swift((Activity) getContext(), on);
        }

        void shadow(int newKind, String newHow, int newTime) {
            Widget.prepare(getContext(), newHow, () -> {
                if (!active) return;
                kind = newKind;
                how = newHow;
                time = newTime;
                since = SystemClock.uptimeMillis();
                invalidate();
            });
        }

        private final Runnable again = this::invalidate;

        @Override
        protected void onWindowVisibilityChanged(int visible) {
            super.onWindowVisibilityChanged(visible);
            // Nothing is drawn, and so nothing asked for, while the screen is off.
            removeCallbacks(again);
            if (visible == VISIBLE) stale();
            else rest();
        }

        @Override
        public WindowInsets onApplyWindowInsets(WindowInsets insets) {
            top = insets.getStableInsetTop();
            bottom = insets.getStableInsetBottom();
            stale();
            return super.onApplyWindowInsets(insets);
        }

        private void draw(int w, int h) {
            if (back == null || back.getWidth() != w || back.getHeight() != h) {
                back = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
                front = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
                him = Bitmap.createBitmap(Math.max(1, w / 4), Math.max(1, h / 4), Bitmap.Config.ARGB_8888);
                drawn = over = null;
                song = null;
                previous = null;
            }
            String style = style();
            WidgetArt.Song old = song;
            song = Widget.song(getContext());
            song.inset = top / density;
            PlaybackService.words(song, PlaybackService.now());
            animate = android.animation.ValueAnimator.areAnimatorsEnabled();
            long start = SystemClock.uptimeMillis();
            boolean skip = old != null && (!song.title.equals(old.title) || !song.artist.equals(old.artist));
            if (skip) {
                sought = letGo = -1;
                press = -1;
            }
            if (old == null || !animate) {
                pause = pauseFrom = song.playing ? 1 : 0;
            } else {
                if (old.playing != song.playing) {
                    pauseFrom = pause;
                    playAt = start;
                }
                if (skip || old.look != song.look || (song.line == null) != (old.line == null)) {
                    // Freeze only the outgoing artwork. Words and controls follow the new song now.
                    Canvas frame = new Canvas(back);
                    frame.drawBitmap(front, 0, 0, paint);
                    if (previous != null) fade(frame, start);
                    previous = back;
                    back = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
                    drawn = null;
                    changedAt = start;
                }
            }
            clock(getContext(), song);
            minute = System.currentTimeMillis() / 60_000;
            stale = false;
            // The buttons stay clear of the bar at the bottom.
            float dp = density, width = w / dp, height = (h - bottom) / dp;
            String now = style + song.playing + System.identityHashCode(song.look);
            if (!now.equals(drawn)) {
                back.eraseColor(0);
                WidgetArt.draw(back, WidgetArt.LOCK, style, width, h / dp, dp, song, WidgetArt.BACK);
                drawn = now;
            }
            now += String.join("\n", "", song.title, song.artist, song.album, song.next, song.by, song.clock, song.date)
                + song.liked + song.shuffled + song.repeat + "/" + top + "/" + bottom + "/" + song.length + (song.line == null);
            if (now.equals(over)) return;
            front.eraseColor(0);
            art = WidgetArt.draw(front, WidgetArt.LOCK, style, width, height, dp, song, WidgetArt.FRONT);
            over = now;
            controls.changed();
        }

        private static float ease(long elapsed, float duration) {
            float t = Math.max(0, Math.min(1, elapsed / duration));
            return t * t * (3 - 2 * t);
        }

        private void fade(Canvas canvas, long now) {
            float t = ease(now - changedAt, 260);
            if (t >= 1) {
                previous = null;
                return;
            }
            paint.setAlpha(Math.round(255 * (1 - t)));
            canvas.drawBitmap(previous, 0, 0, paint);
            paint.setAlpha(255);
        }

        /** Where the song is, in ms: under the finger, while one is on its line. */
        private long at() {
            long now = PlaybackService.now(), there = (long) (sought * PlaybackService.length());
            if (letGo >= 0 && (Math.abs(now - there) < 320 || SystemClock.uptimeMillis() - letGo > FOLLOW)) {
                letGo = -1;
                sought = -1;
            }
            return sought >= 0 ? there : now;
        }

        @Override
        protected void onDraw(Canvas canvas) {
            int w = getWidth(), h = getHeight();
            if (!active || w == 0 || h == 0 || !PlaybackService.lit() || getWindowVisibility() != VISIBLE) return;
            if (stale || art == null || back.getWidth() != w || back.getHeight() != h || System.currentTimeMillis() / 60_000 != minute) draw(w, h);
            if (art == null) return;
            long at = at(), now = SystemClock.uptimeMillis();
            song.part = PlaybackService.length() > 0 ? Math.max(0, Math.min(1, at / (float) PlaybackService.length())) : 0;
            int sung = PlaybackService.words(song, at);
            if (sung != line || !song.title.equals(of)) {
                came = animate && song.title.equals(of) && line >= 0 && sought < 0 ? now : 0;
                line = sung;
                of = song.title;
            }
            song.up = Math.min(1, (now - came) / RISE);
            float t = ease(now - playAt, 180);
            song.pause = pause = pauseFrom + ((song.playing ? 1 : 0) - pauseFrom) * t;

            float up = Math.min(0, moved);
            canvas.translate(0, up);
            if (up < 0) canvas.saveLayerAlpha(0, 0, w, h, Math.round(255 * Math.max(0, 1 + up / (h * 0.5f))));
            canvas.drawBitmap(back, 0, 0, paint);
            float u = since < 0 ? 1 : (now - since) / (float) time;
            String style = style();
            if (u < 1) {
                him.eraseColor(0);
                WidgetArt.ghost(him, WidgetArt.LOCK, style, w / density, h / density, density / 4, song, Widget.READY, kind, how, u);
                canvas.drawBitmap(him, null, new RectF(0, 0, w, h), paint);
            } else {
                since = -1;
            }
            canvas.drawBitmap(front, 0, 0, paint);
            if (previous != null) fade(canvas, now);
            canvas.save();
            canvas.scale(density, density);
            new WidgetArt(canvas, WidgetArt.LOCK, style, w / density, (h - bottom) / density, song, WidgetArt.WORDS).paint();
            canvas.restore();
            if (up < 0) canvas.restore();
            next(u < 1 || song.up < 1 || t < 1 || previous != null, at);
        }

        /** The one chosen; the first while it's just being switched off. */
        private String style() {
            String style = Looks.get(getContext()).style[WidgetArt.LOCK];
            return style == null ? WidgetArt.STYLES[WidgetArt.LOCK][0] : style;
        }

        /** When it's drawn again: at once while something moves, else as the song's line goes on, or at the next minute. */
        private void next(boolean moves, long at) {
            removeCallbacks(again);
            if (!active || !PlaybackService.lit() || getWindowVisibility() != VISIBLE) return;
            float speed = sought < 0 ? PlaybackService.speed() : 0;
            long still = speed > 0 && line >= 0 ? PlaybackService.still(at) : Long.MAX_VALUE;
            boolean frame = moves || animate && still == 0;
            swift(frame);
            if (frame) postInvalidateOnAnimation();
            else if (speed > 0) postDelayed(again, still == 0 ? STEP : (long) Math.min(STEP, still / speed) + 1);
            else if (letGo >= 0) postDelayed(again, 80);
            else postDelayed(again, 60_000 - System.currentTimeMillis() % 60_000 + 20);
        }

        private static final int QUEUE = 12, DISMISS = 13;
        private static final int[] BUTTONS = {PlaybackService.PREVIOUS, PlaybackService.TOGGLE, PlaybackService.NEXT, QUEUE, PlaybackService.LIKE, PlaybackService.SHUFFLE, PlaybackService.REPEAT};

        private RectF area(int id) {
            if (art == null) return null;
            switch (id) {
                case PlaybackService.PREVIOUS: return art.previous;
                case PlaybackService.TOGGLE: return art.play;
                case PlaybackService.NEXT: return art.next;
                case QUEUE: return art.queue;
                case PlaybackService.LIKE: return art.like;
                case PlaybackService.SHUFFLE: return art.shuffle;
                case PlaybackService.REPEAT: return art.repeat;
                case PlaybackService.SEEK: return PlaybackService.length() > 0 ? art.seek : null;
                // Touch uses a swipe up anywhere. Give that gesture a target above the controls.
                case DISMISS: return new RectF(0, top / density, getWidth() / density, art.seek.top);
                default: return null;
            }
        }

        private void hold(float x, float y) {
            press = -1;
            held = null;
            for (int id : BUTTONS) {
                RectF at = area(id);
                if (at == null || !at.contains(x, y)) continue;
                press = id;
                held = at;
                break;
            }
        }

        private void activate(int id) {
            if (id == DISMISS) close();
            else PlaybackService.pressed(id == QUEUE ? PlaybackService.NEXT : id);
        }

        private void commitSeek(float part) {
            sought = Math.max(0, Math.min(1, part));
            PlaybackService.sought(sought);
            letGo = SystemClock.uptimeMillis();
            invalidate();
        }

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            if (art == null) return true;
            float x = e.getX() / density, y = e.getY() / density;
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    down = e.getRawY();
                    moved = 0;
                    hold(x, y);
                    if (press < 0 && art.seek != null && y > art.seek.top && y < art.seek.bottom && PlaybackService.length() > 0) seek(x);
                    return true;
                case MotionEvent.ACTION_MOVE:
                    if (sought >= 0 && letGo < 0) seek(x);
                    else if (Math.abs(e.getRawY() - down) > 12 * density) {
                        press = -1;
                        moved = e.getRawY() - down;
                        invalidate();
                    }
                    return true;
                case MotionEvent.ACTION_UP:
                    if (sought >= 0 && letGo < 0) {
                        seek(x);
                        commitSeek(sought);
                    } else if (moved < -90 * density) {
                        activate(DISMISS);
                        return true;
                    } else if (press >= 0 && held.contains(x, y)) {
                        performClick();
                    }
                    break;
                default:
                    // Taken away: whatever it moved goes back.
                    if (letGo < 0) sought = -1;
            }
            press = -1;
            moved = 0;
            invalidate();
            return true;
        }

        @Override
        public boolean performClick() {
            if (press < 0 || area(press) == null) return false;
            super.performClick();
            activate(press);
            return true;
        }

        private void seek(float x) {
            letGo = -1;
            sought = Math.max(0, Math.min(1, (x - art.seek.left) / art.seek.width()));
            invalidate();
        }

        @Override public AccessibilityNodeProvider getAccessibilityNodeProvider() { return controls; }

        @Override public boolean dispatchHoverEvent(MotionEvent event) {
            return controls.explore(event) || super.dispatchHoverEvent(event);
        }

        /** The canvas has no child views. TalkBack uses the same targets, in reading order. */
        private final class Controls extends AccessibilityNodeProvider {
            private final AccessibilityManager manager = getContext().getSystemService(AccessibilityManager.class);
            private int focus = -1, hover = -1;

            private boolean visible() {
                return active && current != null && !current.isFinishing() && art != null
                    && isShown() && getWindowVisibility() == VISIBLE && PlaybackService.lit();
            }

            void changed() {
                if (!manager.isEnabled()) return;
                if (area(focus) == null) focus = -1;
                if (area(hover) == null) hover = -1;
                AccessibilityEvent event = AccessibilityEvent.obtain(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED);
                event.setContentChangeTypes(AccessibilityEvent.CONTENT_CHANGE_TYPE_SUBTREE);
                sendAccessibilityEventUnchecked(event);
            }

            private String label(int id) {
                Context context = getContext();
                switch (id) {
                    case DISMISS: return context.getString(R.string.lock_dismiss, song.title, song.artist);
                    case PlaybackService.SEEK: return context.getString(R.string.lock_seek);
                    case PlaybackService.PREVIOUS: return context.getString(R.string.previous);
                    case PlaybackService.TOGGLE: return context.getString(song.playing ? R.string.pause : R.string.play);
                    case PlaybackService.NEXT: return context.getString(R.string.next);
                    case QUEUE: return context.getString(R.string.lock_next, song.next, song.by);
                    case PlaybackService.LIKE: return context.getString(song.liked == 2 ? R.string.unlike : R.string.like);
                    case PlaybackService.SHUFFLE: return context.getString(R.string.shuffle);
                    default: return context.getString(song.repeat == 0 ? R.string.lock_repeat_off : song.repeat == 1 ? R.string.lock_repeat_all : R.string.lock_repeat_one);
                }
            }

            private String role(int id) {
                return id == PlaybackService.SEEK ? "android.widget.SeekBar" : "android.widget.Button";
            }

            private float percent() {
                return Math.max(0, Math.min(100, at() * 100f / PlaybackService.length()));
            }

            @Override public AccessibilityNodeInfo createAccessibilityNodeInfo(int id) {
                if (id == HOST_VIEW_ID) {
                    AccessibilityNodeInfo host = AccessibilityNodeInfo.obtain(Player.this);
                    Player.this.onInitializeAccessibilityNodeInfo(host);
                    if (visible()) {
                        host.addChild(Player.this, DISMISS);
                        if (area(PlaybackService.SEEK) != null) host.addChild(Player.this, PlaybackService.SEEK);
                        for (int button : BUTTONS) if (area(button) != null) host.addChild(Player.this, button);
                    }
                    return host;
                }
                RectF rect = area(id);
                if (!visible() || rect == null) return null;
                AccessibilityNodeInfo node = AccessibilityNodeInfo.obtain(Player.this, id);
                node.setParent(Player.this);
                node.setPackageName(getContext().getPackageName());
                node.setClassName(role(id));
                node.setContentDescription(label(id));
                node.setEnabled(true);
                node.setFocusable(true);
                node.setVisibleToUser(true);
                node.setAccessibilityFocused(focus == id);
                node.addAction(focus == id ? AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS : AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS);
                Rect box = new Rect(Math.round(rect.left * density), Math.round(rect.top * density), Math.round(rect.right * density), Math.round(rect.bottom * density));
                node.setBoundsInParent(box);
                int[] location = new int[2];
                getLocationOnScreen(location);
                box.offset(location[0], location[1]);
                node.setBoundsInScreen(box);
                if (id == PlaybackService.SEEK) {
                    node.setRangeInfo(AccessibilityNodeInfo.RangeInfo.obtain(AccessibilityNodeInfo.RangeInfo.RANGE_TYPE_PERCENT, 0, 100, percent()));
                    node.setScrollable(true);
                    node.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SET_PROGRESS);
                    node.addAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD);
                    node.addAction(AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD);
                } else {
                    node.setClickable(true);
                    node.addAction(AccessibilityNodeInfo.ACTION_CLICK);
                    if (id == DISMISS) {
                        node.setDismissable(true);
                        node.addAction(AccessibilityNodeInfo.ACTION_DISMISS);
                    } else if (id == PlaybackService.SHUFFLE || id == PlaybackService.LIKE) {
                        node.setCheckable(true);
                        node.setChecked(id == PlaybackService.SHUFFLE ? song.shuffled : song.liked == 2);
                    }
                }
                return node;
            }

            @Override public AccessibilityNodeInfo findFocus(int type) {
                return type == AccessibilityNodeInfo.FOCUS_ACCESSIBILITY && focus >= 0 ? createAccessibilityNodeInfo(focus) : null;
            }

            private void send(int id, int type) {
                if (id < 0 || getParent() == null || !manager.isEnabled()) return;
                AccessibilityEvent event = AccessibilityEvent.obtain(type);
                event.setPackageName(getContext().getPackageName());
                event.setClassName(role(id));
                event.setContentDescription(label(id));
                event.setEnabled(true);
                event.setSource(Player.this, id);
                getParent().requestSendAccessibilityEvent(Player.this, event);
            }

            @Override public boolean performAction(int id, int action, Bundle args) {
                if (id == HOST_VIEW_ID) return performAccessibilityAction(action, args);
                if (!visible() || area(id) == null) return false;
                if (action == AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS && focus != id) {
                    int old = focus;
                    focus = id;
                    send(old, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
                    send(id, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED);
                } else if (action == AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS && focus == id) {
                    focus = -1;
                    send(id, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
                } else if (id == PlaybackService.SEEK) {
                    float value;
                    if (action == AccessibilityNodeInfo.ACTION_SCROLL_FORWARD) value = percent() + 5;
                    else if (action == AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD) value = percent() - 5;
                    else if (action == AccessibilityNodeInfo.AccessibilityAction.ACTION_SET_PROGRESS.getId() && args != null)
                        value = args.getFloat(AccessibilityNodeInfo.ACTION_ARGUMENT_PROGRESS_VALUE, Float.NaN);
                    else return false;
                    if (!Float.isFinite(value)) return false;
                    commitSeek(value / 100);
                    send(id, AccessibilityEvent.TYPE_VIEW_SELECTED);
                } else if (action == AccessibilityNodeInfo.ACTION_CLICK || id == DISMISS && action == AccessibilityNodeInfo.ACTION_DISMISS) {
                    activate(id);
                    send(id, AccessibilityEvent.TYPE_VIEW_CLICKED);
                } else return false;
                return true;
            }

            boolean explore(MotionEvent event) {
                if (!manager.isTouchExplorationEnabled() || !visible()) return false;
                int hit = -1;
                if (event.getActionMasked() != MotionEvent.ACTION_HOVER_EXIT) {
                    float x = event.getX() / density, y = event.getY() / density;
                    for (int id : BUTTONS) if (area(id) != null && area(id).contains(x, y)) { hit = id; break; }
                    if (hit < 0 && area(PlaybackService.SEEK) != null && art.seek.contains(x, y)) hit = PlaybackService.SEEK;
                    if (hit < 0 && area(DISMISS).contains(x, y)) hit = DISMISS;
                }
                if (hover != hit) {
                    send(hit, AccessibilityEvent.TYPE_VIEW_HOVER_ENTER);
                    send(hover, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT);
                    hover = hit;
                }
                return true;
            }
        }
    }
}
