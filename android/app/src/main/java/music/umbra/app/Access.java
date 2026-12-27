package music.umbra.app;

import android.content.Context;
import android.graphics.Rect;
import android.os.Bundle;
import android.view.MotionEvent;
import android.view.View;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeProvider;
import android.widget.FrameLayout;
import java.util.LinkedHashMap;
import org.json.JSONArray;
import org.json.JSONException;

import static android.view.accessibility.AccessibilityEvent.*;
import static android.view.accessibility.AccessibilityNodeInfo.*;

/** TalkBack's view of egui. Only Android's UI thread reads the published snapshot. */
final class Access extends FrameLayout implements AccessibilityManager.AccessibilityStateChangeListener {
    // See access.rs. Android reserves -1 for the host.
    private static final int HOLD = 1, SELECTED = 2, FIELD = 4, TOGGLE = 8, CHECKED = 16, SEEK = 32, TEXT = 64, CHECKBOX = 128;
    private static final int NONE = Integer.MIN_VALUE;
    private final AccessibilityManager manager;
    private final LinkedHashMap<Integer, Item> items = new LinkedHashMap<>();
    private boolean active, modal, scroll;
    private int focused = NONE, hovered = NONE;

    Access(Context context) {
        super(context);
        manager = context.getSystemService(AccessibilityManager.class);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_YES);
    }

    @Override public void onViewAdded(View child) {
        super.onViewAdded(child);
        // The 1px keyboard proxy. Its visible field is a virtual child.
        child.setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
    }

    @Override protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        manager.addAccessibilityStateChangeListener(this);
        onAccessibilityStateChanged(manager.isEnabled());
    }

    @Override protected void onDetachedFromWindow() {
        manager.removeAccessibilityStateChangeListener(this);
        onAccessibilityStateChanged(false);
        super.onDetachedFromWindow();
    }

    @Override protected void onWindowVisibilityChanged(int visibility) {
        super.onWindowVisibilityChanged(visibility);
        if (manager != null) onAccessibilityStateChanged(manager.isEnabled());
    }

    @Override public void onAccessibilityStateChanged(boolean enabled) {
        boolean on = enabled && isAttachedToWindow() && getWindowVisibility() == VISIBLE && Bridge.ready;
        if (active == on) return;
        active = on;
        if (!on) {
            items.clear();
            focused = hovered = NONE;
            removeCallbacks(changed);
            pending = false;
        }
        if (Bridge.ready && MainActivity.current == getContext()) Bridge.nativeAccess(0, on ? 1 : 0, 0);
    }

    private static final class Item {
        final int id, flags, now, total;
        final Rect rect;
        final String label;

        Item(JSONArray row) throws JSONException {
            id = row.getInt(0);
            JSONArray r = row.getJSONArray(1);
            rect = new Rect(r.getInt(0), r.getInt(1), r.getInt(2), r.getInt(3));
            flags = row.getInt(2);
            now = row.getInt(3);
            total = row.getInt(4);
            label = row.getString(5);
        }

        boolean has(int flag) { return (flags & flag) != 0; }

        String role() {
            if (has(SEEK)) return "android.widget.SeekBar";
            if (has(FIELD)) return "android.widget.EditText";
            if (has(CHECKBOX)) return "android.widget.CheckBox";
            if (has(TOGGLE)) return "android.widget.Switch";
            return has(TEXT) ? "android.widget.TextView" : "android.widget.Button";
        }
    }

    private boolean pending;
    private final Runnable changed = () -> {
        pending = false;
        if (active) event(AccessibilityNodeProvider.HOST_VIEW_ID, TYPE_WINDOW_CONTENT_CHANGED);
    };

    void update(String snapshot) {
        if (!active) return;
        try {
            JSONArray tree = new JSONArray(snapshot);
            modal = tree.getBoolean(0);
            scroll = tree.getBoolean(1);
            JSONArray rows = tree.getJSONArray(2);
            items.clear();
            for (int i = 0; i < rows.length(); i++) {
                Item item = new Item(rows.getJSONArray(i));
                items.put(item.id, item);
            }
        } catch (JSONException e) {
            items.clear();
            modal = scroll = false;
        }
        if (focused != NONE && !items.containsKey(focused)) {
            event(focused, TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
            focused = NONE;
        }
        if (!items.containsKey(hovered)) hovered = NONE;
        // Coalesce moving bounds during transitions. There is no timer while idle.
        if (!pending) pending = postDelayed(changed, 100);
    }

    private void event(int id, int type) {
        if (getParent() == null || !manager.isEnabled()) return;
        AccessibilityEvent e = AccessibilityEvent.obtain(type);
        e.setSource(this, id);
        e.setPackageName(getContext().getPackageName());
        Item item = items.get(id);
        e.setClassName(item == null ? "android.view.View" : item.role());
        if (item != null) e.getText().add(item.label);
        if (type == TYPE_WINDOW_CONTENT_CHANGED) e.setContentChangeTypes(CONTENT_CHANGE_TYPE_SUBTREE);
        getParent().requestSendAccessibilityEvent(this, e);
    }

    @Override public boolean dispatchHoverEvent(MotionEvent e) {
        if (!active || !manager.isTouchExplorationEnabled()) return super.dispatchHoverEvent(e);
        int hit = NONE;
        if (e.getActionMasked() != MotionEvent.ACTION_HOVER_EXIT) {
            for (Item item : items.values()) {
                if (item.rect.contains((int) e.getX(), (int) e.getY())) hit = item.id;
            }
        }
        if (hit != hovered) {
            if (hit != NONE) event(hit, TYPE_VIEW_HOVER_ENTER);
            if (hovered != NONE) event(hovered, TYPE_VIEW_HOVER_EXIT);
            hovered = hit;
        }
        return hit != NONE;
    }

    @Override public AccessibilityNodeProvider getAccessibilityNodeProvider() {
        return active ? provider : null;
    }

    private final AccessibilityNodeProvider provider = new AccessibilityNodeProvider() {
        @Override public AccessibilityNodeInfo findFocus(int type) {
            return type == FOCUS_ACCESSIBILITY ? createAccessibilityNodeInfo(focused) : null;
        }

        @Override public AccessibilityNodeInfo createAccessibilityNodeInfo(int id) {
            if (id == HOST_VIEW_ID) {
                AccessibilityNodeInfo root = AccessibilityNodeInfo.obtain(Access.this);
                onInitializeAccessibilityNodeInfo(root);
                for (int child : items.keySet()) root.addChild(Access.this, child);
                if (scroll) {
                    root.setScrollable(true);
                    root.addAction(ACTION_SCROLL_FORWARD);
                    root.addAction(ACTION_SCROLL_BACKWARD);
                }
                if (modal) {
                    root.setDismissable(true);
                    root.addAction(ACTION_DISMISS);
                }
                return root;
            }
            Item item = items.get(id);
            if (item == null) return null;
            AccessibilityNodeInfo n = AccessibilityNodeInfo.obtain(Access.this, id);
            n.setParent(Access.this);
            n.setPackageName(getContext().getPackageName());
            n.setClassName(item.role());
            n.setText(item.label);
            n.setEnabled(true);
            n.setVisibleToUser(isShown());
            n.setFocusable(true);
            n.setAccessibilityFocused(id == focused);
            n.addAction(id == focused ? ACTION_CLEAR_ACCESSIBILITY_FOCUS : ACTION_ACCESSIBILITY_FOCUS);
            n.setBoundsInParent(item.rect);
            int[] at = new int[2];
            getLocationOnScreen(at);
            Rect screen = new Rect(item.rect);
            screen.offset(at[0], at[1]);
            n.setBoundsInScreen(screen);
            n.setSelected(item.has(SELECTED));
            n.setCheckable(item.has(TOGGLE));
            n.setChecked(item.has(CHECKED));
            n.setEditable(item.has(FIELD));
            if (item.has(SEEK)) {
                n.setRangeInfo(RangeInfo.obtain(RangeInfo.RANGE_TYPE_INT, 0, item.total, item.now));
                n.addAction(AccessibilityAction.ACTION_SET_PROGRESS);
                n.addAction(ACTION_SCROLL_FORWARD);
                n.addAction(ACTION_SCROLL_BACKWARD);
            } else if (!item.has(TEXT)) {
                n.setClickable(true);
                n.addAction(ACTION_CLICK);
                if (item.has(HOLD)) {
                    n.setLongClickable(true);
                    n.addAction(ACTION_LONG_CLICK);
                }
            }
            return n;
        }

        @Override public boolean performAction(int id, int action, Bundle args) {
            if (!active || !Bridge.ready || getContext() != MainActivity.current) return false;
            int step = action == ACTION_SCROLL_FORWARD ? 1 : action == ACTION_SCROLL_BACKWARD ? -1 : 0;
            if (id == HOST_VIEW_ID) {
                if (step != 0 && scroll) Bridge.nativeAccess(3, id, step);
                else if (action == ACTION_DISMISS && modal && Bridge.takesBack) Bridge.nativeBack(3, 1f);
                else return false;
                return true;
            }
            Item item = items.get(id);
            if (item == null) return false;
            if (action == ACTION_ACCESSIBILITY_FOCUS && focused != id) {
                if (focused != NONE) event(focused, TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
                focused = id;
                event(id, TYPE_VIEW_ACCESSIBILITY_FOCUSED);
            } else if (action == ACTION_CLEAR_ACCESSIBILITY_FOCUS && focused == id) {
                focused = NONE;
                event(id, TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
            } else if (item.has(SEEK)) {
                float to;
                if (step != 0) to = item.now + 10f * step;
                else if (action == AccessibilityAction.ACTION_SET_PROGRESS.getId() && args != null && args.containsKey(ACTION_ARGUMENT_PROGRESS_VALUE)) {
                    to = args.getFloat(ACTION_ARGUMENT_PROGRESS_VALUE);
                } else return false;
                Bridge.nativeAccess(4, id, to);
            } else if (action == ACTION_CLICK && !item.has(TEXT)) {
                Bridge.nativeAccess(1, id, 0);
                event(id, TYPE_VIEW_CLICKED);
            } else if (action == ACTION_LONG_CLICK && item.has(HOLD)) {
                Bridge.nativeAccess(2, id, 0);
                event(id, TYPE_VIEW_LONG_CLICKED);
            } else return false;
            return true;
        }
    };
}
