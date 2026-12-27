package music.umbra.app;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ColorMatrix;
import android.graphics.ColorMatrixColorFilter;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PorterDuff;
import android.graphics.PorterDuffXfermode;
import android.graphics.RadialGradient;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Draws the widgets and Umbra's lock screens: the song's name, its cover and its colours. Only
 * `android.graphics` in here. Each style is drawn for one size and scaled to the real one. What
 * lies under the shadow of a press (`ghost`) and what lies over it can be drawn apart, so that the
 * name and the buttons stay where they are while he comes and goes.
 */
final class WidgetArt {
    static final int HORIZON = 0, ECLIPSE = 1, SQUARE = 2, STRIP = 3, LOCK = 4, BAR = 5;
    /** The first of each is what a new widget looks like. */
    static final String[][] STYLES = {
        {"card", "cover", "album", "lit", "poster", "verse"},
        {"cover", "album", "lit", "vinyl"},
        {"cover", "album", "lit", "poster"},
        {"card", "album", "lit", "pill"},
        {"album", "whole", "lit"},
        {"title", "ring", "glow"},
    };
    private static final float[][] SIZE = {{360, 168}, {176, 176}, {176, 176}, {360, 78}, {372, 690}, {200, 44}};
    /** Made larger than that, letters and buttons grow by only so much of it: the rest is room. */
    private static final float[] GROWS = {0.6f, 1, 0.75f, 0.6f, 0.4f, 1};
    /** Which layers are wanted. What moves as a song goes on is one of its own: the words, and on a lock screen the song's line. */
    static final int BACK = 1, FRONT = 2, WORDS = 4, ALL = 7;
    /** What was pressed. */
    static final int SKIP = 0, PAUSE = 1, RETURN = 2;

    private static final int WHITE = Color.WHITE, INK = 0xFFF4F5F8, CANVAS = 0xFF0A0B0E, SOFT = 0xC7FFFFFF;
    private static final int CENTER = 1, UP = 2;

    static Typeface extra = Typeface.DEFAULT_BOLD, bold = Typeface.DEFAULT_BOLD, medium = Typeface.DEFAULT;

    /** What there is of a cover: the picture, the same without its details, and its colours. */
    static final class Look {
        Bitmap cover, soft;
        int dark = 0xFF2A2D36, vivid = 0xFF6E7486, light = 0xFFD5D8E2;
        float lum = 40;

        static Look of(Bitmap cover) {
            Look look = new Look();
            look.cover = cover;
            if (cover == null) return look;
            int n = 48;
            int[] p = new int[n * n];
            Bitmap few = Bitmap.createScaledBitmap(Bitmap.createScaledBitmap(cover, 2 * n, 2 * n, true), n, n, true);
            few.getPixels(p, 0, n, 0, 0, n, n);
            look.colours(p);
            for (int i = 0; i < 3; i++) {
                blur(p, n, 5, true);
                blur(p, n, 5, false);
            }
            double sum = 0;
            for (int i = 0; i < p.length; i++) {
                float r = p[i] >> 16 & 255, g = p[i] >> 8 & 255, b = p[i] & 255, l = r * 0.3f + g * 0.59f + b * 0.11f;
                sum += l;
                p[i] = 0xFF000000 | whole(l + (r - l) * 1.45f) << 16 | whole(l + (g - l) * 1.45f) << 8 | whole(l + (b - l) * 1.45f);
            }
            look.lum = (float) (sum / p.length);
            look.soft = Bitmap.createBitmap(p, n, n, Bitmap.Config.ARGB_8888);
            return look;
        }

        private static void blur(int[] p, int n, int r, boolean across) {
            int[] line = new int[n];
            for (int a = 0; a < n; a++) {
                for (int b = 0; b < n; b++) {
                    int red = 0, green = 0, blue = 0;
                    for (int k = -r; k <= r; k++) {
                        int at = Math.max(0, Math.min(n - 1, b + k)), c = across ? p[a * n + at] : p[at * n + a];
                        red += c >> 16 & 255;
                        green += c >> 8 & 255;
                        blue += c & 255;
                    }
                    int all = 2 * r + 1;
                    line[b] = 0xFF000000 | red / all << 16 | green / all << 8 | blue / all;
                }
                for (int b = 0; b < n; b++) p[across ? a * n + b : b * n + a] = line[b];
            }
        }

        /** The one that stands out most, dark and bright, and the lightest that still has a colour. */
        private void colours(int[] p) {
            int[][] sum = new int[512][4];
            for (int c : p) {
                int[] s = sum[(c >> 21 & 7) << 6 | (c >> 13 & 7) << 3 | (c >> 5 & 7)];
                s[0]++;
                s[1] += c >> 16 & 255;
                s[2] += c >> 8 & 255;
                s[3] += c & 255;
            }
            float best = -1, lightest = -1;
            float[] strong = {0, 0, 0.5f}, pale = {0, 0, 0.9f}, hsv = new float[3];
            for (int[] s : sum) {
                if (s[0] < p.length / 100) continue;
                Color.RGBToHSV(s[1] / s[0], s[2] / s[0], s[3] / s[0], hsv);
                double share = s[0] / (double) p.length;
                float a = (float) (hsv[1] * hsv[2] * Math.pow(share, 0.35)), b = (float) (hsv[2] * (0.55 + hsv[1] * 0.45) * Math.pow(share, 0.18));
                if (a > best) {
                    best = a;
                    strong = hsv.clone();
                }
                if (b > lightest) {
                    lightest = b;
                    pale = hsv.clone();
                }
            }
            if (pale[1] <= 0.12f && strong[1] * strong[2] >= 0.12f) pale = strong.clone();
            dark = as(strong, 0.2f, 0.42f);
            vivid = as(strong, 0.5f, 0.85f);
            light = as(pale, 0.86f, 1);
        }

        private static int as(float[] hsv, float least, float most) {
            return Color.HSVToColor(new float[] {hsv[0], hsv[1], Math.max(least, Math.min(most, hsv[2]))});
        }

        private static int whole(float v) {
            return Math.max(0, Math.min(255, Math.round(v)));
        }
    }

    /** What plays, or played last. */
    static final class Song {
        String title = "", artist = "", album = "";
        Look look = new Look();
        /** How far it is, 0 to 1, and how long, in seconds. */
        float part;
        int length;
        boolean playing, inactive;
        /** The line being sung, and how much of it was; `null` without timed lyrics. */
        String line;
        float sung;
        /** When its words are sung (`Words.plan`), from where in the song that counts, when that was, and how fast it goes: 0 standing still. */
        float[][] plan;
        long at, when;
        float rate;
        /** The ones around it, and how far it has come up into its place, 0 to 1. */
        String before, after;
        float up = 1, pause = -1, inset;
        /** 0: it can't be liked, signed out. 1: it isn't. 2: it is. */
        int liked;
        boolean shuffled;
        /** 0: nothing. 1: all songs. 2: this one. */
        int repeat;
        /** What comes after it, and the word over that; empty when nothing does. */
        String next = "", by = "", then = "";
        /** For the lock screens. */
        String clock = "", date = "";

        /** The player is gone. Only Resume and Open still work. */
        void inactive() {
            inactive = true;
            playing = false;
            liked = 0;
            next = "";
            line = null;
        }
    }

    /** The figure's poses, 0 to 44: he rises, turns, lifts his head, reaches out and turns to smoke. */
    interface Poses {
        Bitmap at(int pose);
    }

    private final Canvas c;
    private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
    private final int type;
    private final String style;
    private final Song s;
    private final boolean back, front, sung;
    private final float w, h, k;

    /** Where it can be pressed, in dp of the widget; `null` where there is no such button. */
    RectF play, next, previous, seek, like, shuffle, repeat, queue;
    /** Where the words stand, for a widget to draw only them; `null` where there are none. */
    RectF words;

    /** `w`, `h` in dp. The canvas is one of that size already. */
    WidgetArt(Canvas canvas, int type, String style, float w, float h, Song song, int layers) {
        float fits = Math.min(w / SIZE[type][0], h / SIZE[type][1]);
        // A resized widget can have the proportions of a different layout.
        float ratio = w / h;
        if (type == HORIZON && !style.equals("verse") && (fits < 0.64f || ratio < 1.65f)) {
            boolean slim = ratio > 2.1f;
            style = other(style, slim);
            type = slim ? STRIP : SQUARE;
        } else if (type == STRIP && ratio < 2.1f) {
            style = other(style, false);
            type = SQUARE;
        } else if (type == SQUARE && ratio > 2.1f) {
            style = other(style, true);
            type = STRIP;
        }
        if (type == STRIP && ratio < 3.2f && h >= 110 && !style.equals("pill")) type = HORIZON;
        this.type = type;
        this.style = style;
        float large = Math.min(w / SIZE[type][0], h / SIZE[type][1]);
        float scale = large > 1 ? 1 + (large - 1) * GROWS[type] : large;
        this.k = type == LOCK ? Math.max(1, Math.min(1.08f, scale)) : Math.min(2.6f, scale);
        this.w = w / k;
        this.h = h / k;
        this.c = canvas;
        this.s = song;
        this.back = (layers & BACK) != 0;
        this.front = (layers & FRONT) != 0;
        this.sung = (layers & WORDS) != 0;
        canvas.scale(k, k);
    }

    private static String other(String style, boolean slim) {
        switch (style) {
            case "album": return "album";
            case "lit": case "verse": return "lit";
            case "poster": return slim ? "lit" : "poster";
            default: return slim ? "card" : "cover";
        }
    }

