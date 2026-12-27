package music.umbra.app;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;

/** Snapshot the default route while artwork can be visible. Unknown routes stay off. */
final class CoverNetwork extends ConnectivityManager.NetworkCallback {
    private final ConnectivityManager manager;
    private boolean watching;
    private Network current;

    CoverNetwork(Context context) {
        manager = context.getSystemService(ConnectivityManager.class);
        publish(null);
        if (manager == null) return;
        try {
            manager.registerDefaultNetworkCallback(this, Bridge.UI);
            watching = true;
        } catch (RuntimeException unavailable) {
            // A restricted profile or exhausted callback quota must not grant data access.
        }
    }

    private static void publish(NetworkCapabilities caps) {
        boolean online = caps != null && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
                && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED);
        Bridge.nativeNetwork(online, !online || !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED));
    }

    @Override public void onAvailable(Network network) {
        if (!watching) return;
        current = network;
        publish(null);
    }

    @Override public void onCapabilitiesChanged(Network network, NetworkCapabilities caps) {
        if (watching && network.equals(current)) publish(caps);
    }

    @Override public void onLost(Network network) {
        if (watching && network.equals(current)) {
            current = null;
            publish(null);
        }
    }

    void stop() {
        if (!watching) return;
        watching = false;
        manager.unregisterNetworkCallback(this);
    }
}
