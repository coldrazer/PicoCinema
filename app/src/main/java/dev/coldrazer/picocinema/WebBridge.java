package dev.coldrazer.picocinema;

import android.app.Activity;
import android.app.Presentation;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.graphics.Color;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.net.Uri;
import android.os.SystemClock;
import android.text.TextUtils;
import android.util.Log;
import android.view.InputDevice;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.View;
import android.view.WindowManager;
import android.webkit.*;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.ByteArrayInputStream;
import java.io.IOException;

/** Platform UI for the Rust-owned screen. No JavaScript-to-native bridge. */
public final class WebBridge {
    private static final String TAG = "PicoCinema";
    private static final String HOST = "appassets.androidplatform.net";
    private static final String HOME = "https://" + HOST + "/";
    private static final String DEMO = HOME + "demo";
    private final Activity activity;
    private final Surface surface;
    private VirtualDisplay display;
    private Presentation window;
    private FrameLayout root;
    private TextView origin;
    private WebView page;
    private View fullscreen;
    private WebChromeClient.CustomViewCallback dismiss;
    private boolean closed;
    public volatile boolean failed;

    public WebBridge(Activity activity, Surface surface, int width, int height, int scale) {
        this.activity = activity;
        this.surface = surface;
        activity.runOnUiThread(() -> {
            try {
                open(width, height, scale);
            } catch (RuntimeException e) {
                Log.e(TAG, "Web display initialization", e);
                failed = true;
                close();
            }
        });
    }