    static boolean has(int type, String style) {
        for (String one : STYLES[type]) if (one.equals(style)) return true;
        return false;
    }

    /** Only the words, in a picture as large as the place they have. */
    static void words(Bitmap to, RectF at, int type, String style, float w, float h, float density, Song song) {
        Canvas canvas = new Canvas(to);
        canvas.scale(density, density);
        canvas.translate(-at.left, -at.top);
        WidgetArt art = new WidgetArt(canvas, type, style, w, h, song, WORDS);
        art.plain = true;
        art.paint();
    }

    /** A line in pieces, each lit in a picture as large as the words' place: they are laid over each other. */
    static final class Pieces {
        /** From share to share of the line's letters, and how many of them have a picture: a long line turns a page. */
        private final float[] cuts;
        private final RectF at;
        private final float density;
        final List<Bitmap> pictures = new ArrayList<>();

        private Pieces(float[] cuts, RectF at, float density) {
            this.cuts = cuts;
            this.at = at;
            this.density = density;
        }
    }

    static Pieces pieces(RectF at, int type, String style, float w, float h, float density, Song song, float[] cuts) {
        WidgetArt art = new WidgetArt(new Canvas(Bitmap.createBitmap(1, 1, Bitmap.Config.ALPHA_8)), type, style, w, h, song, WORDS);
        art.pieces = new Pieces(cuts, at, density);
        art.paint();
        return art.pieces;
    }

    /** `lit`: a rectangle for each row it stands in, and how far beyond each its light runs out. */
    private void piece(List<RectF> lit, List<Float> soft, java.util.function.Consumer<Canvas> draw) {
        Bitmap to = Bitmap.createBitmap(Math.max(1, Math.round(pieces.at.width() * pieces.density)), Math.max(1, Math.round(pieces.at.height() * pieces.density)), Bitmap.Config.ARGB_8888);
        Canvas on = new Canvas(to);
        on.scale(pieces.density, pieces.density);
        on.translate(-pieces.at.left, -pieces.at.top);
        on.scale(k, k);
        Paint fades = new Paint();
        fades.setXfermode(new android.graphics.PorterDuffXfermode(android.graphics.PorterDuff.Mode.DST_IN));
        for (int i = 0; i < lit.size(); i++) {
            RectF one = lit.get(i);
            float out = soft.get(i);
            on.save();
            on.clipRect(one.left, one.top, one.right + out, one.bottom);
            draw.accept(on);
            if (out > 0) {
                fades.setShader(new LinearGradient(one.right, 0, one.right + out, 0, 0xFFFFFFFF, 0x00FFFFFF, Shader.TileMode.CLAMP));
                on.drawRect(one.right, one.top, one.right + out, one.bottom, fades);
            }
            on.restore();
        }
        pieces.pictures.add(to);
    }

    /** One picture of it, `density` pixels to a dp. */
    static WidgetArt draw(Bitmap to, int type, String style, float w, float h, float density, Song song, int layers) {
        Canvas canvas = new Canvas(to);
        canvas.scale(density, density);
        WidgetArt art = new WidgetArt(canvas, type, style, w, h, song, layers);
        art.paint();
        return art;
    }

    void paint() {
        boolean round = type == ECLIPSE;
        c.save();
        if (!round && type != LOCK) c.clipPath(box(0, 0, w, h, corner()));
        if (type == HORIZON) horizon();
        else if (round) eclipse();
        else if (type == SQUARE) square();
        else if (type == STRIP) strip();
        else if (type == BAR) bar();
        else lock();
        c.restore();
        play = real(play);
        next = real(next);
        previous = real(previous);
        seek = real(seek);
        like = real(like);
        shuffle = real(shuffle);
        repeat = real(repeat);
        queue = real(queue);
        words = real(words);
    }

    private Pieces pieces;
    /** Without the glow where the light has got to: it stands still in a picture. */
    private boolean plain;

    private float corner() {
        return type == BAR ? h / 2 : type == STRIP ? (style.equals("pill") ? h / 2 : 28) : 30;
    }

    private RectF real(RectF r) {
        return r == null ? null : new RectF(r.left * k, r.top * k, r.right * k, r.bottom * k);
    }

    // ---- Horizon

    private void horizon() {
        switch (style) {
            case "cover":
                if (back) {
                    picture(0, 0, w, h, 0.42f);
                    dim(0.3f);
                }
                if (!front) return;
                foot(0.08f, 0.94f);
                shade(0, 0, w, 54, 0x80080A0C, 0x00080A0C);
                umbra(22, 29, 0.75f, 8.5f);
                under(w - 30, 27);
                heart(w - 30, 27, 8.5f, WHITE);
                float y = h - 58;
                name(s.title, 22, y, w - 44, 34, 17, 2, 70, WHITE, -1, UP);
                who(22, y + 15, w - 44, 13, SOFT, false, true);
                seek(22, w - 124, h - 22, WHITE, true);
                trio(w - 60, h - 22, WHITE, 1);
                break;
            case "album": {
                if (back) fill(0, 0, w, h, tint(0.32f));
                if (!front) return;
                float side = Math.min(h - 28, w - 202), x = side + 30, end = w - 20;
                tile(14, (h - side) / 2, side, 20);
                float n = name(s.title, x, 20, end - x, 26, 14, 2, 56, WHITE, -1, 0);
                who(x, n + 15, end - x, 13, SOFT, false, false);
                if (h - 72 > n + 38) coming(x, h - 72, end - x, 12, WHITE);
                seek(x, end, h - 56, WHITE, true);
                if (end - x < 150) {
                    trio((x + end) / 2, h - 28, WHITE, 1.08f);
                    break;
                }
                // Small ones on both sides, where the times would crowd the line.
                float mid = (x + end) / 2, half = (x + 9 + mid - 38) / 2;
                trio(mid, h - 27, WHITE, 1);
                if (s.inactive) break;
                heart(x + 9, h - 27, 8, WHITE);
                shuffle(end - 9, h - 27, 8, WHITE);
                // Halfway to the ones beside them.
                if (like != null) like.right = Math.min(like.right, half);
                shuffle.left = Math.max(shuffle.left, 2 * mid - half);
                previous.left = Math.max(previous.left, half);
                next.right = Math.min(next.right, 2 * mid - half);
                break;
            }
            case "lit":
                if (back) field(0.4f);
                if (!front) return;
                who(22, 31, w - (s.liked > 0 ? 77 : 44), 13.5f, SOFT, false, false);
                name(s.title, 22, 44, w - 44, 44, 18, 2, h - 90, WHITE, s.part, 0);
                heart(w - 30, 27, 8.5f, WHITE);
                if (s.length > 0) both(22, h - 20);
                else umbra(22, h - 21, 0.55f, 8.5f);
                if (w >= 426) coming(115, h - 20, w - 250, 11.5f, WHITE);
                trio(w - 60, h - 24, WHITE, 1);
                break;
            case "poster": {
                int ink = ink();
                if (back) fill(0, 0, w, h, s.look.vivid);
                if (!front) return;
                float n = name(s.title, 22, 20, w - (s.liked > 0 ? 78 : 44), 48, 18, 2, h - 82, ink, -1, 0);
                who(22, n + 17, w - 44, 14, faint(ink, 0.76f), false, false);
                heart(w - 30, 30, 8.5f, ink);
                if (h - 46 > n + 44) coming(22, h - 46, w - 44, 12.5f, ink);
                seek(22, w - 124, h - 24, ink, true);
                trio(w - 60, h - 24, ink, 1);
                break;
            }
            case "verse":
                if (back) field(0.46f);
                if (w / h > 3.3f) {
                    if (front) {
                        thumb(12, 12, h - 24, 16);
                        trio(w - 62, h / 2, WHITE, 1);
                    }
                    words = new RectF(h, 6, w - 124, h - 6);
                    if (sung) {
                        String text = s.line == null ? s.title : s.line;
                        Lines l = s.line == null ? lay(text, w - h - 136, 34, 18, 3, h - 24) : lyricLines(w - h - 136, 34, 18, 3, h - 24);
                        if (Words.NOTE.equals(s.line)) note(h + 4, (h - 32) / 2, 32, 0);
                        else if (s.line == null) drawName(l, h + 4, (h - l.height) / 2, WHITE, -1, 0);
                        else lyric(l, h + 4, (h - l.height) / 2, 0);
                    }
                    break;
                }
                if (front) {
                    thumb(20, 18, 32, 9);
                    line(s.title, 62, 32, 13.5f, bold, INK, w - 138, false);
                    if (s.length > 0) line(time(s.length), w - 40, 35, 12, medium, SOFT, 70, true);
                    who(62, 47, w - 84, 12, SOFT, false, false);
                    trio(w - 60, h - 22, WHITE, 1);
                    heart(30, h - 22, 8, WHITE);
                    float x = s.liked > 0 ? 53 : 22;
                    if (!s.next.isEmpty()) coming(x, h - 18, w - x - 134, 12, WHITE);
                    else umbra(x, h - 19, 0.62f, 8.5f);
                }
                words = new RectF(8, 56, w - 8, h - 42);
                if (!sung) return;
                // Keep the footer still while just the words change.
                float room = h - 106;
                if (s.line == null) name(s.album.isEmpty() ? s.title : s.album, 20, 64, w - 40, 29, 16, 2, room, WHITE, -1, 0);
                else {
                    float end = Words.NOTE.equals(s.line) ? note(20, 64, Math.min(30, room - 8), 0) + 5 : lyric(lyricLines(w - 40, 29, 14, 3, room), 20, 64, 0);
                    // One that's short leaves room for the next.
                    if (s.after != null && end < h - 66) line(s.after, 20, end + 17, 14.5f, bold, 0x6BFFFFFF, w - 40, false);
                }
                break;
            default:
                card(0, 0, w, h, 32);
        }
    }

