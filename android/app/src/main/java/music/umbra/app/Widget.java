package music.umbra.app;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.RectF;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.SystemClock;
import android.util.DisplayMetrics;
import android.view.View;
import android.widget.RemoteViews;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * The widgets on the home screen, and on the lock screen of phones that take them there. Each is
 * a picture (`WidgetArt`) with places to tap over its buttons, which grow and shrink with it: the
 * launcher's word on how large it is only decides what is drawn. They go on showing the last song
 * when Umbra isn't running: the picture opens it and only Play resumes the song.
 */
public abstract class Widget extends AppWidgetProvider {
    public static final class Horizon extends Widget { @Override int type() { return WidgetArt.HORIZON; } }
    public static final class Eclipse extends Widget { @Override int type() { return WidgetArt.ECLIPSE; } }
    /** The square one. Its name stays, or the ones on home screens would be gone. */
    public static final class Cover extends Widget { @Override int type() { return WidgetArt.SQUARE; } }
    public static final class Strip extends Widget { @Override int type() { return WidgetArt.STRIP; } }

    private static final Class<?>[] ALL = {Horizon.class, Eclipse.class, Cover.class, Strip.class};
    /** In dp, where the launcher doesn't say. */
    private static final int[][] USUAL = {{360, 168}, {176, 176}, {176, 176}, {360, 78}};
    /** In how many ms a shadow is gone: res/layout/widget_shadow_1.xml and on. */
    private static final int[] FADES = {420, 630, 900};
    private static final int[] SHADOWS = {R.layout.widget_shadow_1, R.layout.widget_shadow_2, R.layout.widget_shadow_3};
    private static final String PRESSED = "music.umbra.app.WIDGET", KEPT = "widget", PICTURE = "widget.jpg";
    /** Pressed again sooner than this, the shadow stays out of it. */
    private static final long CALM = 700;

    private static Handler painter;

    abstract int type();

    // ---- From the launcher

    @Override
    public void onUpdate(Context context, AppWidgetManager manager, int[] ids) {
        for (int id : ids) {
            SPINNING.remove(id);
            SINGING.remove(id);
        }
        if (!lit(context)) {
            whenLit(context);
        } else if (alive()) {
            dark();
            update(context);
            PlaybackService.keepCover();
        } else {
            Context app = context.getApplicationContext();
            int current = revision;
            later(() -> {
                WidgetArt.Song song = song(app);
                for (int id : ids) paint(app, manager, type(), id, song, false, null, current);
            });
        }
        PlaybackService.surfaces();
    }

    @Override
    public void onAppWidgetOptionsChanged(Context context, AppWidgetManager manager, int id, Bundle options) {
        onUpdate(context, manager, new int[] {id});
    }

    /** What reads and draws with the app gone: away from the main thread, one after another. */
    static final java.util.concurrent.ExecutorService LATER = java.util.concurrent.Executors.newSingleThreadExecutor();

    /** Android may end the process once a broadcast is through: only when this is, too. */
    private void later(Runnable work) {
        PendingResult until = goAsync();
        LATER.execute(() -> {
            try {
                work.run();
            } catch (RuntimeException e) {
                android.util.Log.w("umbra", "widget not drawn: " + e);
            } finally {
                if (until != null) until.finish();
            }
        });
    }

    // A launcher may restore widgets in the dark with no service to hear SCREEN_ON.
    private static boolean listening;
    private static void whenLit(Context context) {
        if (listening || PlaybackService.running != null) return;
        Context app = context.getApplicationContext();
        BroadcastReceiver receiver = new BroadcastReceiver() {
            @Override public void onReceive(Context from, Intent intent) {
                app.unregisterReceiver(this);
                listening = false;
                update(app);
            }
        };
        IntentFilter on = new IntentFilter(Intent.ACTION_SCREEN_ON);
        if (android.os.Build.VERSION.SDK_INT >= 33) app.registerReceiver(receiver, on, Context.RECEIVER_NOT_EXPORTED);
        else app.registerReceiver(receiver, on);
        listening = true;
        if (lit(app)) receiver.onReceive(app, null);
    }

    @Override
    public void onDeleted(Context context, int[] ids) {
        for (int id : ids) {
            SPINNING.remove(id);
            SINGING.remove(id);
        }
        PlaybackService.surfaces();
    }

    static void dark() {
        revision++;
        Bridge.UI.removeCallbacks(BEGIN);
        Bridge.UI.removeCallbacks(END);
        waiting = running = null;
        if (painter != null) painter.removeCallbacksAndMessages(null);
    }

    @Override
    public void onReceive(Context context, Intent intent) {
        if (!PRESSED.equals(intent.getAction())) {
            super.onReceive(context, intent);
            return;
        }
        int what = intent.getIntExtra("what", -1);
        if (alive()) {
            if (what >= 0) PlaybackService.pressed(what);
        } else {
            // Android ended the app. A stale toggle could have been a Pause.
            AppWidgetManager manager = AppWidgetManager.getInstance(context);
            Context app = context.getApplicationContext();
            int current = revision;
            if (manager != null) later(() -> paintAll(app, manager, song(app), false, null, current));
            if (what != PlaybackService.PLAY) return;
            try {
                context.startActivity(MainActivity.resume(context));
            } catch (RuntimeException e) {
                android.util.Log.w("umbra", "not opened from a widget: " + e);
            }
        }
    }

    // ---- From the app, on the main thread

    /** The shadow that is there now, and until when; and the one that waits for the song it belongs to. */
    private static final class Press {
        final int kind, time;
        final String how;
        /** Every widget has been told of it. */
        boolean told;

