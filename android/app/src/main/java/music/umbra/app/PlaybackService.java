package music.umbra.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.media.AudioAttributes;
import android.media.AudioDeviceCallback;
import android.media.AudioDeviceInfo;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;
import android.os.SystemClock;

/**
 * Keeps the music going with the screen off: in front of Android with the media notification,
 * the lock screen's and headphones' buttons, audio focus, and a pause when headphones come out.
 * The sound itself is made in Rust. Everything here runs on the main thread.
 */
public class PlaybackService extends Service {
    static final int PLAY = 0, PAUSE = 1, TOGGLE = 2, NEXT = 3, PREVIOUS = 4, SEEK = 5, FORWARD = 6, BACK = 7, LIKE = 8, SHUFFLE = 9, RESUME = 10, REPEAT = 11;
    /** The notification was swiped away. Not one of Rust's. */
    static final int AWAY = 100;
    /** On the card that asks: its X, and the card itself. */
    static final int CLOSE = 101, STAY = 102;
    // A system interruption affects only this listener, even in a shared room.
    private static final int INTERRUPT = 14, TRANSIENT = 15, GAINED = 16;
    private static final String CHANNEL = "playing";
    private static final int NOTE = 1;
    /** Paused for longer, it leaves the front, and the notification can be swiped away. */
    private static final long PATIENCE = 10 * 60 * 1000;
    /** How often the widgets are drawn again while they can be seen. */
    private static final long STEP = 5000;

    static volatile PlaybackService running;
    static volatile String title = "";
    static String artist = "", album = "";
    /** The song's cover and its colours. */
    static volatile WidgetArt.Look look = new WidgetArt.Look();
    private static Bitmap icon;
    private static String cover = "";
    /** Its words with their times: only for a widget or a lock screen that shows them. */
    private static Words words = Words.NONE;
    /** Where the song was when its player last said so, and how fast it goes. */
    private static long length, position;
    private static float speed = 1;
    private static int state;
    /** 0: it can't be liked, signed out. 1: it isn't. 2: it is. */
    static int liked;
    static boolean shuffled;
    /** 0: nothing. 1: all songs. 2: this one. */
    static int repeat;
    /** The song after this one, and who it's by; empty when none is known. */
    static String next = "", by = "";

    private MediaSession session;
    private PowerManager.WakeLock awake;
    private AudioFocusRequest focus;
    private boolean focused, front, promotedForPress, interactive, verse, widgets;
    /** The one notification there is: the media one, or in its place the one of the bar at the camera. */
    private int told;
    /** Another app has the sound for a moment only: the music goes on after. */
    private boolean goOn;

    static boolean lit() {
        return running != null && running.interactive;
    }

    static boolean playing() {
        return state == 2;
    }

    /** What a press has just asked for, until the player has done it: a button answers at once. */
    private static boolean asked;
    private static long askedUntil;

    static boolean seems() {
        return state != 0 && SystemClock.uptimeMillis() < askedUntil ? asked : playing();
    }

    private static final Runnable ANSWERED = () -> {
        if (asked != playing()) seen();
    };

    /**
     * Where the song is, in ms, as it's heard: always asked of the player, since counting on from
     * the last word on it goes wrong with every wait. A song that loads stays where it begins.
     */
    static long now() {
        long at = state == 0 ? -1 : Bridge.position();
        if (at >= 0) position = at;
        return position;
    }

    private static boolean loading() {
        return playing() && Bridge.position() < 0;
    }

    static float speed() {
        return playing() && !loading() ? speed : 0;
    }

    /** How far the song is, 0 to 1. */
    static float part() {
        return length > 0 ? Math.max(0, Math.min(1, now() / (float) length)) : 0;
    }

    static int seconds() {
        return (int) (length / 1000);
    }

    static long length() {
        return length;
    }

    /** What to light in a widget, including time on its way to the launcher. */
    static void widgetWords(WidgetArt.Song to, Words lyrics, long now, float rate) {
        long at = Words.atLauncher(now, rate);
        int i = lyrics.widget(at);
        light(to, lyrics, i, at, true);
        if (i < 0) return;
        to.at = now;
        to.when = SystemClock.uptimeMillis();
        to.rate = rate;
        to.plan = rate > 0 ? lyrics.plan(i, at, Widget.MOST) : null;
    }

