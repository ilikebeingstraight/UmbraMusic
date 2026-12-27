package music.umbra.app;

import android.content.Context;
import android.os.Environment;
import java.io.File;
import org.json.JSONArray;

/** Volumes that can hold real, seekable files in Umbra's own Music directory. */
final class DownloadFolder {
    private DownloadFolder() {}

    static String volumes() {
        JSONArray found = new JSONArray();
        Context context = Widget.context();
        if (context == null) return found.toString();
        File[] dirs;
        try {
            dirs = context.getApplicationContext().getExternalFilesDirs(Environment.DIRECTORY_MUSIC);
        } catch (RuntimeException unavailable) {
            return found.toString();
        }
        for (File dir : dirs) {
            if (dir == null) continue;
            try {
                if (!Environment.MEDIA_MOUNTED.equals(Environment.getExternalStorageState(dir)) || !dir.canWrite()) continue;
                File target = new File(dir, "Umbra");
                if (target.exists() && !(target.isDirectory() && target.canWrite())) continue;
                found.put(new JSONArray().put(target.getAbsolutePath()).put(Environment.isExternalStorageRemovable(dir)).put(dir.getUsableSpace()));
            } catch (RuntimeException detached) {
                // A card can go away between asking for the directory and checking it.
            }
        }
        return found.toString();
    }
}