        Press(int kind, Looks looks) {
            this.kind = kind;
            this.how = looks.how[kind];
            this.time = looks.time(kind);
        }
    }

    private static Press running, waiting;
    private static long last = -CALM;
    private static final Runnable BEGIN = Widget::begin;
    private static final Runnable END = () -> {
        running = null;
        if (context() != null) update(context());
    };

    /** Skip, pause or back was pressed, or play (-1), which has no shadow. The song itself changes on its own, at once. */
    static void pressed(Context context, int kind) {
        long now = SystemClock.uptimeMillis();
        boolean calm = now - last > CALM;
        last = now;
        Looks looks = Looks.get(context);
        Bridge.UI.removeCallbacks(BEGIN);
        waiting = null;
        if (running != null) {
            Bridge.UI.removeCallbacks(END);
            END.run();
        }
        if (!lit(context) || kind < 0 || !calm || !looks.shadow(context, kind)) return;
        waiting = new Press(kind, looks);
        // With the new song, or without one: back at a song's start it stays the same.
        Bridge.UI.postDelayed(BEGIN, kind == WidgetArt.PAUSE ? 0 : 180);
        LockActivity.pressed(kind, waiting.how, waiting.time);
    }

    /** The song that was asked for is here. */
    static void arrived() {
        if (waiting == null) return;
        Bridge.UI.removeCallbacks(BEGIN);
        Bridge.UI.post(BEGIN);
    }

    private static void begin() {
        Context context = context();
        Press press = waiting;
        waiting = null;
        if (press == null || context == null) return;
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        if (manager == null || none(context, manager)) return;
        if (!lit(context) || MainActivity.visible) {
            update(context);
            return;
        }
        running = press;
        update(context);
    }

    /** What plays has changed, or how far it is. */
    static void update(Context context) {
        if (!lit(context)) return;
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        if (manager == null || none(context, manager)) return;
        // In a moment, with the shadow.
        if (waiting != null) return;
        Context app = context.getApplicationContext();
        if (!alive()) {
            int current = ++revision;
            LATER.execute(() -> paintAll(app, manager, song(app), false, null, current));
            return;
        }
        WidgetArt.Song song = song(app);
        // While he goes the rest is told without him: he'd begin anew.
        Press press = running != null && !running.told ? running : null;
        paintSoon(current -> {
            paintAll(app, manager, song, true, press, current);
            if (press == null || current != revision) return;
            press.told = true;
            // Before he is quite gone: a launcher shows what has moved as it was once the movement is over.
            Bridge.UI.post(() -> {
                if (running == press) Bridge.UI.postDelayed(END, Math.round(FADES[fades(press)] * 0.8f));
            });
        });
    }

    private static int fades(Press press) {
        return press.time < 340 ? 0 : press.time < 520 ? 1 : 2;
    }

    static void progress(Context context) {
        if (waiting != null || running != null && !running.told || MainActivity.visible) return;
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        if (manager == null) return;
        Context app = context.getApplicationContext();
        WidgetArt.Song song = song(app);
        int current = revision;
        painter().post(() -> {
            for (int type = 0; type < ALL.length && current == revision && lit(app); type++) {
                if (type == WidgetArt.HORIZON && "verse".equals(Looks.get(app).style[type])) continue;
                for (int id : manager.getAppWidgetIds(new ComponentName(app, ALL[type]))) paint(app, manager, type, id, song, true, null, current);
            }
        });
    }

    private static Runnable singing;
    private static volatile long nextWords;
    private static volatile int revision;

    /** Read again on the painting thread: a cover may have taken a while to draw. */
    static void sing(Context context, Words lyrics, float speed) {
        if (waiting != null) return;
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        if (manager == null) return;
        Context app = context.getApplicationContext();
        WidgetArt.Song song = new WidgetArt.Song();
        song.title = PlaybackService.title;
        song.album = PlaybackService.album;
        if (singing != null) painter().removeCallbacks(singing);
        int current = revision;
        singing = () -> {
            if (current != revision || SINGING.isEmpty() || !lit(app)) return;
            long now = Bridge.position(), when = SystemClock.uptimeMillis();
            if (now < 0) return;
            PlaybackService.widgetWords(song, lyrics, now, speed);
            for (Map.Entry<Integer, Sung> entry : SINGING.entrySet()) {
                Sung at = entry.getValue();
                boolean comes = !line(song).equals(at.line) || now >= at.until;
                // The launcher goes on by itself until the line is over: only what went another way is told.
                if (!comes && at.rate == speed && Math.abs(now - at.told - (when - at.when) * speed) < 300) continue;
                try {
                    RemoteViews views = views(app, WidgetArt.HORIZON, at.w, at.h, at.song, true, null, STILL, at);
                    tell(app, views, at, song, comes);
                    if (current != revision || at != SINGING.get(entry.getKey())) continue;
                    nextWords = when + 110;
                    manager.updateAppWidget(entry.getKey(), views);
                } catch (RuntimeException e) {
                    android.util.Log.w("umbra", "words not drawn: " + e);
                }
            }
        };
        painter().postAtTime(singing, Math.max(SystemClock.uptimeMillis(), nextWords));
    }

    private static String line(WidgetArt.Song song) {
        return song.line + "\n" + song.after;
    }

    /** In so many pictures a line is told, at most: Xiaomi's launcher remembers eight. */
    static final int MOST = 5;
    /** So many ms after a line begins to glide in it's as good as in its place, and more of it may light up. */
    private static final int GLIDES = 150;
    /** How far apart beats are, in ms: res/layout/widget_beat_1.xml and on. */
    private static final int[] BEATS = {60, 100, 160, 250, 400, 650, 1000, 1700};
    private static final int[] BEAT = {R.layout.widget_beat_1, R.layout.widget_beat_2, R.layout.widget_beat_3, R.layout.widget_beat_4, R.layout.widget_beat_5, R.layout.widget_beat_6, R.layout.widget_beat_7, R.layout.widget_beat_8};

