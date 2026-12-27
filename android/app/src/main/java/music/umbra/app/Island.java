package music.umbra.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RadialGradient;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.drawable.Icon;
import android.net.Uri;
import android.os.Bundle;
import android.os.SystemClock;
import android.provider.Settings;
import android.text.TextPaint;
import android.text.TextUtils;
import android.text.format.DateUtils;
import android.view.View;
import android.widget.RemoteViews;
import java.util.Locale;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * The bar at the camera on Xiaomi's phones (HyperOS 3), in a look of Umbra's. Such a phone makes a
 * bar and a player of its own from any notification of a media session, whatever it is told; so where
 * this one stands it is the only one, the one the music plays behind (`PlaybackService.toFront`). It
 * is a card in the list of notifications too, which also unfolds from the bar. What it takes isn't
 * documented for everyone: other phones, and one that doesn't understand it, get the player's.
 */
final class Island {
    static final int NOTE = 3;
    private static final int SIDE = 144;
    static final String CHANNEL = "bar";
    /** Whether this phone has one and lets us: asked once, away from the main thread. */
    private static volatile Boolean can;
    private static boolean asked;
    private static String shown = "";
    /** For the time on the card: when the song would have begun, or where it stands. */
    private static long since;

    private Island() {}

    static synchronized boolean can(Context context) {
        if (!asked) {
            asked = true;
            Context app = context.getApplicationContext();
            new Thread(() -> {
                can = ask(app);
                if (can) Bridge.UI.post(() -> {
                    if (PlaybackService.running == null || !stands(app)) return;
                    PlaybackService.surfaces();
                    PlaybackService.running.show();
                });
            }, "bar").start();
        }
        return Boolean.TRUE.equals(can);
    }

    private static boolean ask(Context context) {
        try {
            if (Settings.System.getInt(context.getContentResolver(), "notification_focus_protocol", 0) < 3) return false;
            Bundle who = new Bundle();
            who.putString("package", context.getPackageName());
            Bundle says = context.getContentResolver().call(Uri.parse("content://miui.statusbar.notification.public"), "canShowFocus", null, who);
            return says != null && says.getBoolean("canShowFocus");
        } catch (RuntimeException e) {
            // Any other phone.
            return false;
        }
    }

    static boolean allowed(Context context) {
        return context.getSystemService(NotificationManager.class).areNotificationsEnabled() && !blocked(context);
    }

    static boolean blocked(Context context) {
        NotificationChannel channel = context.getSystemService(NotificationManager.class).getNotificationChannel(CHANNEL);
        return channel != null && channel.getImportance() == NotificationManager.IMPORTANCE_NONE;
    }

    /** Paused, it stays at the camera this long; in the list of notifications it goes on. */
    private static final long STAY = 30_000;
    private static boolean left;
    private static final Runnable LEAVE = () -> {
        Context context = Widget.context();
        if (context == null || PlaybackService.playing() || shown.isEmpty()) return;
        left = true;
        update(context);
    };

    /** Whether it's there in place of the phone's own. */
    static boolean stands(Context context) {
        return Looks.get(context).style[WidgetArt.BAR] != null && can(context) && allowed(context);
    }

    static void dark() {
        Bridge.UI.removeCallbacks(LEAVE);
        stay();
    }

    /** Swiped while it plays, the card is there again, aside, with an X where it was: for so long. */
    private static final long ASKS = 6_000;
    private static boolean asks;
    private static final Runnable STAYS = () -> {
        stay();
        Context context = Widget.context();
        if (context != null) update(context);
    };

    static boolean asks() {
        return asks;
    }

    static void aside(Context context) {
        asks = true;
        Bridge.UI.removeCallbacks(STAYS);
        Bridge.UI.postDelayed(STAYS, ASKS);
        update(context);
    }

    static void stay() {
        asks = false;
        Bridge.UI.removeCallbacks(STAYS);
    }

    /** With what plays now, if the music plays behind it. */
    static void update(Context context) {
        if (!PlaybackService.lit() || !PlaybackService.behind(NOTE) || !stands(context) || PlaybackService.title.isEmpty()) return;
        Notification note = make(context, false);
        if (note != null) context.getSystemService(NotificationManager.class).notify(NOTE, note);
    }

