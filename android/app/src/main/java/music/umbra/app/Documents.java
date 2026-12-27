package music.umbra.app;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Intent;
import android.content.res.AssetFileDescriptor;
import android.database.Cursor;
import android.net.Uri;
import android.os.CancellationSignal;
import android.provider.OpenableColumns;
import android.webkit.MimeTypeMap;
import android.widget.Toast;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.Locale;
import java.util.Set;

/** One Android picker. Only copies in the app's cache cross the bridge. */
final class Documents {
    private static final long MB = 1024L * 1024;
    private static final int COUNT = 100;
    private static final int OK = 0, CANCELED = 1, ERROR = 2, RETRY = 3;
    private static Documents active;
    private static int next;

    private final long turn;
    private final String kind, warning, retry;
    private final boolean many, save;
    private final File source;
    private final CancellationSignal signal = new CancellationSignal();
    private final int request = 0x5000 + (next++ & 0x0fff);
    private MainActivity owner;
    private AlertDialog choice;
    private boolean copying;
    private volatile boolean stopped;
    private volatile AssetFileDescriptor stream;

    private Documents(MainActivity screen, long turn, String kind, boolean many, String source, String warning, String retry) {
        this.turn = turn;
        this.kind = kind;
        this.save = kind.equals("save");
        this.many = many && !save;
        this.source = new File(source);
        this.warning = warning;
        this.retry = retry;
        owner = screen;
    }

    /** Not every phone has a files app. */
    static boolean available(MainActivity screen) {
        try {
            Intent any = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*");
            return any.resolveActivity(screen.getPackageManager()) != null;
        } catch (RuntimeException unavailable) {
            return false;
        }
    }