    /** The cover coming out of the song's own colour, as on the lock screen. */
    private void card(float x, float y, float width, float height, float large) {
        if (back) {
            come(x, y, width, height, 0.42f);
            dim(0.3f);
            shade(x, y, width, height, new int[] {0x33080A0C, 0x1F080A0C, 0xB8080A0C}, 0.5f);
        }
        if (!front) return;
        float n = name(s.title, x + 20, y + 18, width - 104, large, 15, 2, height - 84, WHITE, -1, 0);
        who(x + 20, n + 16, width - 110, 13, SOFT, false, true);
        disc(x + width - 40, y + 40, 21, INK, CANVAS);
        float at = y + height - 27, from = x + 26, to = x + width - 26;
        // Between the name and the line: the times, and with more room what comes next.
        write(11, medium, 0);
        String all = time(s.length);
        line(time(s.part * s.length), from + 22, at - 13, 11, medium, 0xB3FFFFFF, 80, false);
        line(all, to - 22 - p.measureText(all), at - 13, 11, medium, 0xB3FFFFFF, 80, false);
        under(to - 14, y + 84);
        heart(to - 14, y + 84, 8, INK);
        if (like != null) play.bottom = like.top = y + 62;
        if (at - 48 > n + 34) coming(x + 20, at - 42, width - 100, 12, WHITE);
        seek(from + 22, to - 22, at, INK, true);
        if (s.inactive) return;
        skip(from, at, 7, -1, INK);
        skip(to, at, 7, 1, INK);
        previous = around(from, at, 24, 22);
        next = around(to, at, 24, 22);
    }

    // ---- Eclipse

    private void eclipse() {
        float x = w / 2, y = h / 2, r = Math.min(w, h) / 2 - 2;
        // Where the sign is; a record, and the title that fills up, have none and take a tap in the middle.
        boolean sign = s.inactive || !style.equals("vinyl") && !style.equals("lit");
        play = sign ? around(x, y + r * 0.76f, 30, 22) : around(x, y, r * 0.7f, r * 0.7f);
        switch (style) {
            case "album":
                if (back) circle(x, y, r, tint(0.32f));
                if (!front) return;
                ring(x, y, r - 5, 3);
                tile(x - 31, y - r * 0.74f, 62, 14);
                float n = name(s.title, x, y + 8, r * 1.45f, 20, 11, 2, 36, WHITE, -1, CENTER);
                who(x, n + 13, r * 1.15f, 11.5f, SOFT, true, false);
                glyph(x, y + r * 0.76f, 5.5f, INK);
                break;
            case "lit":
                if (back) {
                    c.save();
                    c.clipPath(round(x, y, r));
                    field(0.4f);
                    c.restore();
                }
                if (!front) return;
                Lines l = lay(s.title, r * 1.5f, 32, 13, 3, 76);
                float t = y - (l.height + 16) / 2;
                name(s.title, x, t, r * 1.5f, 32, 13, 3, 76, WHITE, s.part, CENTER);
                who(x, t + l.height + 16, r * 1.3f, 12, SOFT, true, false);
                if (s.inactive) glyph(x, y + r * 0.76f, 5.5f, INK);
                else umbra(x - 19, y + r * 0.76f, 0.55f, 8);
                break;
            case "vinyl":
                if (back) {
                    circle(x, y, r, 0xFF0A0A0D);
                    for (int i = 0; i < 9; i++) {
                        stroke(0.8f, faint(WHITE, 0.04f + 0.035f * (i % 3)));
                        c.drawCircle(x, y, r * (0.72f + i * 0.022f), p);
                    }
                    p.setStyle(Paint.Style.FILL);
                    if (!spun) label(x, y, r * 0.67f);
                }
                if (!front) return;
                circle(x, y, r * 0.05f, 0xFF0A0A0D);
                ring(x, y, r - 4, 3);
                if (!s.playing) disc(x, y, r * 0.24f, INK, CANVAS);
                break;
            default: {
                float d = r - 9;
                if (back) {
                    circle(x, y, r, 0xFF0A0A0D);
                    c.save();
                    c.clipPath(round(x, y, d));
                    picture(x - d, y - d, 2 * d, 2 * d, 0.5f);
                    dim(0.3f);
                    c.restore();
                }
                if (!front) return;
                c.save();
                c.clipPath(round(x, y, d));
                shade(x - d, y - d * 0.25f, 2 * d, d * 1.25f, new int[] {0x00080A0C, 0xF0080A0C, 0xF0080A0C}, 0.8f);
                c.restore();
                ring(x, y, r - 3.5f, 3);
                name(s.title, x, y + r * 0.44f, r * 1.4f, 21, 11, 2, 42, WHITE, -1, CENTER | UP);
                who(x, y + r * 0.61f, r * 1.15f, 11.5f, SOFT, true, false);
                glyph(x, y + r * 0.76f, 5.5f, INK);
            }
        }
    }

    /** The launcher turns the record's label: it isn't in the picture then. */
    boolean spun;

    private void label(float x, float y, float r) {
        c.save();
        c.clipPath(round(x, y, r));
        picture(x - r, y - r, 2 * r, 2 * r, 0.5f);
        c.restore();
    }

    /** Only the label, as large as the whole widget, for the launcher to turn. */
    static void label(Bitmap to, float w, float h, float density, Song song) {
        Canvas canvas = new Canvas(to);
        canvas.scale(density, density);
        WidgetArt art = new WidgetArt(canvas, ECLIPSE, "vinyl", w, h, song, BACK);
        art.label(art.w / 2, art.h / 2, (Math.min(art.w, art.h) / 2 - 2) * 0.67f);
    }

    // ---- Square

    private void square() {
        switch (style) {
            case "album": {
                if (back) fill(0, 0, w, h, tint(0.32f));
                if (!front) return;
                tile(16, 16, 80, 16);
                disc(w - 34, 34, 18, INK, CANVAS);
                float n = name(s.title, 16, 106, w - 32, 21, 12, 2, 38, WHITE, -1, 0);
                who(16, n + 13, w - 32, 11.5f, SOFT, false, false);
                edge();
                return;
            }
            case "lit":
                if (back) field(0.4f);
                if (!front) return;
                who(17, 30, w - 34, 12.5f, SOFT, false, false);
                name(s.title, 17, 42, w - 32, 38, 14, 3, h - 80, WHITE, s.part, 0);
                umbra(17, h - 19, 0.55f, 8);
                glyph(w - 24, h - 22, 7.6f, INK);
                break;
            case "poster": {
                int ink = ink();
                if (back) fill(0, 0, w, h, s.look.vivid);
                if (!front) return;
                float n = name(s.title, 17, 18, w - 32, 40, 14, 3, 104, ink, -1, 0);
                who(17, n + 16, w - 34, 12.5f, faint(ink, 0.76f), false, false);
                seek(18, w - 48, h - 22, ink, false);
                glyph(w - 24, h - 22, 7.6f, ink);
                break;
            }
            default:
                if (back) {
                    picture(0, 0, w, h, 0.5f);
                    dim(0.3f);
                }
                if (!front) return;
                foot(0.3f, 0.95f);
                shade(0, 0, w, 50, 0x80080A0C, 0x00080A0C);
                umbra(17, 26, 0.75f, 8);
                under(w - 25, 24);
                heart(w - 25, 24, 7.5f, INK);
                name(s.title, 16, h - 32, w - 32, 27, 13, 2, 56, WHITE, -1, UP);
                who(16, h - 17, w - 60, 12, SOFT, false, false);
                glyph(w - 24, h - 22, 7.6f, INK);
        }
        play = new RectF(w - 64, h - 60, w, h);
    }

    // ---- Strip

    private void strip() {
        switch (style) {
            case "album":
                if (back) fill(0, 0, w, h, tint(0.32f));
                if (!front) return;
                tile(10, 10, h - 20, 15);
                both(h + 6, w - h - 124, 23, -1);
                trio(w - 60, h / 2, WHITE, 1);
                edge();
                break;
            case "lit":
                if (back) field(0.4f);
                if (!front) return;
                both(22, w - 150, 28, s.part);
                trio(w - 60, h / 2, WHITE, 1);
                break;
            case "pill": {
                if (back) fill(0, 0, w, h, 0xFF000000);
                if (!front) return;
                float r = Math.min(h / 2 - 9, w * 0.14f), cx = r + 9;
                c.save();
                c.clipPath(round(cx, h / 2, r - 5));
                picture(cx - r + 5, h / 2 - r + 5, 2 * r - 10, 2 * r - 10, 0.5f);
                c.restore();
                ring(cx, h / 2, r, 2.6f);
                both(cx * 2 + 4, w - cx * 2 - 138, 21, -1);
                bars(w - 108, h / 2, 6, 14, 6);
                glyph(w - 38, h / 2, 10, INK);
                play = new RectF(w - 76, 0, w, h);
                break;
            }
            default:
                if (back) {
                    come(0, 0, w, h, 0.45f);
                    across(w * 0.55f, 0, w * 0.45f, h, 0x00080A0C, 0x80080A0C);
                }
                if (!front) return;
                both(22, w - 150, 26, -1);
                trio(w - 60, h / 2, WHITE, 1);
                edge();
        }
    }

