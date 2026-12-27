package music.umbra.app;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.webkit.CookieManager;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * The service's own sign-in page. Done once it has reached the service's home with the cookie
 * of a signed-in session. Clear the page's cookies before handing the result to Rust.
 */
public class LoginActivity extends Activity {
    static final int COOKIES = 0, CLOSED = 1, FAILED = 2;
    private static final int TEXT = 0xFFF4F5F8, QUIET = 0xFFC6CAD2, CANVAS = 0xFF0A0B0E;
    private boolean answered;
    private WebView page;
    private View progress;
    private AlertDialog browser;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        if (saved != null || !Bridge.ready) {
            // Brought back by Android after it ended the page, or the whole app: nobody waits for
            // it any more, and Rust may not even be there.
            answered = true;
            clear(null);
            finish();
            return;
        }
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        String start = getIntent().getStringExtra("start");
        String home = host(getIntent().getStringExtra("home"));
        boolean spotify = "open.spotify.com".equals(home);
        if ((!spotify && !"music.youtube.com".equals(home))
                || !(spotify ? "accounts.spotify.com" : "accounts.google.com").equals(host(start))
                || !(spotify ? home : "www.youtube.com").equals(host(getIntent().getStringExtra("cookiesOf")))) {
            answer(CLOSED, null);
            return;
        }
        try {
            page = new WebView(this);
            setup(start, home, spotify);
        } catch (RuntimeException e) {
            answer(FAILED, getString(R.string.login_unavailable));
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    private void setup(String start, String home, boolean spotify) {
        float dp = getResources().getDisplayMetrics().density;
        LinearLayout all = new LinearLayout(this);
        all.setOrientation(LinearLayout.VERTICAL);
        all.setBackgroundColor(CANVAS);

        LinearLayout bar = new LinearLayout(this);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        TextView close = word("\u2715", 20, TEXT);
        close.setGravity(Gravity.CENTER);
        close.setContentDescription(getString(R.string.close));
        close.setOnClickListener(view -> finish());
        bar.addView(close, new LinearLayout.LayoutParams((int) (56 * dp), (int) (56 * dp)));
        TextView title = word(getIntent().getStringExtra("title"), 17, TEXT);
        title.setEllipsize(TextUtils.TruncateAt.END);
        TextView origin = word(host(start), 13, QUIET);
        LinearLayout heading = new LinearLayout(this);
        heading.setOrientation(LinearLayout.VERTICAL);
        heading.addView(title);
        heading.addView(origin);
        bar.addView(heading, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1));
        all.addView(bar);

        progress = new View(this);
        progress.setBackgroundColor(TEXT);
        progress.setPivotX(0);
        progress.setScaleX(0);
        all.addView(progress, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, Math.round(2 * dp)));
        all.addView(page, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1));
        all.setOnApplyWindowInsetsListener((view, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                Insets edges = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                view.setPadding(edges.left, edges.top, edges.right, edges.bottom);
                return WindowInsets.CONSUMED;
            }
            view.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(), insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            return insets.consumeSystemWindowInsets();
        });
        if (Build.VERSION.SDK_INT >= 30) getWindow().setDecorFitsSystemWindows(false);
        setContentView(all);
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::back);
        }
        CookieManager.getInstance().setAcceptCookie(true);
        CookieManager.getInstance().setAcceptThirdPartyCookies(page, true);
        WebSettings settings = page.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        page.setWebChromeClient(new WebChromeClient() {
            @Override
            public void onProgressChanged(WebView view, int percent) {
                progress.setScaleX(percent >= 100 ? 0 : percent / 100f);
            }
        });
        page.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest to) {
                Uri url = to.getUrl();
                if (!"https".equals(url.getScheme())) return true;
                if (!to.isForMainFrame()) return false;
                String destination = host(url.toString());
                if (allowed(destination, spotify)) return false;
                if (!destination.isEmpty() && to.hasGesture() && !to.isRedirect() && "GET".equals(to.getMethod())) {
                    offerBrowser(url, destination);
                }
                return true;
            }

            @Override
            public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest to) {
                // POST skips shouldOverrideUrlLoading. This callback runs off the UI thread.
                if (to.isForMainFrame() && !allowed(host(to.getUrl().toString()), spotify)) {
                    return new WebResourceResponse("text/plain", "UTF-8", null);
                }
                return null;
            }

            private void at(WebView view, String url) {
                if (view != page || answered || isFinishing() || isDestroyed()) return;
                String destination = host(url);
                if (!allowed(destination, spotify)) {
                    answer(CLOSED, null);
                    return;
                }
                origin.setText(destination);
                if (home.equals(destination) && home.equals(host(view.getUrl()))) look();
            }

            @Override
            public void onPageStarted(WebView view, String url, Bitmap icon) {
                at(view, url);
            }

            @Override
            public void onPageFinished(WebView view, String url) {
                at(view, url);
            }

            @Override
            public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
                if (view == page) {
                    page = null;
                    destroy(view);
                    answer(CLOSED, null);
                }
                return true;
            }
        });
        if (!clear(() -> {
            if (page == null || answered || isFinishing() || isDestroyed()) return;
            try {
                page.loadUrl(start);
            } catch (RuntimeException e) {
                answer(FAILED, getString(R.string.login_unavailable));
            }
        })) answer(FAILED, getString(R.string.login_unavailable));
    }

    private TextView word(String text, int size, int color) {
        TextView word = new TextView(this);
        word.setText(text);
        word.setTextColor(color);
        word.setTextSize(size);
        word.setSingleLine();
        return word;
    }

    private static String host(String url) {
        if (url == null) return "";
        Uri uri = Uri.parse(url);
        String host = uri.getHost();
        if (!"https".equals(uri.getScheme()) || host == null || host.isEmpty()) return "";
        // Reject user info, escapes in the authority and non-standard ports.
        String authority = uri.getEncodedAuthority();
        if (!host.equals(authority) && !(host + ":443").equals(authority)) return "";
        return host.toLowerCase(java.util.Locale.ROOT);
    }

    private static boolean allowed(String host, boolean spotify) {
        // Spotify also offers Google as an identity provider.
        if ("accounts.google.com".equals(host)) return true;
        if (spotify) return "accounts.spotify.com".equals(host) || "open.spotify.com".equals(host)
            || "www.spotify.com".equals(host);
        return "consent.google.com".equals(host) || "accounts.youtube.com".equals(host)
            || "consent.youtube.com".equals(host) || "www.youtube.com".equals(host)
            || "music.youtube.com".equals(host) || "youtube.com".equals(host);
    }

    private void offerBrowser(Uri url, String destination) {
        if (answered || isFinishing() || isDestroyed()) return;
        if (browser != null && browser.isShowing()) return;
        browser = new AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle(destination)
            .setNegativeButton(android.R.string.cancel, null)
            .setPositiveButton(R.string.login_open, (dialog, which) -> {
                if (answered || isFinishing() || isDestroyed()) return;
                try {
                    Intent view = new Intent(Intent.ACTION_VIEW, url).addCategory(Intent.CATEGORY_BROWSABLE);
                    view.setSelector(new Intent(Intent.ACTION_VIEW, Uri.parse("https://example.invalid/"))
                        .addCategory(Intent.CATEGORY_BROWSABLE));
                    startActivity(view);
                } catch (RuntimeException e) {
                    android.util.Log.w("umbra", "no browser for link");
                }
            })
            .show();
    }

    private void look() {
        String cookies = CookieManager.getInstance().getCookie(getIntent().getStringExtra("cookiesOf"));
        if (cookies == null) return;
        String wanted = getIntent().getStringExtra("cookie") + "=";
        StringBuilder header = new StringBuilder();
        boolean found = false;
        for (String part : cookies.split(";")) {
            String cookie = part.trim();
            if (cookie.indexOf('=') <= 0) continue;
            if (cookie.startsWith(wanted) && cookie.length() > wanted.length()) found = true;
            if (header.length() > 0) header.append("; ");
            header.append(cookie);
        }
        if (found) answer(COOKIES, header.toString());
    }

    static boolean clear(Runnable done) {
        try {
            CookieManager jar = CookieManager.getInstance();
            WebStorage.getInstance().deleteAllData();
            jar.removeAllCookies(removed -> {
                try {
                    jar.flush();
                } catch (RuntimeException e) {
                    android.util.Log.w("umbra", "could not flush web cookies");
                }
                if (done != null) done.run();
            });
            return true;
        } catch (RuntimeException e) {
            // WebView can be missing or being updated.
            return false;
        }
    }

    private static void destroy(WebView view) {
        if (view.getParent() instanceof ViewGroup) ((ViewGroup) view.getParent()).removeView(view);
        view.destroy();
    }

    private void answer(int how, String text) {
        if (answered) return;
        answered = true;
        if (browser != null) browser.dismiss();
        if (page != null) {
            WebView old = page;
            page = null;
            old.stopLoading();
            destroy(old);
        }
        Runnable reply = () -> {
            if (Bridge.ready) Bridge.nativeSignedIn(how, text);
        };
        if (!clear(reply)) reply.run();
        if (!isFinishing()) finish();
    }

    private void back() {
        if (page != null && page.canGoBack()) page.goBack();
        else finish();
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        back();
    }

    @Override
    protected void onDestroy() {
        answer(CLOSED, null);
        super.onDestroy();
    }
}