    /**
     * The whole line at once, with when each of its words lights up: the launcher does that by
     * itself, one beat after the other, most of them empty. A widget that is told something with
     * every word blinks, since a launcher may load all of its pictures again each time.
     */
    private static void tell(Context context, RemoteViews views, Sung at, WidgetArt.Song song, boolean comes) {
        boolean there = !comes && at.over && at.line.equals(line(song));
        if (there && !at.leaves) {
            // The line stands still until the picture with it in it is there: a launcher may take a
            // tenth of a second. What it has had already it shows at once.
            views.removeAllViews(R.id.line);
            RemoteViews stands = new RemoteViews(context.getPackageName(), R.layout.widget_line_stands);
            if (at.first != null) stands.setImageViewBitmap(R.id.first, at.first);
            float gone = (song.when - at.when) * at.rate;
            for (int k = 0; k < at.lit.size() && at.starts[k] + 110 < gone; k++) {
                RemoteViews piece = new RemoteViews(context.getPackageName(), R.layout.widget_piece);
                piece.setImageViewBitmap(R.id.piece, at.lit.get(k));
                stands.addView(R.id.over, piece);
            }
            views.addView(R.id.line, stands);
            views.setImageViewBitmap(R.id.art, whole(at, song));
            at.leaves = true;
            at.told = song.at;
            at.when = song.when;
            at.rate = song.rate;
            at.until = Long.MAX_VALUE;
            painter().postDelayed(() -> leave(context, at), 300);
            return;
        }
        at.leaves = false;
        float[][] plan = song.rate > 0 ? song.plan : null;
        // The page of a long line is the one these letters are on.
        if (plan != null) song.sung = plan[1][0] + 0.0001f;
        int n = 0;
        WidgetArt.Pieces pieces = null;
        if (plan != null && plan[0].length > 1) {
            pieces = WidgetArt.pieces(at.words, WidgetArt.HORIZON, "verse", at.w, at.h, density(context, at.words.width(), at.words.height(), 2), song, plan[1]);
            n = pieces.pictures.size();
            if (android.os.Build.VERSION.SDK_INT >= 31) pieces.pictures.replaceAll(Bitmap::asShared);
        }
        views.removeAllViews(R.id.line);
        RemoteViews line = comes ? new RemoteViews(context.getPackageName(), R.layout.widget_line_comes) : null;
        at.first = comes ? words(context, at, song) : null;
        if (comes) {
            line.setImageViewBitmap(R.id.first, at.first);
            views.addView(R.id.line, line);
        }
        views.setImageViewBitmap(R.id.art, comes ? at.picture : whole(at, song));
        if (n > 0) {
            float last = plan[0][n] / song.rate;
            int b = 0, beat = 0;
            while (b + 1 < BEATS.length && (last / BEATS[b] > 40 || Words.NOTE.equals(song.line) && n > 1 && BEATS[b + 1] <= last / (n - 1) * 1.05f)) b++;
            RemoteViews beats = new RemoteViews(context.getPackageName(), BEAT[b]);
            for (int k = 0; k < n; k++) {
                for (int until = Math.round(Math.max(comes ? GLIDES : 0, plan[0][k + 1] / song.rate) / BEATS[b]); beat < until; beat++) beats.addView(R.id.beats, new RemoteViews(context.getPackageName(), R.layout.widget_rest));
                RemoteViews piece = new RemoteViews(context.getPackageName(), R.layout.widget_piece);
                piece.setImageViewBitmap(R.id.piece, pieces.pictures.get(k));
                beats.addView(R.id.beats, piece);
                beat++;
            }
            views.addView(R.id.line, beats);
        }
        at.over = comes || n > 0;
        at.lit = n > 0 ? pieces.pictures : java.util.Collections.emptyList();
        at.starts = plan == null ? null : plan[0].clone();
        at.line = line(song);
        at.told = song.at;
        at.when = song.when;
        at.rate = song.rate;
        at.until = plan != null && n + 1 < plan[0].length ? song.at + (long) plan[0][n + 1] : Long.MAX_VALUE;
    }

    /** Takes away the line that lies over the picture, which has it in it now. */
    private static void leave(Context context, Sung at) {
        for (Map.Entry<Integer, Sung> entry : SINGING.entrySet()) {
            if (entry.getValue() != at || !at.leaves || !lit(context)) continue;
            WidgetArt.Song song = new WidgetArt.Song();
            song.title = PlaybackService.title;
            song.album = PlaybackService.album;
            PlaybackService.widgetWords(song);
            try {
                RemoteViews views = views(context, WidgetArt.HORIZON, at.w, at.h, at.song, true, null, STILL, at);
                tell(context, views, at, song, !line(song).equals(at.line));
                if (at == SINGING.get(entry.getKey())) AppWidgetManager.getInstance(context).updateAppWidget(entry.getKey(), views);
            } catch (RuntimeException e) {
                android.util.Log.w("umbra", "words not drawn: " + e);
            }
        }
    }

    /**
     * The picture with the line in it. One of its own for the words is missing for a frame or two
     * whenever it's another one; the large one stays until the next is there.
     */
    private static Bitmap whole(Sung at, WidgetArt.Song song) {
        Bitmap whole = at.picture.copy(Bitmap.Config.ARGB_8888, true);
        whole.setDensity(at.picture.getDensity());
        WidgetArt.words(whole, new RectF(0, 0, at.w, at.h), WidgetArt.HORIZON, "verse", at.w, at.h, whole.getWidth() / (float) at.w, song);
        return android.os.Build.VERSION.SDK_INT >= 31 ? whole.asShared() : whole;
    }