    /** The name on one line with the artist under it, in the middle. */
    private void both(float x, float width, float large, float lit) {
        Lines l = lay(s.title, width, large, 14, 1, 999);
        float t = (h - l.height - 17) / 2;
        name(s.title, x, t, width, large, 14, 1, 999, WHITE, lit, 0);
        who(x, t + l.height + 13, width, 12.5f, SOFT, false, true);
    }

    // ---- The camera's bar: only for the settings, a phone draws it itself (Island)

    private void bar() {
        fill(0, 0, w, h, 0xFF000000);
        float y = h / 2, side = h - 14, x = 7 + side / 2;
        circle(w / 2, y, 7, 0xFF17191E);
        String right = s.title;
        int ink = WHITE;
        switch (style) {
            case "title":
                thumb(9, 7, side, 8);
                break;
            case "ring":
                label(x + 2, y, side / 2 - 5);
                ring(x + 2, y, side / 2 - 1, 2.4f);
                right = time(s.part * s.length);
                break;
            case "glow":
                p.setColor(0xFF000000);
                p.setShader(new RadialGradient(x + 2, y, side * 0.72f, new int[] {s.look.vivid, s.look.vivid, s.look.vivid & 0xFFFFFF}, new float[] {0, 0.55f, 1}, Shader.TileMode.CLAMP));
                c.drawCircle(x + 2, y, side * 0.72f, p);
                p.setShader(null);
                label(x + 2, y, side / 2 - 4);
                ink = s.look.light;
                break;
            default:
                // The phone's own.
                thumb(9, 7, side, 8);
                bars(w - 41, y, 6, 9, 5);
                right = "";
        }
        write(14, bold, -0.01f);
        right = shorter(right, w / 2 - 28);
        line(right, w - 16 - p.measureText(right), y + 5, 14, bold, ink, w, false);
        stroke(1, 0x33FFFFFF);
        c.drawRoundRect(new RectF(0.5f, 0.5f, w - 0.5f, h - 0.5f), h / 2, h / 2, p);
        p.setStyle(Paint.Style.FILL);
    }

    // ---- The lock screens

    /** Keep the controls within reach. Give the rest to the cover and the words. */
    private void lock() {
        boolean whole = style.equals("whole") && s.look.cover != null;
        float tall = cut((h - 592) / 340);
        float rail = h - mix(169, 210, tall);
        if (back) {
            if (whole) {
                picture(0, 0, w, h, 0.46f);
                fill(0, 0, w, h, 0x24060709);
                shade(0, 0, w, h * 0.35f, new int[] {0xC2080A0C, 0x78080A0C, 0x00080A0C}, 0.48f);
                shade(0, h * 0.17f, w, h * 0.83f, new int[] {0x00080A0C, 0xB8080A0C, 0xFA080A0C}, 0.30f);
            } else {
                field(0.38f);
                foot(0.35f, 0.64f);
            }
            if (!front && !sung) return;
        }

        float z = mix(44, 66, tall);
        float y = Math.max(s.inset / k + 5, mix(32, 54, tall)) + z * 0.76f;
        if (front) clock(y, z);
        controls(rail, tall);
        along(rail);
        float top = y + 26, foot = rail - mix(21, 33, tall);
        if (s.look.cover == null && !style.equals("lit")) bare(top, foot, tall);
        else if (whole) whole(top, foot, tall);
        else if (style.equals("album")) album(top, foot, tall);
        else lit(top, foot, tall);
    }

    /** Without a cover, let the title take its place. */
    private void bare(float top, float foot, float tall) {
        boolean centered = style.equals("album"), lyrics = s.line != null;
        float width = w - 52, x = centered ? w / 2 : 26;
        float room = foot - top, label = lyrics ? room * 0.43f : room;
        float max = lyrics ? mix(32, 54, tall) : mix(56, 83, tall);
        if (front) {
            Lines title = lay(s.title, width, max, 18, lyrics ? 2 : 4, label - 55);
            float y = top + (label - title.height - 30) * (centered ? 0.48f : 0.67f);
            drawName(title, x, y, WHITE, -1, centered ? CENTER : 0);
            who(x, y + title.height + 24, width, mix(16, 20, tall), SOFT, centered, true);
        }
        if (lyrics) verse(x, top + label, foot, width, mix(25, 38, tall), mix(15, 20, tall), 1, centered ? CENTER : 0);
    }

    /** In Album a line change never moves the cover. */
    private void album(float top, float foot, float tall) {
        boolean lyrics = s.line != null;
        Lines l = lay(s.title, w - 44, lyrics ? mix(23, 29, tall) : 34, 16, lyrics ? 1 : 2, 78);
        float room = foot - top, label = l.height + 23;
        float words = lyrics ? mix(88, 132, tall) : 0;
        float gaps = lyrics ? 4 : 3;
        float side = Math.min(w - 56, room - label - words - gaps * mix(9, 21, tall));
        float gap = (room - side - label - words) / gaps;
        if (front) {
            tile((w - side) / 2, top + gap, side, Math.min(26, side * 0.11f));
            float y = top + gap * 2 + side;
            drawName(l, w / 2, y, WHITE, -1, CENTER);
            who(w / 2, y + l.height + 18, w - 48, 14.5f, SOFT, true, true);
        }
        if (lyrics) verse(w / 2, foot - words, foot, w - 44, mix(19, 25, tall), mix(13, 16, tall), 1, CENTER);
    }

    private void whole(float top, float foot, float tall) {
        float y = foot - 25;
        Lines l = lay(s.title, w - 52, s.line == null ? 44 : 30, 17, s.line == null ? 3 : 1, 142);
        if (front) {
            drawName(l, 26, y, WHITE, -1, UP);
            who(26, y + 21, w - 52, 15, SOFT, false, true);
        }
        if (s.line != null) {
            float end = y - l.height - mix(14, 30, tall);
            verse(26, Math.max(top, end - mix(142, 208, tall)), end, w - 52, mix(26, 36, tall), mix(15, 18, tall), 1, 0);
        }
    }

    /** Lit puts type first, including when a song comes without art or timed lyrics. */
    private void lit(float top, float foot, float tall) {
        boolean cover = s.look.cover != null;
        float room = foot - top;
        if (s.line == null) {
            float side = cover ? mix(86, 164, tall) : 0;
            Lines l = lay(s.title, w - 52, mix(65, 92, tall), 21, 5, room - side - 70);
            float y = top + Math.max(12, (room - side - l.height - 44) * 0.46f);
            if (front && cover) tile(26, y, side, side * 0.17f);
            y += side + (cover ? 27 : 0);
            if (front) who(26, y, w - 52, 16, SOFT, false, true);
            if (sung) drawName(l, 26, y + 14, WHITE, s.part, 0);
            return;
        }
        float side = cover ? mix(48, 90, tall) : 52;
        top += mix(15, 42, tall);
        if (front) {
            if (cover) tile(26, top, side, side * 0.22f);
            float x = cover ? side + 41 : 26;
            line(s.title, x, top + side / 2 - 3, mix(17, 22, tall), bold, WHITE, w - x - 26, false);
            who(x, top + side / 2 + 17, w - x - 26, 14, SOFT, false, true);
        }
        verse(26, top + side + 12, foot, w - 52, mix(35, 54, tall), mix(18, 26, tall), room < 385 ? 1 : 2, 0);
    }

    private void along(float y) {
        float m = 26;
        if (sung) {
            seek(m, w - m, y, WHITE, s.length > 0);
            if (s.length > 0) {
                line(time(s.part * s.length), m, y + 21, 12, medium, SOFT, 80, false);
                String all = time(s.length);
                write(12, medium, 0);
                line(all, w - m - p.measureText(all), y + 21, 12, medium, SOFT, 80, false);
            }
        }
        seek = new RectF(m, y - 22, w - m, y + 24);
    }

    private void controls(float rail, float tall) {
        float high = mix(52, 60, tall), y = h - mix(8, 15, tall) - high, mid = y + high / 2;
        float x = w - 40, step = mix(46, 52, tall);
        float button = (y + rail + 20) / 2, r = mix(27, 33, tall), dx = w * 0.246f;
        if (front) {
            p.setColor(0x1CFFFFFF);
            c.drawRoundRect(new RectF(16, y, w - 16, y + high), 19, 19, p);
            repeat(x, mid, 10, WHITE);
            shuffle(x - step, mid, 10, WHITE);
            heart(x - 2 * step, mid, 10, WHITE);
            if (s.next.isEmpty()) umbra(32, mid + 3, 0.55f, 9);
            else {
                float end = x - step * (s.liked > 0 ? 2 : 1) - 24;
                queue = new RectF(16, y, end, y + high);
                line(s.then, 32, mid - 7, 11, medium, 0xB3FFFFFF, end - 38, false);
                line(coming(end - 38, 13.5f), 32, mid + 11, 13.5f, bold, WHITE, end - 38, false);
            }
            skip(w / 2 - dx, button, 11, -1, WHITE);
            skip(w / 2 + dx, button, 11, 1, WHITE);
            previous = around(w / 2 - dx, button, 33, 30);
            next = around(w / 2 + dx, button, 33, 30);
            play = around(w / 2, button, r + 6, r + 6);
        }
        if (sung) {
            float pause = s.pause < 0 ? (s.playing ? 1 : 0) : s.pause;
            r *= 1 - 0.32f * pause * (1 - pause);
            circle(w / 2, button, r, INK);
            if (pause < 1) triangle(w / 2 + r * 0.07f, button, r * 0.4f, 1, faint(CANVAS, 1 - pause));
            if (pause > 0) pause(w / 2, button, r * 0.36f, faint(CANVAS, pause));
        }
    }