    private void open(int width, int height, int scale) {
        DisplayManager dm = activity.getSystemService(DisplayManager.class);
        display = dm.createVirtualDisplay("PicoCinema Web", width, height,
                android.util.DisplayMetrics.DENSITY_DEFAULT * scale, surface,
                DisplayManager.VIRTUAL_DISPLAY_FLAG_OWN_CONTENT_ONLY |
                DisplayManager.VIRTUAL_DISPLAY_FLAG_PRESENTATION);
        if (display == null) throw new IllegalStateException("No private display");
        window = new Presentation(activity, display.getDisplay(),
                android.R.style.Theme_Material_NoActionBar_Fullscreen);
        window.getWindow().addFlags(WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED |
                WindowManager.LayoutParams.FLAG_ALT_FOCUSABLE_IM);
        root = new FrameLayout(window.getContext());
        LinearLayout column = new LinearLayout(root.getContext());
        column.setOrientation(LinearLayout.VERTICAL);
        root.addView(column);
        origin = new TextView(root.getContext());
        origin.setBackgroundColor(0xff141421);
        origin.setTextColor(0xffffce90);
        origin.setPadding(20 * scale, 4 * scale, 20 * scale, 4 * scale);
        origin.setTextSize(20);
        origin.setSingleLine();
        // The end of a host name identifies the site, so cut a long one at the start.
        origin.setEllipsize(TextUtils.TruncateAt.START);
        origin.setVisibility(View.GONE);
        column.addView(origin, -1, -2);
        page = new WebView(root.getContext());
        column.addView(page, new LinearLayout.LayoutParams(-1, 0, 1));
        page.setBackgroundColor(Color.BLACK);
        WebSettings settings = page.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setGeolocationEnabled(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setMediaPlaybackRequiresUserGesture(true);
        CookieManager.getInstance().setAcceptThirdPartyCookies(page, false);
        page.setWebViewClient(new Client());
        page.setWebChromeClient(new WebChromeClient() {
            @Override public void onShowCustomView(View view, CustomViewCallback callback) {
                if (fullscreen != null) { callback.onCustomViewHidden(); return; }
                fullscreen = view;
                dismiss = callback;
                root.addView(view, -1, -1);
            }
            @Override public void onHideCustomView() { exitFullscreen(); }
            @Override public void onReceivedTitle(WebView view, String title) {
                if (!DEMO.equals(view.getUrl())) return;
                if ("Orbit playing".equals(title)) Log.i(TAG, "Web demo playing");
                if ("Orbit paused".equals(title)) Log.i(TAG, "Web demo paused");
                if ("Orbit error".equals(title)) Log.w(TAG, "Web demo error");
                if ("Orbit loop".equals(title)) Log.i(TAG, "Web demo loop");
                if ("Orbit midpoint".equals(title)) Log.i(TAG, "Web demo midpoint");
            }
        });
        window.setContentView(root);
        window.show();
        page.loadUrl(HOME);
    }

    private boolean exitFullscreen() {
        if (fullscreen == null) return false;
        root.removeView(fullscreen);
        fullscreen = null;
        WebChromeClient.CustomViewCallback callback = dismiss;
        dismiss = null;
        callback.onCustomViewHidden();
        return true;
    }

    private void notice(String message) {
        origin.setText(message);
        origin.setVisibility(View.VISIBLE);
    }

    private static boolean https(Uri uri) {
        return "https".equals(uri.getScheme()) && uri.getHost() != null &&
                !uri.getHost().isEmpty() && uri.getUserInfo() == null;
    }

    private void external(Uri url) {
        if (!https(url) || HOST.equals(url.getHost())) {
            notice("Open a website first, then choose Browser.");
            return;
        }
        try {
            Intent intent = new Intent(Intent.ACTION_VIEW, url).addCategory(Intent.CATEGORY_BROWSABLE);
            intent.setPackage("com.picoxr.browser");
            try {
                activity.startActivity(intent);
            } catch (ActivityNotFoundException e) {
                activity.startActivity(intent.setPackage(null));
            }
            // PICO may open a second window without pausing NativeActivity.
            // Stop any embedded media before the browser takes over.
            if (!HOME.equals(page.getUrl())) {
                exitFullscreen();
                page.loadUrl(HOME);
            }
            Log.i(TAG, "Web browser handoff requested");
        } catch (ActivityNotFoundException | SecurityException e) {
            notice("No compatible browser available.");
        }
    }

    private final class Client extends WebViewClient {
        @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest req) {
            Uri url = req.getUrl();
            if (!https(url)) return true;
            if (HOST.equals(url.getHost()) && req.isForMainFrame() && req.hasGesture()
                    && HOME.equals(view.getUrl())) {
                switch (url.getPath()) {
                    case "/prime": external(Uri.parse("https://www.primevideo.com/")); return true;
                    case "/disney": external(Uri.parse("https://www.disneyplus.com/")); return true;
                    case "/netflix": external(Uri.parse("https://www.netflix.com/")); return true;
                }
            }
            return false;
        }
        @Override public void onPageStarted(WebView view, String url, android.graphics.Bitmap icon) {
            Uri uri = Uri.parse(url);
            if (HOST.equals(uri.getHost())) origin.setVisibility(View.GONE);
            else notice("Web Theater   /   " + uri.getHost());
        }
        @Override public void onPageFinished(WebView view, String url) {
            if (HOME.equals(url)) Log.i(TAG, "Web home ready");
            else if (DEMO.equals(url)) {
                Log.i(TAG, "Web demo ready");
                // Only sample the bundled page. Verify CSS layout and the physical
                // view independently of the video resolution and imported buffer.
                view.evaluateJavascript("[innerWidth,innerHeight,devicePixelRatio]", metrics ->
                        Log.i(TAG, "Web demo view=" + view.getWidth() + "x" + view.getHeight()
                                + " cssWidthHeightDpr=" + metrics));
            }
        }
        @Override public void onReceivedError(WebView view, WebResourceRequest req, WebResourceError err) {
            if (req.isForMainFrame()) {
                notice("Page unavailable. Check the network, reload or open in Browser.");
                Log.w(TAG, "Web navigation error " + err.getErrorCode());
            }
        }
        @Override public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
            failed = true;
            close();
            return true;
        }
        @Override public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest req) {
            Uri uri = req.getUrl();
            if (!HOST.equals(uri.getHost())) return null;
            // Only fixed public assets are available. Never resolve a user-supplied path.
            try {
                if (HOME.equals(uri.toString()) || DEMO.equals(uri.toString())) {
                    String file = HOME.equals(uri.toString()) ? "home.html" : "demo.html";
                    return new WebResourceResponse("text/html", "UTF-8", activity.getAssets().open(file));
                }
                if ((HOME + "orbit.mp4").equals(uri.toString())) {
                    return new WebResourceResponse("video/mp4", null, activity.getAssets().open("orbit.mp4"));
                }
            } catch (IOException e) {
                Log.w(TAG, "Web asset unavailable");
            }
            return new WebResourceResponse("text/plain", "UTF-8", 404, "Missing", null,
                    new ByteArrayInputStream(new byte[0]));
        }
    }

    private void tap(int x, int y) {
        long now = SystemClock.uptimeMillis();
        for (int action : new int[]{MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP}) {
            MotionEvent event = MotionEvent.obtain(now, now, action, x, y, 0);
            event.setSource(InputDevice.SOURCE_TOUCHSCREEN);
            root.dispatchTouchEvent(event);
            event.recycle();
        }
    }

    private void key(int code) {
        page.dispatchKeyEvent(new KeyEvent(KeyEvent.ACTION_DOWN, code));
        page.dispatchKeyEvent(new KeyEvent(KeyEvent.ACTION_UP, code));
    }

    public void command(String action, int x, int y) {
        activity.runOnUiThread(() -> {
            if (closed) return;
            switch (action) {
                case "close": close(); break;
                case "home": exitFullscreen(); page.loadUrl(HOME); break;
                case "demo": exitFullscreen(); page.loadUrl(DEMO); break;
                case "tap": tap(x,y); break;
                case "back":
                    if (!exitFullscreen() && page.canGoBack()) page.goBack();
                    break;
                case "forward": if (page.canGoForward()) page.goForward(); break;
                case "reload": exitFullscreen(); page.reload(); break;
                case "external":
                    if (page.getUrl() != null) external(Uri.parse(page.getUrl()));
                    break;
                case "up": page.pageUp(false); break;
                case "down": page.pageDown(false); break;
                case "space": key(KeyEvent.KEYCODE_SPACE); break;
                case "delete": key(KeyEvent.KEYCODE_DEL); break;
                case "enter": key(KeyEvent.KEYCODE_ENTER); break;
                case "key":
                    KeyEvent[] events = KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD)
                            .getEvents(new char[]{(char)x});
                    if (events != null) for (KeyEvent event : events) page.dispatchKeyEvent(event);
                    break;
            }
        });
    }

    private void close() {
        if (closed) return;
        closed = true;
        exitFullscreen();
        if (window != null && window.isShowing()) window.dismiss();
        if (page != null) {
            ((android.view.ViewGroup)page.getParent()).removeView(page);
            page.destroy();
            page = null;
        }
        if (display != null) display.release();
        surface.release();
    }
}
