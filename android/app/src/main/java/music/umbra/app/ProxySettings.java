package music.umbra.app;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.os.Build;
import java.net.InetSocketAddress;
import java.net.Proxy;
import java.net.ProxySelector;
import java.net.URI;
import java.net.URISyntaxException;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.concurrent.atomic.AtomicBoolean;

/** The system selector knows the current default network, its exclusions and PAC configuration. */
final class ProxySettings {
    private static final AtomicBoolean watching = new AtomicBoolean();

    private ProxySettings() {}

    /** Only the origin crosses JNI. No song path, credentials or signed query. */
    static byte[] select(byte[] origin) {
        if (watching.compareAndSet(false, true)) Bridge.UI.post(ProxySettings::watch);
        try {
            URI dest = new URI(new String(origin, StandardCharsets.UTF_8));
            ProxySelector selector = ProxySelector.getDefault();
            if (selector == null) return direct();
            List<Proxy> proxies = selector.select(dest);
            if (proxies == null || proxies.isEmpty()) return null;
            Proxy first = proxies.get(0);
            if (first.type() == Proxy.Type.DIRECT) return direct();
            if (!(first.address() instanceof InetSocketAddress)) return null;
            InetSocketAddress endpoint = (InetSocketAddress) first.address();
            String scheme;
            if (first.type() == Proxy.Type.HTTP) scheme = "http";
            else if (first.type() == Proxy.Type.SOCKS) scheme = "socks5h";
            else return null;
            URI chosen = new URI(scheme, null, endpoint.getHostString(), endpoint.getPort(), null, null, null);
            return chosen.toASCIIString().getBytes(StandardCharsets.UTF_8);
        } catch (RuntimeException | URISyntaxException ignored) {
            return null;
        }
    }

    private static byte[] direct() {
        return "DIRECT".getBytes(StandardCharsets.UTF_8);
    }

    /** Process lifetime, like the shared HTTP pool. No activity or request is retained. */
    private static void watch() {
        MainActivity activity = MainActivity.current;
        if (activity == null) {
            watching.set(false);
            return;
        }
        Context app = activity.getApplicationContext();
        IntentFilter filter = new IntentFilter(android.net.Proxy.PROXY_CHANGE_ACTION);
        BroadcastReceiver receiver = new BroadcastReceiver() {
            @Override
            public void onReceive(Context context, Intent event) {
                if (!isInitialStickyBroadcast()) Bridge.nativeProxyChanged();
            }
        };
        try {
            if (Build.VERSION.SDK_INT >= 33) app.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED);
            else app.registerReceiver(receiver, filter);
        } catch (RuntimeException ignored) {
            // Selection still runs for every new connection.
        }
    }
}