    private static Bitmap words(Context context, Sung at, WidgetArt.Song song) {
        float density = density(context, at.words.width(), at.words.height(), 2);
        Bitmap words = picture(at.words.width(), at.words.height(), density);
        WidgetArt.words(words, at.words, WidgetArt.HORIZON, "verse", at.w, at.h, density, song);
        // With what is behind its letters, so that it looks the same over a picture that has it in it.
        Bitmap over = picture(at.words.width(), at.words.height(), density);
        android.graphics.Canvas canvas = new android.graphics.Canvas(over);
        canvas.drawBitmap(at.picture, null, new RectF(-at.words.left * density, -at.words.top * density, (at.w - at.words.left) * density, (at.h - at.words.top) * density), new android.graphics.Paint(android.graphics.Paint.FILTER_BITMAP_FLAG));
        android.graphics.Rect all = new android.graphics.Rect(0, 0, over.getWidth(), over.getHeight());
        canvas.drawBitmap(words, null, all, null);
        android.graphics.Paint only = new android.graphics.Paint();
        only.setXfermode(new android.graphics.PorterDuffXfermode(android.graphics.PorterDuff.Mode.DST_IN));
        only.setColorFilter(new android.graphics.ColorMatrixColorFilter(new float[] {1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 24, 0}));
        canvas.drawBitmap(words, null, all, only);
        return android.os.Build.VERSION.SDK_INT >= 31 ? over.asShared() : over;
    }

    /** Of what waits to be painted only the newest counts. */
    private static void paintSoon(java.util.function.IntConsumer paint) {
        int current = ++revision;
        painter().removeCallbacksAndMessages(null);
        painter().post(() -> paint.accept(current));
    }

    private static Handler painter() {
        if (painter == null) {
            HandlerThread thread = new HandlerThread("widgets", android.os.Process.THREAD_PRIORITY_DISPLAY);
            thread.start();
            painter = new Handler(thread.getLooper());
        }
        return painter;
    }

    /** The app is about to end: from now on a tap has to open it. */
    static void asleep(Context context) {
        dark();
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        if (manager == null) return;
        remember(context);
        int of = PlaybackService.covering();
        if (!PlaybackService.title.isEmpty() && kept(context).getInt("pictured", 0) != of) rememberCover(context, PlaybackService.look.cover, of);
        if (none(context, manager) || !lit(context)) return;
        WidgetArt.Song song = song(context);
        song.playing = false;
        SPINNING.clear();
        SINGING.clear();
        paintAll(context, manager, song, false, null, revision);
    }

    /** The song, for when the app isn't there to ask. */
    static void remember(Context context) {
        if (PlaybackService.title.isEmpty()) return;
        kept(context).edit().putString("title", PlaybackService.title).putString("artist", PlaybackService.artist)
            .putString("album", PlaybackService.album).putInt("cover", PlaybackService.covering()).putFloat("part", PlaybackService.part()).apply();
    }

    /** Its cover too, and whose it is (`PlaybackService.covering`). Not on the main thread. */
    static synchronized void rememberCover(Context context, Bitmap cover, int of) {
        File file = new File(context.getFilesDir(), PICTURE), part = new File(context.getFilesDir(), PICTURE + ".part");
        // Ended halfway, it's nobody's.
        kept(context).edit().remove("pictured").commit();
        if (cover == null) {
            file.delete();
            return;
        }
        try (FileOutputStream out = new FileOutputStream(part)) {
            cover.compress(Bitmap.CompressFormat.JPEG, 88, out);
        } catch (IOException e) {
            android.util.Log.w("umbra", "widget cover not kept: " + e);
            return;
        }
        if (part.renameTo(file)) kept(context).edit().putInt("pictured", of).apply();
    }

    /** Whether one of them shows the words as they're sung: they have to be drawn with each. */
    static boolean sings(Context context) {
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        return manager != null && "verse".equals(Looks.get(context).style[WidgetArt.HORIZON])
            && manager.getAppWidgetIds(new ComponentName(context, Horizon.class)).length > 0;
    }

    /** Android's own question whether to put one on the home screen. */
    static void pin(Context context, int type) {
        asked = null;
        if (!MainActivity.visible || type < 0 || type >= ALL.length) return;
        try {
            AppWidgetManager manager = AppWidgetManager.getInstance(context);
            if (manager == null || !manager.isRequestPinAppWidgetSupported()) return;
            ComponentName widget = new ComponentName(context, ALL[type]);
            int had = manager.getAppWidgetIds(widget).length;
            if (manager.requestPinAppWidget(widget, null, null)) asked = new Pin(widget, had);
        } catch (IllegalStateException | SecurityException e) {
            android.util.Log.w("umbra", "widget pinning unavailable: " + e);
        }
    }

    private static volatile Pin asked;

    private static final class Pin {
        final ComponentName widget;
        final int had;
        final long askedAt = SystemClock.uptimeMillis();

        Pin(ComponentName widget, int had) {
            this.widget = widget;
            this.had = had;
        }
    }

    /** It was asked for a moment ago, and there isn't one more: Xiaomi's phones refuse it without a word. */
    static boolean refused(Context context) {
        Pin pin = asked;
        if (pin == null || !MainActivity.visible || SystemClock.uptimeMillis() - pin.askedAt <= 2500) return false;
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        return manager != null && manager.getAppWidgetIds(pin.widget).length <= pin.had;
    }

    static boolean pins(Context context) {
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        return manager != null && manager.isRequestPinAppWidgetSupported();
    }