    /** All three lines share a fixed space, even with a long current line on a short phone. */
    private void verse(float x, float top, float bottom, float width, float large, float small, int rows, int how) {
        if (!sung) return;
        float gap = small * 0.55f, reserve = small * rows * 1.06f + gap;
        float room = bottom - top - 2 * reserve;
        int lines = Math.max(1, Math.min(4, (int) (room / 15)));
        boolean note = Words.NOTE.equals(s.line);
        Lines l = note ? null : lyricLines(width, large, 14, lines, room);
        float high = note ? Math.min(large, room) : l.height;
        float late = 1 - s.up, rise = late * late * (small + gap);
        float y = (top + bottom - high) / 2 + rise;
        c.save();
        c.clipRect(0, top - 3, w, bottom + 3);
        if (s.before != null) other(s.before, x, y - gap, width, small, rows, 0.54f - late * 0.22f, how | UP);
        if (note) note(x, y, high, how);
        else lyric(l, x, y, how);
        if (s.after != null) other(s.after, x, y + high + gap, width, small, rows, 0.54f * s.up, how);
        c.restore();
    }

    private void other(String text, float x, float y, float width, float size, int rows, float light, int how) {
        name(text, x, y, width, size, size * 0.86f, rows, 999, faint(WHITE, light), -1, how);
    }

    static String time(float secs) {
        int t = (int) secs;
        return t / 60 + ":" + (t % 60 < 10 ? "0" : "") + t % 60;
    }

    private void clock(float y, float z) {
        line(s.clock, w / 2, y, z, bold, WHITE, w, true);
        line(s.date, w / 2, y + 22, 13.5f, medium, 0xE0FFFFFF, w - 40, true);
    }

    // ---- The shadow of a press

    /** Him, `u` (0 to 1) of the way through what `kind` and `how` say, over everything `back` drew. */
    static void ghost(Bitmap to, int type, String style, float w, float h, float density, Song song, Poses poses, int kind, String how, float u) {
        Canvas canvas = new Canvas(to);
        canvas.scale(density, density);
        WidgetArt art = new WidgetArt(canvas, type, style, w, h, song, BACK);
        art.ghost(poses, kind, how, u);
    }

    /** The first and last pose of a way to come, as `ghost` below goes through them. */
    static int[] range(String how) {
        switch (how) {
            case "reach": return new int[] {15, 29};
            case "lean": case "light": return new int[] {5, 20};
            case "passing": return new int[] {16, 27};
            case "passes": return new int[] {3, 30};
            case "appears": return new int[] {20, 36};
            default: return new int[] {20, 43};
        }
    }

    private static float cut(float v) {
        return Math.max(0, Math.min(1, v));
    }

    private static float mix(float a, float b, float k) {
        return a + (b - a) * k;
    }

    private void ghost(Poses poses, int kind, String how, float u) {
        float a = cut(cut(u / 0.12f) * cut((1 - u) / 0.6f) * 1.5f), m = 1 - Math.abs(1 - 2 * u);
        // Dark letters on a bright ground need some of it to stay.
        if (style.equals("poster") && ink() != WHITE) a *= 0.45f;
        float pose = 20, cx = 0.455f, dark = 0.24f, aside = 0;
        switch (how) {
            case "reach": pose = mix(15, 29, m); dark += 0.5f * m; break;
            case "lean": pose = mix(20, 5, m); dark += 0.5f * m; break;
            case "passing": pose = mix(16, 27, u); aside = (kind == RETURN ? -1 : 1) * mix(1.1f, -1.1f, u); break;
            case "passes": pose = mix(3, 30, u); cx = mix(0.36f, 0.47f, u); break;
            case "light": pose = mix(20, 5, u); cx = mix(0.455f, 0.41f, u); dark += 0.3f; break;
            case "appears": pose = mix(36, 20, cut(u * 2)); break;
            case "gather": pose = mix(43, 20, u); break;
            default: pose = mix(20, 43, u);
        }
        if (a <= 0.004f) return;
        float x = 0, y = 0, gw = w, gh = h, r = Math.min(w, h) / 2 - 2;
        c.save();
        if (type == ECLIPSE) {
            float d = style.equals("cover") ? r - 9 : style.equals("vinyl") ? r * 0.67f : r - 0.7f;
            x = w / 2 - d;
            y = h / 2 - d;
            gw = gh = 2 * d;
            c.clipPath(round(w / 2, h / 2, d));
        } else if (type != LOCK) {
            c.clipPath(box(0.7f, 0.7f, w - 1.4f, h - 1.4f, corner() - 0.7f));
        }
        Bitmap him = poses.at(Math.max(0, Math.min(44, Math.round(pose))));
        if (him != null && s.look.cover != null) figure(him, x, y, gw, gh, cx, aside, a);
        p.setColor(faint(0xFF060709, dark * a));
        c.drawRect(new RectF(x, y, x + gw, y + gh), p);
        c.restore();
    }

    /** Reused on every frame of a press, separately on the launcher and lock screen threads. */
    private static final ThreadLocal<Bitmap[]> SMOKE = ThreadLocal.withInitial(() -> new Bitmap[2]);

    /** The cover, seen through his smoke: he himself is only where it's dark. */
    private void figure(Bitmap pose, float x, float y, float gw, float gh, float cx, float aside, float alpha) {
        float ratio = gw / gh;
        int iw = Math.max(8, Math.round(Math.min(300, gw * 0.9f))), ih = Math.max(8, Math.round(iw / ratio));
        Bitmap[] work = SMOKE.get();
        if (work[0] == null || work[0].getWidth() != iw || work[0].getHeight() != ih) {
            for (int i = 0; i < work.length; i++) work[i] = Bitmap.createBitmap(iw, ih, Bitmap.Config.ARGB_8888);
        }
        Bitmap light = work[0], clear = work[1];
        light.eraseColor(0);
        clear.eraseColor(0);
        Canvas a = new Canvas(light), b = new Canvas(clear);
        RectF all = new RectF(0, 0, iw, ih);
        float pw = pose.getWidth(), ph = pose.getHeight(), z = Math.max(iw / pw, ih / ph) * 1.02f, sw = iw / z, sh = ih / z;
        float cy = ratio > 3 ? 0.3f : ratio > 1.4f ? 0.34f : 0.45f;
        float sx = Math.max(0, Math.min(pw - sw, cx * pw - sw / 2)), sy = Math.max(0, Math.min(ph - sh, cy * ph - sh / 2));
        Rect part = new Rect(Math.round(sx), Math.round(sy), Math.round(sx + sw), Math.round(sy + sh));
        Rect cover = cropped(s.look.cover, ratio, 0.4f);
        Paint q = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        // His rim: the cover, brighter, through the smoke.
        q.setColorFilter(times(1.7f, 0));
        a.drawBitmap(s.look.cover, cover, all, q);
        q.setColorFilter(null);
        q.setXfermode(new PorterDuffXfermode(PorterDuff.Mode.MULTIPLY));
        a.drawBitmap(pose, part, all, q);
        // The cover as it is, dark only where he stands.
        q.setXfermode(null);
        q.setColorFilter(times(3.1f * 1.75f, -0.375f * 255));
        b.drawBitmap(pose, part, all, q);
        q.setColorFilter(null);
        q.setXfermode(new PorterDuffXfermode(PorterDuff.Mode.MULTIPLY));
        b.drawBitmap(s.look.cover, cover, all, q);
        q.setXfermode(null);
        q.setAlpha(204);
        a.drawBitmap(clear, null, all, q);
        if (aside != 0) {
            // Going by he has no edges.
            q.setAlpha(255);
            q.setXfermode(new PorterDuffXfermode(PorterDuff.Mode.DST_IN));
            q.setShader(new LinearGradient(0, 0, iw, 0, new int[] {0, 0xFF000000, 0xFF000000, 0}, new float[] {0, 0.34f, 0.66f, 1}, Shader.TileMode.CLAMP));
            a.drawRect(all, q);
        }
        RectF to = new RectF(x + aside * gw, y, x + aside * gw + gw, y + gh);
        p.setAlpha(Math.round(255 * alpha));
        c.drawBitmap(light, null, to, p);
        p.setAlpha(255);
    }

    private static ColorMatrixColorFilter times(float by, float more) {
        return new ColorMatrixColorFilter(new ColorMatrix(new float[] {by, 0, 0, 0, more, 0, by, 0, 0, more, 0, 0, by, 0, more, 0, 0, 0, 1, 0}));
    }

    // ---- The song's name

    private static final class Lines {
        float size, height;
        int first;
        boolean shortened;
        volatile List<Lines> pages;
        List<String> text = new ArrayList<>();
        float[] width;
    }

    /** The last ones laid out: a line that's sung is drawn many times over. */
    private static final Map<String, Lines> LAID = Collections.synchronizedMap(new LinkedHashMap<String, Lines>(32, 0.75f, true) {
        @Override
        protected boolean removeEldestEntry(Map.Entry<String, Lines> eldest) {
            return size() > 24;
        }
    });

    private void write(float size, Typeface face, float space) {
        p.setTypeface(face);
        p.setTextSize(size);
        p.setLetterSpacing(space);
    }