    static int words(WidgetArt.Song to, long at) {
        int i = words.shown(at, Long.MAX_VALUE);
        if (i < 0) i = words.last();
        light(to, words, i, at, false);
        return i;
    }

    private static void light(WidgetArt.Song to, Words lyrics, int i, long at, boolean whole) {
        to.line = lyrics.line(i);
        to.before = i < 0 ? null : lyrics.line(lyrics.before(i));
        to.after = i < 0 ? null : lyrics.line(lyrics.after(i));
        to.sung = i < 0 ? 0 : lyrics.sung(i, at, whole);
    }

    static void widgetWords(WidgetArt.Song to) {
        if (!words.none() && state != 0) widgetWords(to, words, Bridge.position(), playing() && seems() ? speed : 0);
    }

    /** Whether a word fills up at `at`; else for how many ms nothing in them changes. */
    static long still(long at) {
        if (words.moves(at)) return 0;
        long next = words.next(at);
        return next < 0 ? Long.MAX_VALUE : next - at;
    }

    // ---- From Rust, through Bridge

    static void song(String newTitle, String newArtist, String newAlbum, String newCover, long newLength) {
        boolean another = !newTitle.equals(title) || !newArtist.equals(artist);
        // Metadata is followed by the new words and queue, even for two identically named tracks.
        words = Words.NONE;
        next = by = "";
        position = 0;
        title = newTitle;
        artist = newArtist;
        album = newAlbum;
        length = newLength;
        if (!newCover.equals(cover)) {
            cover = newCover;
            WidgetArt.Look here = Covers.get(cover);
            wear(here);
            if (here == null) Covers.want(cover);
        }
        seen();
        if (another) Widget.arrived();
    }

    /** A cover that was asked for is here, or can't be had. */
    static void covered(String from, WidgetArt.Look got) {
        if (!from.equals(cover)) return;
        wear(got);
        seen();
    }

    private static void wear(WidgetArt.Look newLook) {
        look = newLook != null ? newLook : new WidgetArt.Look();
        // The full artwork is for local drawing. Metadata and notification travel over Binder.
        // Square, as Umbra shows it: some phones stretch any other shape into their card.
        icon = look.cover;
        if (icon != null) {
            android.graphics.Rect part = WidgetArt.cropped(icon, 1, 0.5f);
            int side = Math.min(320, part.width());
            android.graphics.Matrix scale = new android.graphics.Matrix();
            scale.setScale(side / (float) part.width(), side / (float) part.height());
            icon = Bitmap.createBitmap(icon, part.left, part.top, part.width(), part.height(), scale, true);
        }
        Bridge.UI.removeCallbacks(KEEP);
        coverChanged = true;
        if (lit()) keepCover();
    }

    private static boolean coverChanged;

    static void keepCover() {
        Context context = Widget.context();
        if (!coverChanged || context == null || !Widget.placed(context)) return;
        Bridge.UI.removeCallbacks(KEEP);
        Bridge.UI.postDelayed(KEEP, 3000);
    }

    /** Kept for the widgets once it has stayed a moment. */
    private static final Runnable KEEP = () -> {
        Context context = Widget.context();
        if (context == null) return;
        coverChanged = false;
        Context app = context.getApplicationContext();
        Bitmap picture = look.cover;
        int of = cover.hashCode();
        Widget.LATER.execute(() -> Widget.rememberCover(app, picture, of));
    };

    /** Which cover it is, to tell the one kept from another song's. */
    static int covering() {
        return cover.hashCode();
    }

    /** The song's words (`Words`); empty without. */
    static void lines(String all) {
        if (all.isEmpty() && words.none()) return;
        words = all.isEmpty() ? Words.NONE : new Words(all);
        LockActivity.update();
        sing();
        if (running != null && running.interactive && running.verse && (!playing() || words.none())) Widget.sing(running, words, 0);
    }

    static void marks(int newLiked, boolean newShuffled) {
        if (liked == newLiked && shuffled == newShuffled) return;
        liked = newLiked;
        shuffled = newShuffled;
        seen();
    }

    /** What is repeated, and what comes next. */
    static void coming(int newRepeat, String newNext, String newBy) {
        if (repeat == newRepeat && next.equals(newNext) && by.equals(newBy)) return;
        repeat = newRepeat;
        next = newNext;
        by = newBy;
        seen();
    }