    /**
     * A picture for the settings page, any thread. `ask`: type, style, width and height in dp, pixels
     * to a dp, and what of it (3: all, 1: behind the shadow, 2: before it, 0: him alone, with what
     * was pressed, how he comes and how far he is), `|` between them. The song may follow, a line
     * each: title, artist, album, seconds, and where its cover is (`Covers`). The answer is its width and
     * height and then its pixels, RGBA, premultiplied.
     */
    static byte[] preview(Context context, byte[] ask) {
        String[] told = new String(ask, StandardCharsets.UTF_8).split("\n", 6), of = told[0].split("\\|");
        int type = Integer.parseInt(of[0]), layers = Integer.parseInt(of[5]);
        float w = Float.parseFloat(of[2]), h = Float.parseFloat(of[3]), density = Float.parseFloat(of[4]);
        letters(context);
        // The settings worker may wait for a snapshot. The main thread never waits for the cover.
        java.util.concurrent.FutureTask<WidgetArt.Song> snapshot = new java.util.concurrent.FutureTask<>(() -> {
            WidgetArt.Song current = told.length < 6 ? song(context) : new WidgetArt.Song();
            current.next = PlaybackService.next;
            current.by = PlaybackService.by;
            current.liked = PlaybackService.liked;
            return current;
        });
        if (Bridge.UI.getLooper().isCurrentThread()) snapshot.run();
        else Bridge.UI.post(snapshot);
        WidgetArt.Song song;
        try {
            song = snapshot.get();
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return new byte[0];
        } catch (java.util.concurrent.ExecutionException e) {
            android.util.Log.w("umbra", "no preview: " + e);
            return new byte[0];
        }
        if (told.length == 6) {
            song.title = told[1];
            song.artist = told[2];
            song.album = told[3];
            song.length = Integer.parseInt(told[4]);
            song.look = Covers.now(told[5]);
        }
        if (song.next.equals(song.title)) song.next = "";
        song.then = context.getString(R.string.next);
        song.playing = true;
        song.sung = 0.45f;
        if (song.part <= 0.02f) song.part = 0.42f;
        if (song.line == null && of[1].equals("verse")) song.line = context.getString(R.string.sung_example);
        LockActivity.clock(context, song);
        Bitmap to = picture(w, h, density);
        // The words belong to what is before the shadow.
        if ((layers & WidgetArt.FRONT) != 0) layers |= WidgetArt.WORDS;
        if (layers != 0) WidgetArt.draw(to, type, of[1], w, h, density, song, layers);
        else WidgetArt.ghost(to, type, of[1], w, h, density, song, poses(context), Integer.parseInt(of[6]), of[7], Float.parseFloat(of[8]));
        ByteBuffer all = ByteBuffer.allocate(8 + to.getByteCount());
        all.putInt(to.getWidth()).putInt(to.getHeight());
        to.copyPixelsToBuffer(all);
        return all.array();
    }

    // ---- Painting

    static Context context() {
        PlaybackService service = PlaybackService.running;
        return service != null ? service : MainActivity.current;
    }

    private static boolean alive() {
        return Bridge.ready && (MainActivity.current != null || PlaybackService.running != null);
    }

    private static boolean lit(Context context) {
        return context.getSystemService(android.os.PowerManager.class).isInteractive();
    }

    private static boolean none(Context context, AppWidgetManager manager) {
        for (Class<?> one : ALL) if (manager.getAppWidgetIds(new ComponentName(context, one)).length > 0) return false;
        return true;
    }

    static boolean placed(Context context) {
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        return manager != null && !none(context, manager);
    }

    private static SharedPreferences kept(Context context) {
        return context.getSharedPreferences(KEPT, Context.MODE_PRIVATE);
    }

    static boolean hasProgress(Context context, boolean verse) {
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        if (manager == null) return false;
        for (Class<?> type : ALL) {
            if (verse && type == Horizon.class) continue;
            if (manager.getAppWidgetIds(new ComponentName(context, type)).length > 0) return true;
        }
        return false;
    }

    static WidgetArt.Song song(Context context) {
        WidgetArt.Song song = new WidgetArt.Song();
        song.then = context.getString(R.string.next);
        if (!PlaybackService.title.isEmpty()) {
            song.title = PlaybackService.title;
            song.artist = PlaybackService.artist;
            song.album = PlaybackService.album;
            song.look = PlaybackService.look;
            song.part = PlaybackService.part();
            song.length = PlaybackService.seconds();
            song.playing = PlaybackService.seems();
            song.liked = PlaybackService.liked;
            song.shuffled = PlaybackService.shuffled;
            song.repeat = PlaybackService.repeat;
            song.next = PlaybackService.next;
            song.by = PlaybackService.by;
            PlaybackService.widgetWords(song);
            return song;
        }
        SharedPreferences kept = kept(context);
        song.title = kept.getString("title", context.getString(R.string.app_name));
        song.artist = kept.getString("artist", "");
        song.album = kept.getString("album", "");
        song.part = kept.getFloat("part", 0);
        // One kept before the song was changed is another's.
        if (kept.contains("title") && kept.getInt("cover", 0) == kept.getInt("pictured", 1)) song.look = WidgetArt.Look.of(BitmapFactory.decodeFile(new File(context.getFilesDir(), PICTURE).getPath()));
        return song;
    }

    private static void paintAll(Context context, AppWidgetManager manager, WidgetArt.Song song, boolean alive, Press press, int current) {
        for (int type = 0; type < ALL.length && current == revision; type++)
            for (int id : manager.getAppWidgetIds(new ComponentName(context, ALL[type]))) paint(context, manager, type, id, song, alive, press, current);
    }