    private List<String> wrap(String[] words, float width) {
        List<String> l = new ArrayList<>();
        String a = "";
        for (String x : words) {
            String b = a.isEmpty() ? x : a + SPACE + x;
            if (!a.isEmpty() && p.measureText(b) > width) {
                l.add(a);
                a = x;
            } else {
                a = b;
            }
        }
        l.add(a);
        return l;
    }

    /** Drawn tight, letters need a little more than a space between two words. */
    private static final String SPACE = " \u200A";

    private boolean within(List<String> l, float width) {
        for (String x : l) if (p.measureText(x) > width) return false;
        return true;
    }

    /** The largest size the words fit at, in lines of about the same length. */
    private Lines lay(String text, float width, float max, float min, int rows, float room) {
        String key = width + " " + max + " " + min + " " + rows + " " + room + " " + text;
        Lines laid = LAID.get(key);
        if (laid == null) LAID.put(key, laid = fit(text, width, max, min, rows, room));
        return laid;
    }

    private Lines fit(String text, float width, float max, float min, int rows, float room) {
        String[] words = text.trim().split("\\s+");
        for (float z = max; ; z -= 1) {
            write(z, extra, -0.024f);
            List<String> l = wrap(words, width);
            boolean fits = l.size() <= rows && l.size() * z * 1.06f <= room && within(l, width);
            if (!fits && z > min) continue;
            boolean shortened = l.size() > rows || !within(l, width);
            if (l.size() > rows) {
                l = new ArrayList<>(l.subList(0, rows));
                l.set(rows - 1, l.get(rows - 1) + "\u2026");
            } else if (l.size() > 1) {
                for (float narrow = width - 3; narrow > width * 0.4f; narrow -= 3) {
                    List<String> m = wrap(words, narrow);
                    if (m.size() > l.size() || !within(m, narrow)) break;
                    l = m;
                }
            }
            Lines r = new Lines();
            r.shortened = shortened;
            r.size = z;
            r.height = l.size() * z * 1.06f;
            r.width = new float[l.size()];
            for (int i = 0; i < l.size(); i++) {
                String t = shorter(l.get(i), width);
                r.text.add(t);
                r.width[i] = p.measureText(t);
            }
            return r;
        }
    }

    /** A very long line still lights its last words. Turn a page when its first word starts. */
    private Lines lyricLines(float width, float max, float min, int rows, float room) {
        Lines l = lay(s.line, width, max, min, rows, room);
        if (!l.shortened) return l;
        if (l.pages == null) {
            write(l.size, extra, -0.024f);
            List<Lines> pages = new ArrayList<>();
            List<String> parts = new ArrayList<>();
            for (String word : s.line.split(" ")) {
                int start = 0;
                for (int i = 0; i < word.length();) {
                    int end = word.offsetByCodePoints(i, 1);
                    if (i > start && p.measureText(word.substring(start, end)) > width) {
                        parts.add(word.substring(start, i));
                        start = i;
                    }
                    i = end;
                }
                parts.add(word.substring(start));
            }
            List<String> wrapped = wrap(parts.toArray(new String[0]), width);
            int first = 0;
            for (int i = 0; i < wrapped.size(); i += rows) {
                String text = String.join(" ", wrapped.subList(i, Math.min(i + rows, wrapped.size()))).replace(SPACE, " ");
                Lines page = fit(text, width, l.size, l.size, rows, room);
                page.first = first;
                pages.add(page);
                first += letters(text);
            }
            l.pages = pages;
        }
        float at = letters(s.line) * s.sung;
        Lines shown = l.pages.get(0);
        for (Lines page : l.pages) if (page.first < at) shown = page;
        return shown;
    }

    private String shorter(String t, float width) {
        if (p.measureText(t) <= width) return t;
        t = t.replaceAll("\u2026$", "");
        while (t.length() > 1 && p.measureText(t + "\u2026") > width) t = t.substring(0, t.offsetByCodePoints(t.length(), -1)).trim();
        return t + "\u2026";
    }

    /** Writes it, its top at `y` or, with UP, its foot. `lit`: how much of it has light, -1 all. Where it ends. */
    private float name(String text, float x, float y, float width, float max, float min, int rows, float room, int ink, float lit, int how) {
        return drawName(lay(text, width, max, min, rows, room), x, y, ink, lit, how);
    }

    private float drawName(Lines r, float x, float y, int ink, float lit, int how) {
        if ((how & UP) != 0) y -= r.height;
        float z = r.size, all = 0, gone = 0;
        for (float n : r.width) all += n;
        write(z, extra, -0.024f);
        for (int i = 0; i < r.width.length; i++) {
            float n = r.width[i], base = y + z * 0.86f + i * z * 1.06f, left = (how & CENTER) != 0 ? x - n / 2 : x;
            float on = lit < 0 || n == 0 ? 1 : cut((all * lit - gone) / n);
            gone += n;
            if (on < 1) {
                p.setColor(faint(ink, 0.34f));
                c.drawText(r.text.get(i), left, base, p);
            }
            if (on <= 0) continue;
            p.setColor(ink);
            if (on >= 1) {
                c.drawText(r.text.get(i), left, base, p);
                continue;
            }
            float at = left + n * on;
            c.save();
            c.clipRect(left - 4, base - z * 1.2f, at, base + z * 0.5f);
            c.drawText(r.text.get(i), left, base, p);
            c.restore();
            if (plain) continue;
            p.setShader(new RadialGradient(at, base - z * 0.35f, z * 0.75f, new int[] {0x29FFFFFF, 0x00FFFFFF}, new float[] {0, 1}, Shader.TileMode.CLAMP));
            c.drawCircle(at, base - z * 0.35f, z * 0.75f, p);
            p.setShader(null);
        }
        p.setLetterSpacing(0);
        return y + r.height;
    }

    /** A line of the song's words, its sung letters lit: as `name`, but counted in letters, as they're timed. */
    private float lyric(Lines r, float x, float y, int how) {
        write(r.size, extra, -0.024f);
        if (pieces != null) {
            cut(r, x, y, how);
            return y + r.height;
        }
        float remaining = letters(s.line) * s.sung - r.first, all = 0, lit = 0;
        for (int i = 0; i < r.width.length; i++) {
            String row = r.text.get(i);
            int n = letters(row);
            all += r.width[i];
            if (remaining >= n) lit += r.width[i];
            else if (remaining > 0) lit += reach(row, remaining);
            remaining -= n;
        }
        return drawName(r, x, y, WHITE, s.sung >= 1 || all == 0 ? 1 : lit / all, how);
    }

    private void cut(Lines r, float x, float y, int how) {
        float all = letters(s.line), z = r.size, end = 0;
        for (String row : r.text) end += letters(row);
        p.setColor(WHITE);
        for (int k = 0; k + 1 < pieces.cuts.length; k++) {
            float from = all * pieces.cuts[k] - r.first, till = all * pieces.cuts[k + 1] - r.first;
            if (from >= end - 0.01f && k > 0) break;
            List<RectF> lit = new ArrayList<>();
            List<Float> soft = new ArrayList<>();
            for (int i = 0; i < r.width.length; i++) {
                String row = r.text.get(i);
                int n = letters(row);
                if (from < n && till > 0) {
                    float left = (how & CENTER) != 0 ? x - r.width[i] / 2 : x, base = y + z * 0.86f + i * z * 1.06f;
                    float a = from <= 0 ? -2 : reach(row, from), b = till >= n ? r.width[i] + 2 : reach(row, till);
                    lit.add(new RectF(left + a, base - z * 0.95f, left + b, base + z * 0.3f));
                    soft.add(till >= n ? 0 : Math.min(r.width[i] + 2 - b, Math.min(z * 0.6f, (b - a) * 0.8f)));
                }
                from -= n;
                till -= n;
            }
            piece(lit, soft, on -> {
                for (int i = 0; i < r.width.length; i++) on.drawText(r.text.get(i), (how & CENTER) != 0 ? x - r.width[i] / 2 : x, y + z * 0.86f + i * z * 1.06f, p);
            });
        }
        p.setLetterSpacing(0);
    }

    /** The app's own (src/ui/karaoke.rs), in a box of 24. */
    private static final Path BREAK = new Path();
    static {
        BREAK.addCircle(10, 17, 4, Path.Direction.CW);
        BREAK.addRect(12, 4, 14, 17, Path.Direction.CW);
        BREAK.addRoundRect(new RectF(12, 3, 18, 7), 1, 1, Path.Direction.CW);
    }

    /** Nobody sings: the note, `high` from its foot to its top, filled as far as the break has gone. Where it ends. */
    private float note(float x, float y, float high, int how) {
        float u = high / 18, left = ((how & CENTER) != 0 ? x - 6 * u : x) - 6 * u;
        java.util.function.Consumer<Canvas> draw = on -> {
            on.save();
            on.translate(left, y - 3 * u);
            on.scale(u, u);
            on.drawPath(BREAK, p);
            on.restore();
        };
        RectF box = new RectF(left + 6 * u, y, left + 18 * u, y + high);
        p.setColor(WHITE);
        if (pieces != null) {
            for (int k = 0; k + 1 < pieces.cuts.length; k++) piece(java.util.Collections.singletonList(new RectF(box.left, y + high * (1 - pieces.cuts[k + 1]), box.right, y + high * (1 - pieces.cuts[k]))), java.util.Collections.singletonList(0f), draw);
            return y + high;
        }
        p.setColor(faint(WHITE, 0.34f));
        draw.accept(c);
        p.setColor(WHITE);
        c.save();
        c.clipRect(box.left, y + high * (1 - cut(s.sung)), box.right, box.bottom);
        draw.accept(c);
        c.restore();
        return y + high;
    }