    /** Null where nothing in it has changed, unless `anyway`, and where it can't be made. */
    static Notification make(Context context, boolean anyway) {
        String style = Looks.get(context).style[WidgetArt.BAR];
        NotificationManager notes = context.getSystemService(NotificationManager.class);
        boolean playing = PlaybackService.seems();
        if (playing) left = false;
        Bridge.UI.removeCallbacks(LEAVE);
        if (!playing && !left) Bridge.UI.postDelayed(LEAVE, STAY);
        // Its line goes on in hundredths of the song. The time counts by itself: it's only told anew when it's wrong.
        boolean runs = PlaybackService.speed() == 1;
        long at = PlaybackService.now(), from = SystemClock.elapsedRealtime() - at, told = runs ? from : at;
        String now = String.join("\n", style, PlaybackService.title, PlaybackService.artist, PlaybackService.next, PlaybackService.by) + playing + left + runs + asks
            + System.identityHashCode(PlaybackService.look) + PlaybackService.liked + PlaybackService.shuffled + PlaybackService.seconds() + "/" + Math.round(PlaybackService.part() * 100);
        if (!anyway && now.equals(shown) && Math.abs(told - since) < 1000) return null;
        try {
            NotificationChannel channel = new NotificationChannel(CHANNEL, context.getString(R.string.channel_bar), NotificationManager.IMPORTANCE_LOW);
            channel.setShowBadge(false);
            notes.createNotificationChannel(channel);
            Bundle pictures = new Bundle(), extras = new Bundle();
            pictures.putParcelable("miui.focus.pic_song", Icon.createWithBitmap(picture(style)));
            extras.putBundle("miui.focus.pics", pictures);
            extras.putString("miui.focus.param.custom", param(style, runs));
            extras.putString("miui.focus.ticker", PlaybackService.title);
            RemoteViews card = card(context, playing, runs, from, at);
            extras.putParcelable("miui.focus.rv", asks ? aside(context, card) : card);
            extras.putParcelable("miui.focus.rv.island.expand", asks ? card(context, playing, runs, from, at) : card);
            Notification.Builder note = new Notification.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_note)
                .setContentTitle(PlaybackService.title)
                .setContentText(PlaybackService.artist)
                .setContentIntent(opens(context))
                .setDeleteIntent(Widget.press(context, 90, PlaybackService.AWAY))
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setOngoing(playing).setShowWhen(false).setOnlyAlertOnce(true)
                .addExtras(extras);
            if (android.os.Build.VERSION.SDK_INT >= 31) note.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
            shown = now;
            since = told;
            return note.build();
        } catch (JSONException | RuntimeException e) {
            android.util.Log.w("umbra", "no camera bar: " + e);
            return null;
        }
    }

    static void end(Context context) {
        dark();
        if (!shown.isEmpty()) context.getSystemService(NotificationManager.class).cancel(NOTE);
        shown = "";
    }

    /**
     * The card in the list of notifications and under the bar: of real views, so that it fits any
     * width. Only its cover and the colours behind it are pictures, and they keep their shape.
     */
    private static RemoteViews card(Context context, boolean playing, boolean runs, long from, long at) {
        WidgetArt.Look look = PlaybackService.look;
        RemoteViews card = new RemoteViews(context.getPackageName(), R.layout.island);
        card.setImageViewBitmap(R.id.back, WidgetArt.ground(look));
        card.setImageViewBitmap(R.id.cover, WidgetArt.cover(look, COVER, COVER * 0.2f));
        card.setTextViewText(R.id.title, PlaybackService.title);
        card.setTextViewText(R.id.artist, PlaybackService.artist);
        card.setViewVisibility(R.id.artist, PlaybackService.artist.isEmpty() ? View.GONE : View.VISIBLE);
        String next = PlaybackService.by.isEmpty() ? PlaybackService.next : PlaybackService.next + " \u2022 " + PlaybackService.by;
        card.setTextViewText(R.id.coming, context.getString(R.string.next) + "  " + next);
        card.setViewVisibility(R.id.coming, next.isEmpty() ? View.GONE : View.VISIBLE);
        card.setChronometer(R.id.time, from, null, runs);
        // A stopped chronometer would count the entire pause if the host inflated it again.
        card.setViewVisibility(R.id.time, runs ? View.VISIBLE : View.GONE);
        card.setTextViewText(R.id.elapsed, DateUtils.formatElapsedTime(at / 1000));
        card.setViewVisibility(R.id.elapsed, runs ? View.GONE : View.VISIBLE);
        card.setTextViewText(R.id.length, PlaybackService.seconds() > 0 ? DateUtils.formatElapsedTime(PlaybackService.seconds()) : "");
        card.setProgressBar(R.id.line, 1000, Math.round(PlaybackService.part() * 1000), false);
        card.setImageViewResource(R.id.play, playing ? R.drawable.ic_pause_disc : R.drawable.ic_play_disc);
        card.setContentDescription(R.id.play, context.getString(playing ? R.string.pause : R.string.play));
        // Its place stays, for play is in the middle.
        card.setViewVisibility(R.id.like, PlaybackService.liked == 0 ? View.INVISIBLE : View.VISIBLE);
        card.setImageViewResource(R.id.like, PlaybackService.liked == 2 ? R.drawable.ic_heart_full : R.drawable.ic_heart);
        card.setContentDescription(R.id.like, context.getString(PlaybackService.liked == 2 ? R.string.unlike : R.string.like));
        card.setImageViewResource(R.id.shuffle, PlaybackService.shuffled ? R.drawable.ic_shuffle_dot : R.drawable.ic_shuffle);
        int[] buttons = {R.id.play, R.id.next, R.id.previous, R.id.like, R.id.shuffle};
        int[] what = {PlaybackService.TOGGLE, PlaybackService.NEXT, PlaybackService.PREVIOUS, PlaybackService.LIKE, PlaybackService.SHUFFLE};
        for (int i = 0; i < what.length; i++) card.setOnClickPendingIntent(buttons[i], Widget.press(context, i, what[i]));
        card.setOnClickPendingIntent(R.id.card, opens(context));
        return card;
    }

    private static RemoteViews aside(Context context, RemoteViews card) {
        RemoteViews aside = new RemoteViews(context.getPackageName(), R.layout.island_aside);
        card.setOnClickPendingIntent(R.id.card, Widget.press(context, 92, PlaybackService.STAY));
        aside.removeAllViews(R.id.aside);
        aside.addView(R.id.aside, card);
        aside.setOnClickPendingIntent(R.id.close, Widget.press(context, 91, PlaybackService.CLOSE));
        return aside;
    }

    /** Both copies of the card plus the camera icon stay below 450 KiB of raw pixels. */
    private static final int COVER = 208;

    private static PendingIntent opens(Context context) {
        return PendingIntent.getActivity(context, 40, new Intent(context, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE);
    }

    private static String param(String style, boolean runs) throws JSONException {
        JSONObject picture = new JSONObject().put("type", 1).put("pic", "miui.focus.pic_song");
        JSONObject large = new JSONObject().put("imageTextInfoLeft", new JSONObject().put("type", 1).put("picInfo", picture));
        if (style.equals("ring") && runs) {
            // The phone counts on by itself.
            long now = System.currentTimeMillis();
            large.put("sameWidthDigitInfo", new JSONObject().put("timerInfo", new JSONObject().put("timerType", 1)
                .put("timerWhen", now - (long) (PlaybackService.part() * PlaybackService.seconds() * 1000L)).put("timerTotal", 0).put("timerSystemCurrent", now)));
        } else {
            large.put("imageTextInfoRight", new JSONObject().put("type", 2)
                .put("textInfo", new JSONObject().put("title", style.equals("ring") ? WidgetArt.time(PlaybackService.part() * PlaybackService.seconds()) : shorter(PlaybackService.title)).put("showHighlightColor", style.equals("glow"))));
        }
        JSONObject bar = new JSONObject().put("islandProperty", 1).put("dismissIsland", left).put("bigIslandArea", large).put("smallIslandArea", new JSONObject().put("picInfo", picture));
        if (style.equals("glow")) bar.put("highlightColor", String.format(Locale.ROOT, "#%06X", PlaybackService.look.light & 0xFFFFFF));
        return new JSONObject().put("ticker", PlaybackService.title).put("tickerPic", "miui.focus.pic_song").put("updatable", true)
            .put("enableFloat", false).put("islandFirstFloat", false).put("isShowNotification", true).put("reopen", true).put("param_island", bar).toString();
    }

    /** The bar grows with it, on both sides of the camera, over the clock and everything: so only what leaves it small. */
    private static String shorter(String title) {
        TextPaint p = new TextPaint(Paint.ANTI_ALIAS_FLAG);
        p.setTextSize(40);
        return TextUtils.ellipsize(title.trim(), p, p.measureText("one percent"), TextUtils.TruncateAt.END).toString();
    }

    /** The cover: as it is, in the ring of its song, or glowing. */
    private static Bitmap picture(String style) {
        Bitmap to = Bitmap.createBitmap(SIDE, SIDE, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(to);
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        WidgetArt.Look look = PlaybackService.look;
        float mid = SIDE / 2f, in = style.equals("title") ? 4 : 22;
        if (style.equals("glow")) {
            p.setShader(new RadialGradient(mid, mid, mid, new int[] {look.vivid, look.vivid, look.vivid & 0xFFFFFF}, new float[] {0, 0.6f, 1}, Shader.TileMode.CLAMP));
            c.drawCircle(mid, mid, mid, p);
            p.setShader(null);
        }
        RectF box = new RectF(in, in, SIDE - in, SIDE - in);
        Path shape = new Path();
        float r = style.equals("title") ? 34 : mid;
        shape.addRoundRect(box, r, r, Path.Direction.CW);
        c.save();
        c.clipPath(shape);
        if (look.cover != null) c.drawBitmap(look.cover, WidgetArt.cropped(look.cover, 1, 0.5f), box, p);
        else c.drawColor(0xFF2A2D36);
        c.restore();
        if (style.equals("ring")) {
            p.setStyle(Paint.Style.STROKE);
            p.setStrokeWidth(11);
            p.setStrokeCap(Paint.Cap.ROUND);
            RectF all = new RectF(8, 8, SIDE - 8, SIDE - 8);
            p.setColor(0x40FFFFFF);
            c.drawArc(all, 0, 360, false, p);
            p.setColor(look.light);
            c.drawArc(all, -90, 360 * PlaybackService.part(), false, p);
        }
        return to;
    }
}