    /** Like, shuffle or repeat was pressed: it shows at once, and Rust says how it is when it's done. */
    private static void mark(int what) {
        if (what == LIKE && liked == 0) return;
        if (what == LIKE) liked = 3 - liked;
        else if (what == SHUFFLE) shuffled = !shuffled;
        else repeat = (repeat + 1) % 3;
        moved(what, what == REPEAT ? repeat : 0);
        seen();
    }

    static void tempo(float newSpeed) {
        if (speed == newSpeed || newSpeed <= 0) return;
        speed = newSpeed;
        LockActivity.update();
        if (running != null) running.show();
        sing();
    }

    /** What there is to see of the music has changed: the notification, and the widgets. */
    private static void seen() {
        if (running != null) running.show();
        LockActivity.update();
        Context context = Widget.context();
        if (context == null) return;
        Widget.remember(context);
        Widget.update(context);
        sing();
    }

    static void playback(int newState, long at) {
        boolean changed = state != newState;
        state = newState;
        if (changed) {
            askedUntil = 0;
            Bridge.UI.removeCallbacks(ANSWERED);
        }
        if (playing() && changed) {
            PAUSED.played();
            Headset.cancel();
        } else if (state == 1 && changed) paused();
        position = at;
        if (state == 0) {
            stop();
        } else if (running != null) {
            if (changed) {
                running.changed();
                seen();
                Widget.arrived();
            } else {
                // A seek or a correction of the clock doesn't change the verse widget's artwork.
                running.show();
                LockActivity.update();
                if (running.interactive && !MainActivity.visible) {
                    if (running.widgets) Widget.progress(running);
                    if (playing()) sing();
                    else if (running.verse) Widget.sing(running, words, 0);
                }
            }
        } else if (playing() && Bridge.ready) {
            MainActivity screen = MainActivity.current;
            if (screen == null) {
                refused();
                return;
            }
            try {
                screen.startForegroundService(new Intent(screen, PlaybackService.class));
            } catch (RuntimeException e) {
                android.util.Log.w("umbra", "no playback service: " + e);
                refused();
            }
        }
    }

    private static void refused() {
        if (playing()) Bridge.media(PAUSE, 0);
        stop();
    }

    static void stop() {
        state = 0;
        PAUSED.played();
        Headset.cancel();
        Bridge.UI.removeCallbacks(KEEP);
        LockActivity.close();
        if (running != null) running.stopSelf();
    }

    // ---- The service