    private static void paint(Context context, AppWidgetManager manager, int type, int id, WidgetArt.Song song, boolean alive, Press press, int current) {
        if (current != revision || !lit(context)) return;
        if (!alive) song.inactive();
        try {
            Bundle o = manager.getAppWidgetOptions(id);
            // Upright it has the smaller width and the larger height, on its side the other two.
            int slim = o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH), wide = o.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH);
            int low = o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT), tall = o.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT);
            if (slim <= 0 || tall <= 0) {
                slim = USUAL[type][0];
                tall = USUAL[type][1];
            }
            // On its side now, it needs only that one while something moves in it: two would double the pictures.
            boolean lying = wide > 0 && low > 0 && lying(context);
            boolean spins = type == WidgetArt.ECLIPSE && Looks.get(context).style[type].equals("vinyl") && song.playing;
            if (spins) {
                String disc = (lying ? wide + "x" + low : slim + "x" + tall) + song.title + System.identityHashCode(song.look) + alive;
                boolean on = disc.equals(SPINNING.get(id)) && press == null && !SHADED.contains(id);
                RemoteViews views = views(context, type, lying ? wide : slim, lying ? low : tall, song, alive, press, on ? RING : SPIN);
                if (!on) shade(id, press);
                if (current != revision || !lit(context)) return;
                // Only the ring has moved on, and the disc isn't to start again from the top.
                if (on) manager.partiallyUpdateAppWidget(id, views);
                else manager.updateAppWidget(id, views);
                SPINNING.put(id, disc);
                return;
            }
            SPINNING.remove(id);
            // Told the same again it would only blink.
            String all = String.join("\n", song.title, song.artist, song.album, song.next, song.by, song.line == null ? "" : "sung") + song.playing + song.liked + song.shuffled
                + song.repeat + song.length + "/" + System.identityHashCode(song.look) + "/" + alive + slim + "x" + tall + "x" + wide + "x" + low + lying + Looks.get(context).style[type];
            Sung before = SINGING.get(id);
            if (press == null && before != null && before.all.equals(all) && (running != null || !SHADED.contains(id))) {
                PlaybackService.sing();
                return;
            }
            if (type == WidgetArt.HORIZON && alive && Looks.get(context).style[type].equals("verse")) {
                Sung at = new Sung(lying ? wide : slim, lying ? low : tall);
                at.song = song;
                at.all = all;
                if (before != null && before.all.equals(all)) {
                    at.picture = before.picture;
                    at.art = before.art;
                }
                if (before != null && before.over && before.w == at.w && before.h == at.h && before.song.title.equals(song.title) && before.song.album.equals(song.album)) at.goesOn(before);
                RemoteViews views = views(context, type, at.w, at.h, song, alive, press, STILL, at);
                shade(id, press);
                if (at.words != null) tell(context, views, at, song, false);
                // Not sent: what the launcher was told before still holds.
                if (current != revision || !lit(context)) return;
                manager.updateAppWidget(id, views);
                if (at.words != null) SINGING.put(id, at);
                else SINGING.remove(id);
                return;
            }
            SINGING.remove(id);
            boolean turns = wide > 0 && low > 0 && (wide != slim || low != tall);
            RemoteViews upright = views(context, type, slim, tall, song, alive, press, turns ? PAIR : STILL);
            shade(id, press);
            RemoteViews views = turns ? new RemoteViews(views(context, type, wide, low, song, alive, press, PAIR), upright) : upright;
            if (current == revision && lit(context)) manager.updateAppWidget(id, views);
        } catch (RuntimeException e) {
            // A launcher that has just let go of it, or finds it too large.
            android.util.Log.w("umbra", "widget not drawn: " + e);
        }
    }

    private static boolean lying(Context context) {
        return context.getResources().getConfiguration().orientation == Configuration.ORIENTATION_LANDSCAPE;
    }

    /** Which have a shadow over them, to be taken away. */
    private static final java.util.Set<Integer> SHADED = ConcurrentHashMap.newKeySet();

    private static void shade(int id, Press press) {
        if (press != null) SHADED.add(id);
        else if (running == null) SHADED.remove(id);
    }

    /** What `views` makes: a picture, a turning record, or only that one's ring. */
    private static final int STILL = 0, SPIN = 2, RING = 3, PAIR = 4;
    /** The records that turn, by widget, and what is on them. */
    private static final Map<Integer, String> SPINNING = new ConcurrentHashMap<>();

    /** A widget whose words are lit one by one: its size in dp, where they stand in it, and what is lit of which. */
    private static final class Sung {
        final int w, h;
        RectF words;
        /** The song, and everything of the picture but its words. */
        WidgetArt.Song song;
        WidgetArt art;
        Bitmap picture;
        /** The line that was told last, where the song was then and when that was, how fast it goes, and where the line turns a page. */
        String line = "", all = "";
        /** A line lies over the picture; the picture has it now, and it is to go. */
        boolean over, leaves;
        /** What lies there: the line as it glided in, if the picture is without it, and what lights up when, in ms of the song. */
        Bitmap first;
        java.util.List<Bitmap> lit = java.util.Collections.emptyList();
        float[] starts;
        long told, when, until = Long.MAX_VALUE;
        float rate;

        Sung(int w, int h) {
            this.w = within(w, 60);
            this.h = within(h, 40);
        }

        void goesOn(Sung before) {
            line = before.line;
            over = before.over;
            first = before.first;
            lit = before.lit;
            starts = before.starts;
            told = before.told;
            when = before.when;
            until = before.until;
            rate = before.rate;
        }
    }

    private static final Map<Integer, Sung> SINGING = new ConcurrentHashMap<>();

    private static int within(int dp, int least) {
        return Math.max(least, Math.min(dp, 900));
    }

    /** All pictures of one together stay within what Android takes of a widget: a screen and a half. */
    private static float density(Context context, float w, float h, int shares) {
        DisplayMetrics screen = context.getResources().getDisplayMetrics();
        double pixels = (double) screen.widthPixels * screen.heightPixels;
        return (float) Math.min(screen.density, Math.sqrt(pixels / shares / (w * h)));
    }

    private static final int[] LAYOUTS = {R.layout.widget, R.layout.widget_1, R.layout.widget_2, R.layout.widget_3, R.layout.widget_4, R.layout.widget_5, R.layout.widget_6, R.layout.widget_7, R.layout.widget_8, R.layout.widget_9, R.layout.widget_10, R.layout.widget_11, R.layout.widget_12, R.layout.widget_13, R.layout.widget_14, R.layout.widget_15, R.layout.widget_16, R.layout.widget_17, R.layout.widget_18, R.layout.widget_19, R.layout.widget_20, R.layout.widget_21, R.layout.widget_22, R.layout.widget_23};

    /**
     * One of its own for each look, size and set of buttons (values/layouts.xml): Xiaomi's launcher
     * leaves the places of buttons where they were, however they are told to move, and a tap on
     * Pause was one on the heart.
     */
    private static int layout(int type, String style, int w, int h, WidgetArt.Song song) {
        return LAYOUTS[Math.floorMod(java.util.Objects.hash(type, style, w, h, song.inactive, song.liked > 0), LAYOUTS.length)];
    }

    private static RemoteViews views(Context context, int type, int w, int h, WidgetArt.Song song, boolean alive, Press press, int kind) {
        return views(context, type, w, h, song, alive, press, kind, null);
    }

    private static RemoteViews views(Context context, int type, int w, int h, WidgetArt.Song song, boolean alive, Press press, int kind, Sung sung) {
        letters(context);
        w = within(w, 60);
        h = within(h, 40);
        String style = Looks.get(context).style[type];
        int shares = (kind == PAIR || sung != null ? 2 : kind == STILL ? 1 : 3) + (press != null ? 1 : 0);
        float density = density(context, w, h, shares);
        RemoteViews views = new RemoteViews(context.getPackageName(), kind == SPIN || kind == RING ? R.layout.widget_spin : layout(type, style, w, h, song));
        WidgetArt art;
        if (kind == RING) {
            Bitmap front = picture(w, h, density);
            WidgetArt.draw(front, type, style, w, h, density, song, WidgetArt.FRONT);
            views.setImageViewBitmap(R.id.front, front);
            return views;
        }
        if (kind == SPIN) {
            Bitmap back = picture(w, h, density), front = picture(w, h, density), label = picture(w, h, density);
            android.graphics.Canvas canvas = new android.graphics.Canvas(back);
            canvas.scale(density, density);
            WidgetArt under = new WidgetArt(canvas, type, style, w, h, song, WidgetArt.BACK);
            under.spun = true;
            under.paint();
            art = WidgetArt.draw(front, type, style, w, h, density, song, WidgetArt.FRONT);
            WidgetArt.label(label, w, h, density, song);
            views.setImageViewBitmap(R.id.art, back);
            views.setImageViewBitmap(R.id.label, label);
            views.setImageViewBitmap(R.id.front, front);
        } else {
            Bitmap whole;
            if (sung != null && sung.picture != null) {
                // Told again with each word, drawn once.
                whole = sung.picture;
                art = sung.art;
            } else {
                whole = picture(w, h, density);
                art = WidgetArt.draw(whole, type, style, w, h, density, song, sung == null ? WidgetArt.ALL : WidgetArt.BACK | WidgetArt.FRONT);
                if (sung != null) {
                    if (android.os.Build.VERSION.SDK_INT >= 31) whole = whole.asShared();
                    sung.picture = whole;
                    sung.art = art;
                }
            }
            if (sung == null || art.words == null) views.setImageViewBitmap(R.id.art, whole);
            place(views, WORDS, sung == null ? null : art.words, w, h);
            if (sung != null) sung.words = art.words;
        }
        if (press != null) {
            RemoteViews shadow = new RemoteViews(context.getPackageName(), SHADOWS[fades(press)]);
            // What can be read and pressed is over him, so that it is there all the time.
            Bitmap him = picture(w, h, density);
            WidgetArt.ghost(him, type, style, w, h, density, song, poses(context), press.kind, press.how, 0.45f);
            WidgetArt.draw(him, type, style, w, h, density, song, WidgetArt.FRONT | WidgetArt.WORDS);
            shadow.setImageViewBitmap(R.id.ghost, him);
            views.removeAllViews(R.id.shadow);
            views.addView(R.id.shadow, shadow);
        } else if (running == null) views.removeAllViews(R.id.shadow);
        String title = song.artist.isEmpty() ? song.title : song.title + ", " + song.artist;
        views.setContentDescription(R.id.art, context.getString(R.string.widget_open, title));
        views.setContentDescription(R.id.play, context.getString(!alive ? R.string.widget_resume : song.playing ? R.string.pause : R.string.play));
        views.setOnClickPendingIntent(R.id.art, PendingIntent.getActivity(context, 20, open(context), PendingIntent.FLAG_IMMUTABLE));
        views.setContentDescription(R.id.like, context.getString(song.liked == 2 ? R.string.unlike : R.string.like));
        int[] what = {song.playing ? PlaybackService.PAUSE : PlaybackService.PLAY, PlaybackService.NEXT, PlaybackService.PREVIOUS, PlaybackService.LIKE, PlaybackService.SHUFFLE};
        RectF[] at = {art.play, art.next, art.previous, art.like, art.shuffle};
        for (int i = 0; i < what.length; i++) {
            place(views, BUTTONS[i], at[i], w, h);
            if (at[i] == null) continue;
            if (alive) views.setOnClickPendingIntent(BUTTONS[i][4], press(context, i, what[i]));
            else if (i == 0) views.setOnClickPendingIntent(R.id.play, PendingIntent.getActivity(context, 21, MainActivity.resume(context), PendingIntent.FLAG_IMMUTABLE));
        }
        return views;
    }

    /** The `i`th button's, which is another one for each. */
    static PendingIntent press(Context context, int i, int what) {
        // Extras don't distinguish PendingIntents. Keep Play, Pause and the island's Toggle distinct.
        int request = what == PlaybackService.PLAY ? 35 : what == PlaybackService.PAUSE ? 36 : 30 + i;
        return PendingIntent.getBroadcast(context, request, new Intent(context, Horizon.class).setAction(PRESSED).putExtra("what", what).addFlags(Intent.FLAG_RECEIVER_FOREGROUND), PendingIntent.FLAG_IMMUTABLE);
    }

    private static final int[][] BUTTONS = {
        {R.id.play_right, R.id.play_left, R.id.play_foot, R.id.play_top, R.id.play},
        {R.id.next_right, R.id.next_left, R.id.next_foot, R.id.next_top, R.id.next},
        {R.id.previous_right, R.id.previous_left, R.id.previous_foot, R.id.previous_top, R.id.previous},
        {R.id.like_right, R.id.like_left, R.id.like_foot, R.id.like_top, R.id.like},
        {R.id.shuffle_right, R.id.shuffle_left, R.id.shuffle_foot, R.id.shuffle_top, R.id.shuffle},
    };
    private static final int[] WORDS = {R.id.words_right, R.id.words_left, R.id.words_foot, R.id.words_top};

    /**
     * Puts something where it was drawn, in shares of the picture, for it may be shown larger or
     * smaller than it was made. Each of the four around it leaves room on one side: a part of one
     * among so many takes that share.
     */
    private static void place(RemoteViews views, int[] around, RectF at, float w, float h) {
        // setWeightSum alone doesn't request layout when a launcher reuses its views.
        views.setViewVisibility(around[3], View.GONE);
        if (at == null) return;
        views.setViewVisibility(around[3], View.VISIBLE);
        float left = Math.max(0, at.left), top = Math.max(0, at.top), right = Math.min(w, at.right), foot = Math.min(h, at.bottom);
        views.setFloat(around[0], "setWeightSum", w / right);
        views.setFloat(around[1], "setWeightSum", right / (right - left));
        views.setFloat(around[2], "setWeightSum", h / foot);
        views.setFloat(around[3], "setWeightSum", foot / (foot - top));
    }

    private static Bitmap picture(float w, float h, float density) {
        Bitmap made = Bitmap.createBitmap(Math.max(1, Math.round(w * density)), Math.max(1, Math.round(h * density)), Bitmap.Config.ARGB_8888);
        // It counts as twice its size, so that it fills a widget larger than the launcher said.
        made.setDensity(Math.max(1, Math.round(80 * density)));
        return made;
    }

    private static final java.util.concurrent.atomic.AtomicReferenceArray<Bitmap> POSES = new java.util.concurrent.atomic.AtomicReferenceArray<>(45);
    /** Only those that are here already, for the lock screen: it reads none while it draws. */
    static final WidgetArt.Poses READY = POSES::get;

    /** Read as they are needed, and kept: one effect takes about nine, 2 MB. Not on the main thread. */
    static WidgetArt.Poses poses(Context context) {
        return pose -> {
            Bitmap here = POSES.get(pose);
            if (here != null) return here;
            BitmapFactory.Options plain = new BitmapFactory.Options();
            plain.inPreferredConfig = Bitmap.Config.RGB_565;
            try (InputStream in = context.getAssets().open(String.format(java.util.Locale.ROOT, "shadow/%02d.webp", pose))) {
                here = BitmapFactory.decodeStream(in, null, plain);
            } catch (IOException e) {
                android.util.Log.w("umbra", "no shadow: " + e);
            }
            POSES.set(pose, here);
            return here;
        };
    }

    /** All of a press's poses are read, then `ready` runs on the main thread. */
    static void prepare(Context context, String how, Runnable ready) {
        int[] range = WidgetArt.range(how);
        boolean here = true;
        for (int i = range[0]; i <= range[1]; i++) here &= POSES.get(i) != null;
        if (here) {
            ready.run();
            return;
        }
        Context app = context.getApplicationContext();
        LATER.execute(() -> {
            WidgetArt.Poses poses = poses(app);
            for (int i = range[0]; i <= range[1]; i++) poses.at(i);
            Bridge.UI.post(ready);
        });
    }

    static void forgetPoses() {
        for (int i = 0; i < POSES.length(); i++) POSES.set(i, null);
    }

    private static Intent open(Context context) {
        return new Intent(context, MainActivity.class).setAction(Intent.ACTION_MAIN).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
    }

    private static boolean lettered;

    static synchronized void letters(Context context) {
        if (lettered) return;
        lettered = true;
        try {
            WidgetArt.extra = context.getResources().getFont(R.font.plus_jakarta_sans_extrabold);
            WidgetArt.bold = context.getResources().getFont(R.font.plus_jakarta_sans_bold);
            WidgetArt.medium = context.getResources().getFont(R.font.plus_jakarta_sans_medium);
        } catch (RuntimeException e) {
            android.util.Log.w("umbra", "widgets in the phone's letters: " + e);
        }
    }
}