    private static int letters(String row) {
        int n = 0;
        for (int i = 0; i < row.length(); i++) if (!blank(row.charAt(i))) n++;
        return n;
    }

    private static boolean blank(char x) {
        return x == ' ' || x == '\u200A';
    }

    /** How wide the first `letters` of a row are. */
    private float reach(String row, float letters) {
        int i = 0;
        for (float n = letters; i < row.length(); i++) {
            if (blank(row.charAt(i))) continue;
            if (n < 1) {
                float from = p.measureText(row.substring(0, i));
                return from + (p.measureText(row.substring(0, i + 1)) - from) * n;
            }
            n--;
        }
        return p.measureText(row);
    }

    private void line(String t, float x, float base, float size, Typeface face, int color, float width, boolean middle) {
        write(size, face, face == bold ? -0.01f : 0);
        t = shorter(t, width);
        p.setColor(color);
        c.drawText(t, middle ? x - p.measureText(t) / 2 : x, base, p);
        p.setLetterSpacing(0);
    }

    /** The artist, and the album's name where all of it fits. */
    private void who(float x, float base, float width, float size, int color, boolean middle, boolean album) {
        String all = s.artist;
        if (album && !s.album.isEmpty() && !s.album.equals(s.title) && !s.artist.isEmpty()) {
            write(size, medium, 0);
            String more = s.artist + " \u2022 " + s.album;
            if (p.measureText(more) <= width) all = more;
        }
        line(all, x, base, size, medium, color, width, middle);
    }

    private void umbra(float x, float base, float alpha, float size) {
        write(size, extra, 0.2f);
        p.setColor(faint(WHITE, alpha));
        p.setShadowLayer(4, 0, 0, 0x99000000);
        c.drawText("UMBRA", x, base, p);
        p.clearShadowLayer();
        p.setLetterSpacing(0);
    }

    // ---- Buttons

    private static RectF around(float x, float y, float dx, float dy) {
        return new RectF(x - dx, y - dy, x + dx, y + dy);
    }

    private void trio(float m, float y, int ink, float z) {
        if (s.inactive) {
            glyph(m, y, 10 * z, ink);
            play = around(m, y, 26 * z, 24);
            return;
        }
        skip(m - 38 * z, y, 6.4f * z, -1, ink);
        glyph(m, y, 9 * z, ink);
        skip(m + 38 * z, y, 6.4f * z, 1, ink);
        previous = around(m - 41 * z, y, 22 * z, 24);
        play = around(m, y, 19 * z, 24);
        next = around(m + 41 * z, y, 22 * z, 24);
    }

    private void disc(float x, float y, float r, int color, int on) {
        circle(x, y, r, color);
        glyph(x, y, r * 0.36f, on);
        play = around(x, y, r + 8, r + 8);
    }

    private void glyph(float x, float y, float r, int color) {
        if (s.playing) pause(x, y, r, color);
        else triangle(x + r * 0.18f, y, r * 1.05f, 1, color);
    }

    private void pause(float x, float y, float r, int color) {
        p.setColor(color);
        c.drawRoundRect(new RectF(x - r * 0.95f, y - r, x - r * 0.28f, y + r), r * 0.22f, r * 0.22f, p);
        c.drawRoundRect(new RectF(x + r * 0.28f, y - r, x + r * 0.95f, y + r), r * 0.22f, r * 0.22f, p);
    }

    private void skip(float x, float y, float r, int way, int color) {
        triangle(x - way * r * 0.2f, y, r, way, color);
        float bar = x + way * r * 0.92f;
        c.drawRoundRect(new RectF(bar - r * 0.16f, y - r, bar + r * 0.16f, y + r), r * 0.14f, r * 0.14f, p);
    }

    /** The three small ones: with less light while they're off, and a dot under them while they're on. */
    private void small(float x, float y, float r, int color, boolean on) {
        stroke(r * 0.19f, on ? color : faint(color, 0.72f));
        p.setStrokeJoin(Paint.Join.ROUND);
        if (!on) return;
        p.setStyle(Paint.Style.FILL);
        circle(x, y + r * 1.75f, r * 0.19f, color);
        stroke(r * 0.19f, color);
    }

    private void heart(float x, float y, float r, int color) {
        if (s.liked == 0) return;
        Path t = new Path();
        t.moveTo(x, y + r * 0.92f);
        t.cubicTo(x - r * 0.62f, y + r * 0.4f, x - r, y + r * 0.08f, x - r, y - r * 0.3f);
        t.cubicTo(x - r, y - r * 0.62f, x - r * 0.76f, y - r * 0.85f, x - r * 0.48f, y - r * 0.85f);
        t.cubicTo(x - r * 0.28f, y - r * 0.85f, x - r * 0.1f, y - r * 0.74f, x, y - r * 0.55f);
        t.cubicTo(x + r * 0.1f, y - r * 0.74f, x + r * 0.28f, y - r * 0.85f, x + r * 0.48f, y - r * 0.85f);
        t.cubicTo(x + r * 0.76f, y - r * 0.85f, x + r, y - r * 0.62f, x + r, y - r * 0.3f);
        t.cubicTo(x + r, y + r * 0.08f, x + r * 0.62f, y + r * 0.4f, x, y + r * 0.92f);
        t.close();
        if (s.liked == 2) p.setColor(color);
        else {
            stroke(r * 0.19f, faint(color, 0.8f));
            p.setStrokeJoin(Paint.Join.ROUND);
        }
        c.drawPath(t, p);
        p.setStyle(Paint.Style.FILL);
        like = around(x, y, 23, 23);
    }

    private void shuffle(float x, float y, float r, int color) {
        small(x, y, r, color, s.shuffled);
        float a = r * 0.58f, e = r * 0.96f, q = r * 0.34f;
        Path t = new Path();
        for (int way = -1; way <= 1; way += 2) {
            t.moveTo(x - e, y - way * a);
            t.lineTo(x - e + r * 0.36f, y - way * a);
            t.cubicTo(x - r * 0.05f, y - way * a, x + r * 0.05f, y + way * a, x + r * 0.5f, y + way * a);
            t.lineTo(x + e, y + way * a);
            t.moveTo(x + e - q, y + way * a - q);
            t.lineTo(x + e, y + way * a);
            t.lineTo(x + e - q, y + way * a + q);
        }
        c.drawPath(t, p);
        p.setStyle(Paint.Style.FILL);
        shuffle = around(x, y, 23, 26);
    }

    private void repeat(float x, float y, float r, int color) {
        small(x, y, r, color, s.repeat > 0);
        float a = r * 0.62f, e = r * 0.96f, q = r * 0.34f;
        Path t = new Path();
        for (int way = -1; way <= 1; way += 2) {
            t.moveTo(x - way * e, y - way * r * 0.05f);
            t.cubicTo(x - way * e, y - way * a * 0.8f, x - way * e * 0.7f, y - way * a, x - way * e * 0.4f, y - way * a);
            t.lineTo(x + way * e, y - way * a);
            t.moveTo(x + way * (e - q), y - way * a - q);
            t.lineTo(x + way * e, y - way * a);
            t.lineTo(x + way * (e - q), y - way * a + q);
        }
        c.drawPath(t, p);
        p.setStyle(Paint.Style.FILL);
        if (s.repeat == 2) line("1", x, y + r * 0.36f, r * 0.98f, extra, color, 20, true);
        repeat = around(x, y, 23, 26);
    }

    /** So that a heart can be seen on any cover. */
    private void under(float x, float y) {
        if (s.liked > 0) circle(x, y + 0.5f, 16, 0x52000000);
    }

    private String coming(float width, float size) {
        write(size, bold, -0.01f);
        String both = s.next + " \u2022 " + s.by;
        return s.by.isEmpty() || p.measureText(both) > width ? s.next : both;
    }

    /** What comes after this song, in one line. */
    private void coming(float x, float base, float width, float size, int ink) {
        if (s.next.isEmpty()) return;
        write(size, medium, 0);
        float wide = p.measureText(s.then + "  ");
        line(s.then, x, base, size, medium, faint(ink, 0.6f), width, false);
        line(coming(width - wide, size), x + wide, base, size, bold, faint(ink, 0.85f), width - wide, false);
    }

    /** Where the song is and how long it takes, in one. */
    private void both(float x, float base) {
        if (s.length > 0) line(time(s.part * s.length) + " / " + time(s.length), x, base, 11.5f, medium, 0xB3FFFFFF, 120, false);
    }

    private void triangle(float x, float y, float r, int way, int color) {
        p.setColor(color);
        Path t = new Path();
        t.moveTo(x - way * r * 0.75f, y - r);
        t.lineTo(x + way * r * 0.9f, y);
        t.lineTo(x - way * r * 0.75f, y + r);
        t.close();
        c.drawPath(t, p);
    }

    private void seek(float x, float end, float y, int ink, boolean knob) {
        float at = mix(x, end, s.part);
        stroke(3, faint(ink, 0.28f));
        c.drawLine(x, y, end, y, p);
        stroke(3, ink);
        c.drawLine(x, y, at, y, p);
        p.setStyle(Paint.Style.FILL);
        if (knob) circle(at, y, 4.6f, ink);
        seek = new RectF(x, y - 18, end, y + 18);
    }