    @Override
    public void onCreate() {
        super.onCreate();
        running = this;
        session = new MediaSession(this, "umbra");
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { pressed(PLAY); }
            // From the system's card or a watch. A headset's come as keys, below.
            @Override public void onPause() {
                paused();
                pressed(PAUSE);
            }
            @Override public void onStop() {
                paused();
                press(PAUSE, 0);
            }
            @Override public void onSkipToNext() { pressed(NEXT); }
            @Override public void onSkipToPrevious() { pressed(PREVIOUS); }
            @Override public void onSeekTo(long at) { press(SEEK, at); }
            @Override public void onFastForward() { press(FORWARD, 10_000); }
            @Override public void onRewind() { press(BACK, 10_000); }
            @Override public boolean onMediaButtonEvent(Intent intent) {
                android.view.KeyEvent key = Headset.of(intent);
                return key == null || Headset.key(key) || super.onMediaButtonEvent(intent);
            }
            @Override public void onCustomAction(String name, android.os.Bundle extras) { mark(name.equals("like") ? LIKE : SHUFFLE); }
        }, Bridge.UI);
        session.setSessionActivity(PendingIntent.getActivity(this, 0,
            new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE));

        // Pressed when this player has gone, it's still Umbra that is asked, not the app used before it.
        if (Build.VERSION.SDK_INT >= 31) session.setMediaButtonBroadcastReceiver(new android.content.ComponentName(this, Headset.class));
        else session.setMediaButtonReceiver(PendingIntent.getBroadcast(this, 50, new Intent(Intent.ACTION_MEDIA_BUTTON).setClass(this, Headset.class), 0));

        NotificationChannel channel = new NotificationChannel(CHANNEL, getString(R.string.channel_playing), NotificationManager.IMPORTANCE_LOW);
        channel.setShowBadge(false);
        getSystemService(NotificationManager.class).createNotificationChannel(channel);

        awake = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "umbra:playing");
        awake.setReferenceCounted(false);
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
            .setOnAudioFocusChangeListener(this::focusChanged, Bridge.UI)
            .build();
        IntentFilter heard = new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
        heard.addAction(Intent.ACTION_SCREEN_ON);
        heard.addAction(Intent.ACTION_SCREEN_OFF);
        heard.addAction(Intent.ACTION_USER_PRESENT);
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(buttons, heard, RECEIVER_NOT_EXPORTED);
        else registerReceiver(buttons, heard, null, null);
        getSystemService(AudioManager.class).registerAudioDeviceCallback(devices, Bridge.UI);
        PreviewFocus.unwatch(MainActivity.current);
        PreviewFocus.release(true);
        // Already here: stopped before `onStartCommand` it would count as never having come, a crash.
        toFront();
        if (front && Bridge.ready && state != 0) {
            Island.can(this);
            surfaces();
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        // Android wants to see it in front whenever it was asked for, even if the song has
        // stopped again by now. The widgets hear of it here, too: it was only just asked for.
        if (!front || !Bridge.ready || state == 0) {
            stopSelf();
            return START_NOT_STICKY;
        }
        if (interactive) keepCover();
        seen();
        changed();
        return START_NOT_STICKY;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    /** Swiped off the list of recent apps: music plays on, silence ends the app unless headphones are on. */
    @Override
    public void onTaskRemoved(Intent root) {
        if (!stays()) {
            stop();
            Widget.asleep(this);
            Bridge.quit();
        }
    }

    @Override
    public void onDestroy() {
        running = null;
        Bridge.wantWords(false);
        Bridge.UI.removeCallbacks(KEEP);
        // Who paused it is kept: headphones may bring it back without this service.
        Headset.cancel();
        LockActivity.close();
        Widget.dark();
        getSystemService(AudioManager.class).unregisterAudioDeviceCallback(devices);
        Bridge.UI.removeCallbacks(tell);
        Bridge.UI.removeCallbacks(unused);
        Bridge.UI.removeCallbacks(stepBack);
        Bridge.UI.removeCallbacks(step);
        Bridge.UI.removeCallbacks(sing);
        Bridge.UI.removeCallbacks(begin);
        unregisterReceiver(buttons);
        if (PreviewFocus.holds(this)) PreviewFocus.interrupt();
        else letFocusGo();
        PreviewFocus.watch(MainActivity.current);
        if (awake.isHeld()) awake.release();
        session.release();
        stopForeground(STOP_FOREGROUND_REMOVE);
        Island.end(this);
        // Left there as it stepped back: its buttons would do nothing now.
        getSystemService(NotificationManager.class).cancel(NOTE);
        super.onDestroy();
        // A song that began while this one was on its way out gets a service of its own.
        if (playing()) playback(state, position);
        else if (Bridge.ready && MainActivity.current != null) Widget.update(this);
    }

    /** A button of a widget's, the lock screen's, the notification's or a headset's. */
    static void pressed(int what) {
        if (what == LIKE || what == SHUFFLE || what == REPEAT) {
            mark(what);
            return;
        }
        if (what == AWAY || what == CLOSE) {
            if (running == null) return;
            // Xiaomi's own player only goes aside for a swipe while it plays, and has an X there.
            if (what == AWAY && playing() && running.barred() && !Island.asks()) Island.aside(running);
            else running.away();
            return;
        }
        Island.stay();
        if (what == STAY) {
            if (running != null) Island.update(running);
            return;
        }
        Context context = Widget.context();
        boolean now = seems(), plays = what == TOGGLE ? !now : what == PLAY || what != PAUSE && now;
        if (state != 0 && plays != now) {
            asked = plays;
            askedUntil = SystemClock.uptimeMillis() + 1500;
            Bridge.UI.removeCallbacks(ANSWERED);
            Bridge.UI.postDelayed(ANSWERED, 1550);
        }
        boolean stops = playing() && (what == PAUSE || what == TOGGLE);
        if (context != null) Widget.pressed(context, what == NEXT ? WidgetArt.SKIP : what == PREVIOUS ? WidgetArt.RETURN : stops ? WidgetArt.PAUSE : -1);
        if (running != null) running.press(what, 0);
        else Bridge.media(what, 0);
        if (plays != now) seen();
    }

    private boolean gone;

    /** As a phone's own player goes: the music stops with it, and with the music it's back. */
    private void away() {
        if (playing()) {
            paused();
            Bridge.media(PAUSE, 0);
        }
        gone = true;
        Island.stay();
        Bridge.UI.removeCallbacks(tell);
        stopForeground(STOP_FOREGROUND_REMOVE);
        front = false;
        told = 0;
        Island.end(this);
    }

    /** So many ms on or back in the song, or what else a press says with a number. */
    static void moved(int way, long by) {
        if (running != null) running.press(way, by);
        else Bridge.media(way, by);
    }

    /** Umbra's lock screen: on to there, 0 to 1. */
    static void sought(float to) {
        if (running != null && length > 0) running.press(SEEK, (long) (to * length));
    }

    /** Recheck the launcher when it changes, never on every word. */
    static void surfaces() {
        PlaybackService service = running;
        if (service == null) return;
        service.interactive = service.getSystemService(PowerManager.class).isInteractive();
        service.verse = service.interactive && Widget.sings(service);
        service.widgets = service.interactive && Widget.hasProgress(service, service.verse);
        boolean lock = service.interactive && Looks.get(service).style[WidgetArt.LOCK] != null && LockActivity.allowed(service);
        Bridge.wantWords(service.verse || lock);
        service.timers();
    }

    private void timers() {
        Bridge.UI.removeCallbacks(step);
        Bridge.UI.removeCallbacks(begin);
        Bridge.UI.removeCallbacks(sing);
        if (!interactive || !playing()) return;
        if (widgets && !MainActivity.visible || Island.stands(this)) Bridge.UI.postDelayed(step, STEP);
        if (loading()) Bridge.UI.postDelayed(begin, 200);
        sing.run();
    }

    /** Progress for the card and the other widgets. Verse has its own schedule. */
    private final Runnable step = new Runnable() {
        @Override
        public void run() {
            if (!playing() || !interactive) return;
            if (widgets && !MainActivity.visible) Widget.progress(PlaybackService.this);
            Island.update(PlaybackService.this);
            if (widgets && !MainActivity.visible || Island.stands(PlaybackService.this)) Bridge.UI.postDelayed(this, STEP);
        }
    };

    static void sing() {
        if (running != null) running.sing.run();
    }

    private final Runnable sing = new Runnable() {
        @Override
        public void run() {
            Bridge.UI.removeCallbacks(this);
            if (!interactive || !verse || !playing() || !seems() || MainActivity.visible || words.none()) return;
            long at = Bridge.position();
            if (at < 0) return; // begin restarts us on the first sound.
            Widget.sing(PlaybackService.this, words, speed);
            long wait = words.waitFor(at, speed);
            // Media.sync can omit a short seek, even back from the final word.
            Bridge.UI.postDelayed(this, wait < 0 ? STEP : Math.min(STEP, Math.max(80, wait)));
        }
    };

    /** A new song stands still in the phone's own player until it's heard. */
    private final Runnable begin = new Runnable() {
        @Override
        public void run() {
            if (!interactive || !playing()) return;
            if (loading()) Bridge.UI.postDelayed(this, 200);
            else {
                show();
                sing.run();
                LockActivity.update();
            }
        }
    };

    private void press(int what, long ms) {
        if (what <= PREVIOUS) Headset.cancel();
        if (!playing() && (what == PLAY || what == TOGGLE || what == NEXT || what == PREVIOUS)) {
            if (!front) promotedForPress = true;
            if (!gainFocus()) return;
            // A press on an empty queue may never bring a playback update.
            Bridge.UI.removeCallbacks(unused);
            Bridge.UI.postDelayed(unused, 10_000);
        } else if (what == PAUSE && !playing()) letFocusGo();
        Bridge.media(what, ms);
        // The words go there with it.
        if (interactive && verse && playing() && (what == SEEK || what == FORWARD || what == BACK)) {
            Bridge.UI.removeCallbacks(sing);
            Bridge.UI.postDelayed(sing, 120);
        }
    }

    /** Longer than this, even with headphones on, nobody comes back to it. */
    private static final long LONGEST = 2 * 60 * 60 * 1000;
    private long quietSince;

    /** A connected pair of headphones or car. Prefer the buds when several outputs are present. */
    static AudioDeviceInfo headphones(Context context) {
        AudioDeviceInfo found = null;
        for (AudioDeviceInfo to : context.getSystemService(AudioManager.class).getDevices(AudioManager.GET_DEVICES_OUTPUTS)) {
            switch (to.getType()) {
                case android.media.AudioDeviceInfo.TYPE_BLUETOOTH_A2DP:
                case android.media.AudioDeviceInfo.TYPE_BLE_HEADSET:
                case android.media.AudioDeviceInfo.TYPE_WIRED_HEADSET:
                case android.media.AudioDeviceInfo.TYPE_WIRED_HEADPHONES:
                case android.media.AudioDeviceInfo.TYPE_USB_HEADSET:
                case android.media.AudioDeviceInfo.TYPE_USB_DEVICE:
                case android.media.AudioDeviceInfo.TYPE_HEARING_AID:
                    if (Headset.buds(to)) return to;
                    if (found == null || bluetooth(to) && !bluetooth(found)) found = to;
                    break;
                default:
            }
        }
        return found;
    }

    private static final Paused PAUSED = new Paused();

    /** The Bluetooth headphones music goes to, 0 without. */
    private static int wireless(Context context) {
        AudioDeviceInfo output = headphones(context);
        return output != null && bluetooth(output) ? output.getId() : 0;
    }

    private static boolean bluetooth(AudioDeviceInfo output) {
        return output.getType() == AudioDeviceInfo.TYPE_BLUETOOTH_A2DP || output.getType() == AudioDeviceInfo.TYPE_BLE_HEADSET;
    }

    /** The listener paused it, here or on headphones. */
    static void paused() {
        PAUSED.pause(SystemClock.elapsedRealtime());
    }

    /** Whether "pause" from headphones means play now. During a call it never does. */
    static boolean meansPlay(boolean knows) {
        Context context = Widget.context();
        int output = context == null || state != 1 ? 0 : wireless(context);
        return output != 0 && context.getSystemService(AudioManager.class).getMode() == AudioManager.MODE_NORMAL
            && PAUSED.press(SystemClock.elapsedRealtime(), output, knows);
    }

    /** The same a moment later, when our own sound has surely ended: nor while another app is heard. */
    static boolean mayResume() {
        Context context = Widget.context();
        if (context == null || state != 1 || !PAUSED.still(wireless(context))) return false;
        AudioManager audio = context.getSystemService(AudioManager.class);
        return audio.getMode() == AudioManager.MODE_NORMAL && !audio.isMusicActive();
    }

    /** Whether Umbra goes on without its screen: it plays, or headphones may ask for more. */
    static boolean stays() {
        return playing() || running != null && state != 0 && (running.goOn || headphones(running) != null);
    }

    /** For a moment, while it's worked out what a press means. */
    static void stayAwake() {
        if (playing()) return;
        if (running != null) {
            running.awake.acquire(1000);
            return;
        }
        // Its service has gone: long enough for another to begin.
        Context context = Widget.context();
        if (context == null) return;
        if (pressing == null) pressing = context.getApplicationContext().getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "umbra:press");
        pressing.setReferenceCounted(false);
        pressing.acquire(4000);
    }

    private static PowerManager.WakeLock pressing;

    private final Runnable stepBack = this::stepBack;

    private void stepBack() {
        if (playing()) return;
        if (stays() && SystemClock.elapsedRealtime() - quietSince < LONGEST) {
            Bridge.UI.postDelayed(stepBack, LONGEST - (SystemClock.elapsedRealtime() - quietSince));
            return;
        }
        if (MainActivity.current == null) {
            // Silent and swiped away: nothing to stay for.
            stop();
            Widget.asleep(this);
            Bridge.quit();
            return;
        }
        stopForeground(STOP_FOREGROUND_DETACH);
        front = false;
    }

    /** Playing began or ended. */
    private void changed() {
        Bridge.UI.removeCallbacks(stepBack);
        Bridge.UI.removeCallbacks(unused);
        timers();
        if (playing()) {
            promotedForPress = goOn = false;
            if (gainFocus()) awake.acquire();
        } else {
            quietSince = SystemClock.elapsedRealtime();
            if (awake.isHeld()) awake.release();
            if (!goOn && !PreviewFocus.holds(this)) letFocusGo();
            Bridge.UI.postDelayed(stepBack, PATIENCE);
        }
    }

    private final Runnable unused = () -> {
        if (running == this && !playing() && !goOn && !PreviewFocus.holds(this)) letFocusGo();
    };

    private boolean gainFocus() {
        if (!front) toFront();
        if (!front) return false;
        if (!askFocus()) interrupt();
        return focused;
    }

    private boolean askFocus() {
        if (focused) return true;
        AudioManager audio = getSystemService(AudioManager.class);
        try {
            focused = audio.getMode() == AudioManager.MODE_NORMAL && audio.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
        } catch (RuntimeException denied) {
            focused = false;
        }
        return focused;
    }

    private void letFocusGo() {
        Bridge.UI.removeCallbacks(unused);
        if (focused || goOn) getSystemService(AudioManager.class).abandonAudioFocusRequest(focus);
        focused = goOn = false;
        if (promotedForPress && front && !playing()) {
            stopForeground(STOP_FOREGROUND_DETACH);
            front = false;
        }
        promotedForPress = false;
    }

    private void interrupt() {
        PAUSED.halt(SystemClock.elapsedRealtime());
        Headset.cancel();
        LockActivity.close();
        if (PreviewFocus.holds(this)) PreviewFocus.interrupt();
        letFocusGo();
        Bridge.media(INTERRUPT, 0);
    }

    /** A preview heard while Umbra is on screen borrows the song's focus. It needs no notification. */
    boolean previewFocus() {
        return askFocus();
    }

    void endPreviewFocus() {
        letFocusGo();
    }

    /** A call or a voice message: the focus stays asked for, and the music goes on when it's back. */
    private void standBy() {
        PAUSED.halt(SystemClock.elapsedRealtime());
        Headset.cancel();
        LockActivity.close();
        focused = false;
        goOn = true;
        Bridge.media(TRANSIENT, 0);
    }

    private void focusChanged(int change) {
        if (running != this) return;
        if (change == AudioManager.AUDIOFOCUS_GAIN) {
            focused = true;
            boolean again = goOn && state == 1;
            goOn = false;
            if (again) Bridge.media(GAINED, 0);
            else if (!playing() && !PreviewFocus.holds(this)) letFocusGo();
        } else if (change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT && !PreviewFocus.holds(this) && (goOn || playing())) standBy();
        else if (change == AudioManager.AUDIOFOCUS_LOSS || change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) interrupt();
        else if (change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK) {
            LockActivity.close();
            if (PreviewFocus.holds(this)) PreviewFocus.interrupt();
        }
    }

    private final AudioDeviceCallback devices = new AudioDeviceCallback() {
        /** The first call only lists what is connected already. */
        private boolean listed;

        @Override public void onAudioDevicesAdded(AudioDeviceInfo[] come) {
            if (listed) for (AudioDeviceInfo output : come) if (output.isSink()) PAUSED.moved(SystemClock.elapsedRealtime());
            listed = true;
        }

        @Override public void onAudioDevicesRemoved(AudioDeviceInfo[] gone) {
            if (running != PlaybackService.this) return;
            for (AudioDeviceInfo output : gone) {
                if (!output.isSink()) continue;
                PAUSED.moved(SystemClock.elapsedRealtime());
                if (headphones(PlaybackService.this) == null) Headset.cancel();
            }
            if (state == 1 && front && !stays()) {
                Bridge.UI.removeCallbacks(stepBack);
                Bridge.UI.postDelayed(stepBack, Math.max(0, PATIENCE - (SystemClock.elapsedRealtime() - quietSince)));
            }
        }
    };

    private final BroadcastReceiver buttons = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            switch (String.valueOf(intent.getAction())) {
                case AudioManager.ACTION_AUDIO_BECOMING_NOISY:
                    interrupt();
                    break;
                case Intent.ACTION_SCREEN_ON:
                    surfaces();
                    keepCover();
                    show();
                    Widget.update(context);
                    LockActivity.update();
                    // Nothing to stand over.
                    if (!getSystemService(android.app.KeyguardManager.class).isKeyguardLocked()) LockActivity.close();
                    break;
                case Intent.ACTION_SCREEN_OFF:
                    interactive = false;
                    Bridge.wantWords(false);
                    Bridge.UI.removeCallbacks(KEEP);
                    timers();
                    Widget.dark();
                    Island.dark();
                    LockActivity.dark();
                    if (playing()) LockActivity.open(context);
                    else LockActivity.close();
                    break;
                case Intent.ACTION_USER_PRESENT:
                    LockActivity.close();
                    break;
            }
        }
    };

    // ---- What is seen of it

    void show() {
        MediaMetadata.Builder song = new MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, title)
            .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
            .putString(MediaMetadata.METADATA_KEY_ALBUM, album);
        if (length > 0) song.putLong(MediaMetadata.METADATA_KEY_DURATION, length);
        if (icon != null) song.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, icon);
        session.setMetadata(song.build());
        PlaybackState.Builder now = new PlaybackState.Builder()
            .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE
                | PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_SEEK_TO
                | PlaybackState.ACTION_FAST_FORWARD | PlaybackState.ACTION_REWIND | PlaybackState.ACTION_STOP)
            .setState(playing() ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED, now(), speed(), SystemClock.elapsedRealtime());
        Bridge.UI.removeCallbacks(begin);
        if (interactive && loading()) Bridge.UI.postDelayed(begin, 200);
        // Android 13 and later take the player's buttons from here, not from the notification.
        now.addCustomAction("shuffle", getString(R.string.shuffle), shuffled ? R.drawable.ic_shuffle_on : R.drawable.ic_shuffle);
        if (liked > 0) now.addCustomAction("like", getString(liked == 2 ? R.string.unlike : R.string.like), liked == 2 ? R.drawable.ic_heart_full : R.drawable.ic_heart);
        session.setPlaybackState(now.build());
        session.setActive(true);
        Bridge.UI.removeCallbacks(tell);
        Bridge.UI.postDelayed(tell, 40);
    }

    /** A new song comes in several pieces. Android drops notifications that follow too fast, the last one too. */
    private final Runnable tell = () -> {
        if (running != this || state == 0 || gone && !playing()) return;
        int id = barred() ? Island.NOTE : NOTE;
        if (id != told) {
            if (front) toFront();
            else post(id);
        } else if (id == NOTE) getSystemService(NotificationManager.class).notify(NOTE, note());
        else Island.update(this);
    };

    private boolean barred() {
        return !title.isEmpty() && Island.stands(this);
    }

    static boolean behind(int id) {
        return running != null && running.told == id;
    }

    private void post(int id) {
        Notification note = id == NOTE ? note() : Island.make(this, true);
        if (note == null) return;
        NotificationManager notes = getSystemService(NotificationManager.class);
        notes.notify(id, note);
        if (told != 0) notes.cancel(told);
        told = id;
    }

    private void toFront() {
        try {
            Notification note = barred() ? Island.make(this, true) : null;
            int id = note == null ? NOTE : Island.NOTE;
            if (note == null) note = note();
            if (Build.VERSION.SDK_INT >= 29) startForeground(id, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
            else startForeground(id, note);
            if (told != 0 && told != id) getSystemService(NotificationManager.class).cancel(told);
            told = id;
            front = true;
            gone = false;
        } catch (RuntimeException e) {
            android.util.Log.w("umbra", "not in front: " + e);
            // A press while it's paused stays without effect, and may be tried again.
            if (state != 1) refused();
        }
    }

    private Notification note() {
        Notification.Builder note = new Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_note)
            .setContentTitle(title.isEmpty() ? getString(R.string.app_name) : title)
            .setContentText(artist)
            .setLargeIcon(icon)
            .setContentIntent(session.getController().getSessionActivity())
            .setDeleteIntent(Widget.press(this, 90, AWAY))
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setCategory(Notification.CATEGORY_TRANSPORT)
            .setOngoing(playing())
            .setShowWhen(false)
            .addAction(action(android.R.drawable.ic_media_previous, R.string.previous, PREVIOUS))
            .addAction(playing() ? action(android.R.drawable.ic_media_pause, R.string.pause, PAUSE) : action(android.R.drawable.ic_media_play, R.string.play, PLAY))
            .addAction(action(android.R.drawable.ic_media_next, R.string.next, NEXT))
            .addAction(action(shuffled ? R.drawable.ic_shuffle_on : R.drawable.ic_shuffle, R.string.shuffle, SHUFFLE))
            .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0, 1, 2));
        if (liked > 0) note.addAction(action(liked == 2 ? R.drawable.ic_heart_full : R.drawable.ic_heart, liked == 2 ? R.string.unlike : R.string.like, LIKE));
        if (Build.VERSION.SDK_INT >= 31) note.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        return note.build();
    }

    private Notification.Action action(int icon, int name, int what) {
        PendingIntent press = Widget.press(this, 100 + what, what);
        return new Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource(this, icon), getString(name), press).build();
    }
}