    static void open(long turn, String kind, boolean many, String source, String name, String warning, String retry) {
        MainActivity screen = MainActivity.current;
        if (active != null || screen == null || !MainActivity.visible || screen.isFinishing() || screen.isDestroyed()) {
            Bridge.nativeDocuments(turn, ERROR, "");
            return;
        }
        Documents asking = new Documents(screen, turn, kind, many, source, warning, retry);
        active = asking;
        try {
            Intent intent = new Intent(asking.save ? Intent.ACTION_CREATE_DOCUMENT : Intent.ACTION_OPEN_DOCUMENT);
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            if (asking.save) {
                intent.setType(exportType(name)).putExtra(Intent.EXTRA_TITLE, clean(name));
            } else {
                intent.setType("*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, many);
                // Providers often know only that a lyrics, font or settings file is binary.
                if (kind.equals("picture")) {
                    intent.putExtra(Intent.EXTRA_MIME_TYPES, new String[] {"image/jpeg", "image/png", "image/webp"});
                } else if (kind.equals("audio")) {
                    intent.putExtra(Intent.EXTRA_MIME_TYPES, new String[] {"audio/*", "application/ogg", "application/x-ms-wma"});
                }
            }
            screen.startActivityForResult(intent, asking.request);
        } catch (RuntimeException unavailable) {
            asking.answer(ERROR, "");
        }
    }

    private static String exportType(String name) {
        String lower = name.toLowerCase(Locale.ROOT);
        if (lower.endsWith(".json")) return "application/json";
        if (lower.endsWith(".csv")) return "text/csv";
        if (lower.endsWith(".jsonl")) return "application/x-ndjson";
        return "text/plain";
    }

    // These run on the main thread. The activity normally stops while the picker is up.
    static boolean result(MainActivity screen, int request, int code, Intent data) {
        Documents asking = active;
        if (asking == null || asking.owner != screen || request != asking.request || asking.copying) return false;
        if (code != Activity.RESULT_OK || data == null) {
            asking.answer(code == Activity.RESULT_CANCELED ? CANCELED : ERROR, "");
            return true;
        }
        try {
            Set<Uri> uris = new LinkedHashSet<>();
            ClipData items = data.getClipData();
            if (items == null) {
                uris.add(data.getData());
            } else {
                if (items.getItemCount() > COUNT) throw new IOException();
                for (int i = 0; i < items.getItemCount(); ++i) uris.add(items.getItemAt(i).getUri());
            }
            if (uris.isEmpty() || (!asking.many && uris.size() != 1)) throw new IOException();
            for (Uri uri : uris) {
                if (uri == null || !"content".equals(uri.getScheme())) throw new IOException();
            }
            ContentResolver resolver = screen.getApplicationContext().getContentResolver();
            File cache = new File(screen.getCacheDir(), "umbra-documents");
            asking.copying = true;
            new Thread(() -> asking.copy(resolver, cache, uris), "umbra-documents").start();
        } catch (IOException | RuntimeException | OutOfMemoryError badResult) {
            asking.failed();
        }
        return true;
    }

    static void lost(MainActivity screen) {
        if (active != null && active.owner == screen) active.stop();
    }

    static void cancel(long turn) {
        if (active != null && active.turn == turn) active.stop();
    }

    private void stop() {
        stopped = true;
        if (copying && choice == null) {
            // A cloud provider's cancel call can itself block.
            try {
                new Thread(() -> {
                    try { signal.cancel(); } catch (RuntimeException gone) {}
                    AssetFileDescriptor open = stream;
                    if (open != null) {
                        if (save) abort(open);
                        try { open.close(); } catch (IOException | RuntimeException gone) {}
                    }
                }, "umbra-cancel").start();
            } catch (RuntimeException | OutOfMemoryError unavailable) {
                // transfer() checks stopped at every buffer.
            }
        } else if (!copying) {
            try { owner.finishActivity(request); } catch (RuntimeException gone) {}
        }
        if (save && copying) {
            warn();
            answer(ERROR, "");
        } else {
            answer(CANCELED, "");
        }
    }

    private void warn() {
        try {
            Toast.makeText(owner.getApplicationContext(), save ? warning : owner.getString(R.string.document_failed), Toast.LENGTH_LONG).show();
        } catch (RuntimeException unavailable) {}
    }

    private void failed() {
        if (active != this) return;
        if (!save) {
            answer(ERROR, "");
            return;
        }
        // The returned URI might already belong to the listener. Never delete
        // it. Only a new picker turn may write the same staged snapshot again.
        if (owner == MainActivity.current && MainActivity.visible && !owner.isFinishing() && !owner.isDestroyed()) {
            try {
                choice = new AlertDialog.Builder(owner)
                    .setMessage(warning)
                    .setPositiveButton(retry, (dialog, button) -> answer(RETRY, ""))
                    .setNegativeButton(android.R.string.cancel, (dialog, button) -> answer(CANCELED, ""))
                    .setOnCancelListener(dialog -> answer(CANCELED, ""))
                    .show();
                return;
            } catch (RuntimeException unavailable) {}
        }
        warn();
        answer(ERROR, "");
    }

    private void answer(int status, String text) {
        if (active != this) return;
        active = null;
        if (choice != null) {
            try { choice.dismiss(); } catch (RuntimeException gone) {}
            choice = null;
        }
        if (status == ERROR && !save) warn();
        owner = null;
        Bridge.nativeDocuments(turn, status, text);
    }

    private void copy(ContentResolver resolver, File cache, Set<Uri> uris) {
        ArrayList<File> made = new ArrayList<>();
        ArrayList<String> paths = new ArrayList<>();
        try {
            File staging = save ? source.getParentFile() : source;
            if (staging == null || !staging.isDirectory() || !cache.getCanonicalFile().equals(staging.getCanonicalFile().getParentFile())) throw new IOException();
            if (save) {
                if (stopped || !source.isFile() || !staging.getCanonicalFile().equals(source.getCanonicalFile().getParentFile())) throw new IOException();
                export(resolver, uris.iterator().next());
            } else {
                long remaining = 1024 * MB;
                long perFile = kind.equals("audio") ? 300 * MB : kind.equals("lyrics") || kind.equals("json") ? 4 * MB : 32 * MB;
                for (Uri uri : uris) {
                    if (stopped) throw new IOException();
                    File file = unique(source, displayName(resolver, uri));
                    made.add(file);
                    long room = Math.min(remaining, perFile);
                    try (AssetFileDescriptor fd = resolver.openAssetFileDescriptor(uri, "r", signal)) {
                        stream = fd;
                        if (fd == null || fd.getLength() > room || stopped) throw new IOException();
                        try (InputStream in = fd.createInputStream(); OutputStream out = new FileOutputStream(file)) {
                            long size = transfer(in, out, room);
                            if (fd.getLength() > 0 && size != fd.getLength()) throw new IOException();
                            remaining -= size;
                        }
                    }
                    paths.add(file.getAbsolutePath());
                }
            }
            if (stopped) throw new IOException();
            String result = String.join("\n", paths);
            Bridge.UI.post(() -> answer(OK, result));
        } catch (IOException | RuntimeException failed) {
            for (File file : made) file.delete();
            Bridge.UI.post(this::failed);
        } finally {
            stream = null;
        }
    }

    private static void abort(AssetFileDescriptor fd) {
        try {
            fd.getParcelFileDescriptor().closeWithError("Incomplete export");
        } catch (IOException | RuntimeException gone) {}
    }

    private void export(ContentResolver resolver, Uri uri) throws IOException {
        // Some providers return a URI for an existing file even for CREATE_DOCUMENT.
        try (Cursor row = resolver.query(uri, new String[] {OpenableColumns.SIZE}, null, null, null, signal)) {
            if (row != null && row.moveToFirst() && !row.isNull(0) && row.getLong(0) > 0) throw new IOException();
        }
        if (stopped) throw new IOException();
        long length = source.length();
        try (InputStream in = new FileInputStream(source);
             AssetFileDescriptor fd = resolver.openAssetFileDescriptor(uri, "w", signal)) {
            if (fd == null) throw new IOException();
            stream = fd;
            try {
                if (stopped || fd.getLength() > 0) throw new IOException();
                OutputStream out = fd.createOutputStream();
                if (transfer(in, out, length) != length || stopped) throw new IOException();
                out.flush();
                out.close();
            } catch (IOException | RuntimeException failed) {
                // Signal failure to a reliable pipe before an ordinary close
                // could be interpreted as a complete cloud upload.
                abort(fd);
                throw failed;
            }
        }
    }

    private long transfer(InputStream in, OutputStream out, long limit) throws IOException {
        long total = 0;
        byte[] buf = new byte[65536];
        for (int n; (n = in.read(buf)) != -1;) {
            if (stopped || n == 0 || n > limit - total) throw new IOException();
            out.write(buf, 0, n);
            total += n;
        }
        return total;
    }

    private String displayName(ContentResolver resolver, Uri uri) {
        String name = "";
        try (Cursor row = resolver.query(uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null, signal)) {
            if (row != null && row.moveToFirst() && !row.isNull(0)) name = row.getString(0);
        } catch (RuntimeException missing) {
            signal.throwIfCanceled();
        }
        name = clean(name);
        if (name.indexOf('.') < 0) {
            String ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(resolver.getType(uri));
            if (ext != null && ext.matches("[a-zA-Z0-9]{1,10}")) name += "." + ext;
        }
        return name;
    }

    /** A provider's label is never a path. Keep the extension even on a very long title. */
    private static String clean(String name) {
        String safe = name.replaceAll("[\\p{Cc}\\p{Cf}\\p{Cs}\\p{Zl}\\p{Zp}/\\\\:*?\"<>|]", "_").trim().replaceFirst("^\\.+", "");
        if (safe.isEmpty()) return "Umbra";
        if (safe.codePointCount(0, safe.length()) <= 54) return safe;
        int dot = safe.lastIndexOf('.');
        String extension = dot > 0 && safe.substring(dot + 1).matches("[a-zA-Z0-9]{1,10}") ? safe.substring(dot) : "";
        return safe.substring(0, safe.offsetByCodePoints(0, 54 - extension.length())) + extension;
    }

    private static File unique(File dir, String name) throws IOException {
        int dot = name.lastIndexOf('.');
        if (dot < 0) dot = name.length();
        for (int n = 1; n <= COUNT; n++) {
            String proposed = n == 1 ? name : name.substring(0, dot) + " (" + n + ")" + name.substring(dot);
            File file = new File(dir, proposed);
            if (file.createNewFile()) return file;
        }
        throw new IOException();
    }
}
