package music.umbra.app;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.MediaMetadataRetriever;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * The covers of the song that plays and the two beside it, with their colours: fetched ahead, so
 * that a press shows the next song with its cover at once. On the main thread but for the fetching.
 */
final class Covers {
    private static final int SIDE = 512, KEEP = 5;
    private static final int MAX_BYTES = 16 * 1024 * 1024, MAX_PIXELS = 4096 * 4096;
    private static final ExecutorService FETCH = Executors.newFixedThreadPool(2);
    private static final Map<String, WidgetArt.Look> HERE = new LinkedHashMap<String, WidgetArt.Look>(8, 0.75f, true) {
        @Override
        protected boolean removeEldestEntry(Map.Entry<String, WidgetArt.Look> oldest) {
            return size() > KEEP;
        }
    };
    private static final java.util.Set<String> COMING = new java.util.HashSet<>();

    private Covers() {}

    static WidgetArt.Look get(String from) {
        return HERE.get(from);
    }

    /** Tells `PlaybackService.covered` once it's here, or can't be had; not when it was here already. */
    static void want(String from) {
        if (from.isEmpty() || HERE.containsKey(from) || !COMING.add(from)) return;
        FETCH.execute(() -> {
            WidgetArt.Look look = null;
            try {
                Bitmap cover = load(from);
                if (cover != null) look = WidgetArt.Look.of(cover);
            } catch (RuntimeException | OutOfMemoryError e) {
                android.util.Log.w("umbra", "no cover: " + e.getClass().getSimpleName());
            }
            WidgetArt.Look got = look;
            Bridge.UI.post(() -> {
                COMING.remove(from);
                if (got != null) HERE.put(from, got);
                PlaybackService.covered(from, got);
            });
        });
    }

    private static String askedFor;
    private static WidgetArt.Look got = new WidgetArt.Look();
    private static long askedAt;

    /** For the settings' pictures, all of one song: waits for it. Not on the main thread. */
    static synchronized WidgetArt.Look now(String from) {
        long now = android.os.SystemClock.elapsedRealtime();
        if (from.equals(askedFor) && (got.cover != null || now - askedAt < 20_000)) return got;
        askedFor = from;
        askedAt = now;
        got = new WidgetArt.Look();
        try {
            Bitmap cover = load(from);
            if (cover != null) got = WidgetArt.Look.of(cover);
        } catch (RuntimeException | OutOfMemoryError e) {
            android.util.Log.w("umbra", "no cover: " + e.getClass().getSimpleName());
        }
        return got;
    }

    /** No larger than it's shown. `from`: where to look, one after another, a line each. */
    private static Bitmap load(String from) {
        for (String one : from.split("\n")) {
            if (one.isEmpty()) continue;
            try {
                Bitmap cover = one.startsWith("https://") ? fetch(one) : one.endsWith(".jpg") ? local(Paths.get(one)) : inside(one);
                if (cover != null) return cover;
            } catch (IOException | RuntimeException e) {
                // A missing file or failed download still leaves the next source.
            }
        }
        return null;
    }

    private static Bitmap local(Path path) throws IOException {
        if (Files.size(path) > MAX_BYTES) return null;
        try (InputStream in = Files.newInputStream(path)) {
            return read(in);
        }
    }

    /** The one a downloaded song carries: there without internet. */
    private static Bitmap inside(String song) {
        MediaMetadataRetriever file = new MediaMetadataRetriever();
        byte[] picture;
        try {
            file.setDataSource(song);
            picture = file.getEmbeddedPicture();
        } finally {
            try {
                file.release();
            } catch (IOException | RuntimeException e) {
                // Done with it either way.
            }
        }
        return picture == null ? null : small(picture, picture.length);
    }

    private static Bitmap small(byte[] bytes, int length) {
        if (length <= 0 || length > MAX_BYTES) return null;
        BitmapFactory.Options size = new BitmapFactory.Options();
        size.inJustDecodeBounds = true;
        BitmapFactory.decodeByteArray(bytes, 0, length, size);
        if (size.outWidth <= 0 || size.outHeight <= 0 || (long) size.outWidth * size.outHeight > MAX_PIXELS) return null;
        BitmapFactory.Options small = new BitmapFactory.Options();
        small.inSampleSize = Math.max(1, Integer.highestOneBit(Math.max(1, Math.max(size.outWidth, size.outHeight) / SIDE)));
        return BitmapFactory.decodeByteArray(bytes, 0, length, small);
    }

    private static Bitmap fetch(String url) throws IOException {
        HttpURLConnection to = (HttpURLConnection) new URL(url).openConnection();
        to.setConnectTimeout(10_000);
        to.setReadTimeout(15_000);
        try {
            if (to.getResponseCode() / 100 != 2 || to.getContentLengthLong() > MAX_BYTES) return null;
            try (InputStream in = to.getInputStream()) {
                return read(in);
            }
        } finally {
            to.disconnect();
        }
    }

    /** Decode in place instead of keeping a second copy of the complete file. */
    private static final class Picture extends ByteArrayOutputStream {
        Picture() {
            super(1 << 14);
        }

        Bitmap decode() {
            return small(buf, count);
        }
    }

    private static Bitmap read(InputStream in) throws IOException {
        Picture all = new Picture();
        byte[] part = new byte[1 << 14];
        long start = android.os.SystemClock.elapsedRealtime();
        for (int n; (n = in.read(part)) != -1; ) {
            if (n > MAX_BYTES - all.size() || android.os.SystemClock.elapsedRealtime() - start > 30_000) return null;
            all.write(part, 0, n);
        }
        return all.decode();
    }
}