    private void edge() {
        fill(0, h - 3, w, h, 0x2EFFFFFF);
        fill(0, h - 3, w * s.part, h, WHITE);
    }

    private void ring(float x, float y, float r, float thick) {
        RectF all = around(x, y, r, r);
        stroke(thick, 0x33FFFFFF);
        c.drawArc(all, 0, 360, false, p);
        stroke(thick, WHITE);
        c.drawArc(all, -90, 360 * s.part, false, p);
        p.setStyle(Paint.Style.FILL);
    }

    private void bars(float x, float y, int n, float high, float step) {
        stroke(2.6f, blend(s.look.light, WHITE, 0.2f));
        for (int i = 0; i < n; i++) {
            double t = s.part * 90, v = 0.35 + 0.65 * Math.abs(Math.sin(i * 1.7 + t) * Math.cos(i * 0.6 + t * 0.7));
            float b = Math.max(1, high * (s.playing ? (float) v : 0.12f));
            c.drawLine(x + i * step, y - b, x + i * step, y + b, p);
        }
        p.setStyle(Paint.Style.FILL);
    }

    // ---- Grounds

    private int tint(float k) {
        return blend(s.look.dark, 0xFF0B0B0E, k);
    }

    private int ink() {
        int v = s.look.vivid;
        return Color.red(v) * 0.3f + Color.green(v) * 0.59f + Color.blue(v) * 0.11f > 120 ? 0xFF0C0C0F : WHITE;
    }

    private static int blend(int a, int b, float k) {
        return Color.rgb(Math.round(mix(Color.red(a), Color.red(b), k)), Math.round(mix(Color.green(a), Color.green(b), k)), Math.round(mix(Color.blue(a), Color.blue(b), k)));
    }

    private static int faint(int color, float alpha) {
        return Math.round(255 * cut(alpha)) << 24 | color & 0xFFFFFF;
    }

    /** Darker while it's paused. */
    private void dim(float by) {
        if (!s.playing) fill(0, 0, w, h, faint(0xFF060709, by));
    }

    /** Only the cover's colours; a pale one gets darker, so that white can be read on it. */
    private void field(float least) {
        if (s.look.soft == null) {
            shade(0, 0, w, h, 0xFF252739, 0xFF0C0D11);
            p.setShader(new RadialGradient(w * 0.2f, h * 0.32f, h * 0.59f, new int[] {0x66547390, 0x00547390}, new float[] {0, 1}, Shader.TileMode.CLAMP));
            c.drawRect(new RectF(0, 0, w, h), p);
            p.setShader(null);
            return;
        }
        float z = Math.max(w, h) * 1.2f;
        p.setColor(0xFF000000);
        c.drawBitmap(s.look.soft, null, new RectF((w - z) / 2, (h - z) / 2, (w + z) / 2, (h + z) / 2), p);
        fill(0, 0, w, h, faint(0xFF060709, Math.max(least, 1 - 62 / Math.max(1, s.look.lum)) + (s.playing ? 0 : 0.14f)));
    }

    private void come(float x, float y, float width, float height, float from) {
        int ground = tint(0.4f);
        fill(x, y, x + width, y + height, ground);
        float left = x + width * from, wide = width * (1 - from);
        picture(left, y, wide, height, 0.5f);
        across(left - 1, y, wide * 0.72f, height, ground, ground & 0xFFFFFF);
    }

    static Rect cropped(Bitmap b, float ratio, float high) {
        float bw = b.getWidth(), bh = b.getHeight(), pw = Math.min(bw, bh * ratio), ph = pw / ratio;
        float px = (bw - pw) / 2, py = (bh - ph) * high;
        return new Rect(Math.round(px), Math.round(py), Math.round(px + pw), Math.round(py + ph));
    }

    private void picture(float x, float y, float width, float height, float high) {
        RectF to = new RectF(x, y, x + width, y + height);
        if (s.look.cover == null) {
            shade(x, y, width, height, 0xFF2A2D36, 0xFF121419);
            return;
        }
        p.setColor(0xFF000000);
        c.drawBitmap(s.look.cover, cropped(s.look.cover, width / height, high), to, p);
    }

    private void thumb(float x, float y, float side, float r) {
        c.save();
        c.clipPath(box(x, y, side, side, r));
        picture(x, y, side, side, 0.5f);
        if (s.look.cover == null) note(x + side / 2, y + side / 2, side * 0.17f);
        c.restore();
    }

    /** Where a cover would be. */
    private void note(float x, float y, float r) {
        p.setColor(0x14FFFFFF);
        c.drawRect(new RectF(x - 9 * r, y - 9 * r, x + 9 * r, y + 9 * r), p);
        circle(x - r * 0.45f, y + r * 0.8f, r * 0.55f, 0xFFA3A6AF);
        stroke(r * 0.24f, 0xFFA3A6AF);
        c.drawLine(x - r * 0.02f, y + r * 0.68f, x - r * 0.02f, y - r * 1.2f, p);
        c.drawLine(x - r * 0.02f, y - r * 1.2f, x + r * 0.8f, y - r * 0.72f, p);
        p.setStyle(Paint.Style.FILL);
    }

    /** The album as it is: a picture of its own, with a shadow under it. */
    private void tile(float x, float y, float side, float r) {
        p.setColor(0xFF000000);
        p.setShadowLayer(side * 0.14f, 0, side * 0.06f, 0x99000000);
        c.drawRoundRect(new RectF(x, y, x + side, y + side), r, r, p);
        p.clearShadowLayer();
        thumb(x, y, side, r);
        if (!s.playing) {
            p.setColor(0x66060709);
            c.drawRoundRect(new RectF(x, y, x + side, y + side), r, r, p);
        }
        stroke(1, 0x29FFFFFF);
        c.drawRoundRect(new RectF(x + 0.5f, y + 0.5f, x + side - 0.5f, y + side - 0.5f), r, r, p);
        p.setStyle(Paint.Style.FILL);
    }

    /** The cover's colours alone, as `field` has them, small: whoever shows it spreads it out. */
    static Bitmap ground(Look look) {
        int n = 48;
        Bitmap to = Bitmap.createBitmap(n, n, Bitmap.Config.ARGB_8888);
        Canvas canvas = new Canvas(to);
        Paint p = new Paint(Paint.FILTER_BITMAP_FLAG);
        RectF all = new RectF(0, 0, n, n);
        if (look.soft == null) p.setShader(new LinearGradient(0, 0, 0, n, 0xFF2B2F3B, 0xFF14161C, Shader.TileMode.CLAMP));
        else {
            canvas.drawBitmap(look.soft, null, all, p);
            p.setColor(faint(0xFF060709, Math.max(0.52f, 1 - 58 / Math.max(1, look.lum))));
        }
        canvas.drawRect(all, p);
        return to;
    }

    /** The cover, `side` pixels wide, with round corners. */
    static Bitmap cover(Look look, int side, float r) {
        Bitmap to = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888);
        Song song = new Song();
        song.look = look;
        new WidgetArt(new Canvas(to), BAR, "title", SIZE[BAR][0], SIZE[BAR][1], song, ALL).thumb(0, 0, side, r);
        return to;
    }

    /** Dark from `from` of the height down, for what's written there; on a lock screen on under the phone's bar. */
    private void foot(float from, float a) {
        float top = h * from;
        p.setColor(0xFF000000);
        p.setShader(down(top, h - top, new int[] {0x00080A0C, faint(0xFF080A0C, a * 0.8f), faint(0xFF080A0C, a)}, 0.7f));
        c.drawRect(new RectF(0, top, w, type == LOCK ? h + 80 : h), p);
        p.setShader(null);
    }

    /** Of three colours, the second at `at` of the way: one piece, since two would show where they meet. */
    private void shade(float x, float y, float width, float height, int[] colours, float at) {
        p.setColor(0xFF000000);
        p.setShader(down(y, height, colours, at));
        c.drawRect(new RectF(x, y, x + width, y + height), p);
        p.setShader(null);
    }

    private static LinearGradient down(float y, float height, int[] colours, float at) {
        return new LinearGradient(0, y, 0, y + height, colours, new float[] {0, at, 1}, Shader.TileMode.CLAMP);
    }

    private void shade(float x, float y, float width, float height, int from, int to) {
        shade(x, y, width, height, new int[] {from, to, to}, 0.999f);
    }

    private void across(float x, float y, float width, float height, int from, int to) {
        p.setColor(0xFF000000);
        p.setShader(new LinearGradient(x, 0, x + width, 0, from, to, Shader.TileMode.CLAMP));
        c.drawRect(new RectF(x, y, x + width, y + height), p);
        p.setShader(null);
    }

    private void fill(float left, float top, float right, float bottom, int color) {
        p.setColor(color);
        c.drawRect(new RectF(left, top, right, bottom), p);
    }

    private void circle(float x, float y, float r, int color) {
        p.setColor(color);
        c.drawCircle(x, y, r, p);
    }

    private void stroke(float thick, int color) {
        p.setStyle(Paint.Style.STROKE);
        p.setStrokeWidth(thick);
        p.setStrokeCap(Paint.Cap.ROUND);
        p.setColor(color);
    }

    private static Path box(float x, float y, float width, float height, float r) {
        Path path = new Path();
        r = Math.min(r, Math.min(width, height) / 2);
        path.addRoundRect(new RectF(x, y, x + width, y + height), r, r, Path.Direction.CW);
        return path;
    }

    private static Path round(float x, float y, float r) {
        Path path = new Path();
        path.addCircle(x, y, r, Path.Direction.CW);
        return path;
    }
}
