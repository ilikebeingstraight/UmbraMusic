package music.umbra.app;

import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.text.Editable;
import android.text.InputType;
import android.text.Selection;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;

/**
 * An invisible view the keyboard types into, for the field the app draws itself. It keeps what
 * was typed since the field was entered or its cursor moved, so suggestions and swiping know
 * the words before the cursor, and passes every change on (src/platform/android/typing.rs).
 */
final class TextInput extends View {
    private static final int COMMIT = 0, COMPOSE = 1, DELETE = 2, BACKSPACE = 3, ENTER = 4;
    private final Editable text = Editable.Factory.getInstance().newEditable("");
    private final InputMethodManager keyboard;
    private static final int MULTILINE = 4, TITLE = 8, PASSWORD = 16; // src/platform/android/typing.rs
    private int mode;
    private Typed connection;

    TextInput(Context context) {
        super(context);
        keyboard = (InputMethodManager) context.getSystemService(Context.INPUT_METHOD_SERVICE);
        // Only while something is typed: Android opens the keyboard for a text view with focus.
        setFocusable(false);
        Selection.setSelection(text, 0);
    }

    private void reset() {
        if (connection != null) connection.accent = 0;
        connection = null;
        BaseInputConnection.removeComposingSpans(text);
        text.clear();
        Selection.setSelection(text, 0);
    }

    /** See Bridge.typing. */
    void typing(int what) {
        mode = what & (MULTILINE | TITLE | PASSWORD);
        what &= 3;
        if (what != 2) reset();
        if (what == 0) {
            keyboard.hideSoftInputFromWindow(getWindowToken(), 0);
            clearFocus();
            setFocusable(false);
            return;
        }
        if (what != 3) {
            setFocusable(true);
            setFocusableInTouchMode(true);
            requestFocus();
        }
        if (what != 2) keyboard.restartInput(this);
        if (what != 3) keyboard.showSoftInput(this, 0);
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return true;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        info.inputType = InputType.TYPE_CLASS_TEXT;
        info.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI;
        if (mode == PASSWORD) {
            info.inputType |= InputType.TYPE_TEXT_VARIATION_PASSWORD | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
            info.imeOptions |= EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING;
        } else if (mode == MULTILINE) {
            info.inputType |= InputType.TYPE_TEXT_FLAG_MULTI_LINE;
            info.imeOptions |= EditorInfo.IME_ACTION_NONE | EditorInfo.IME_FLAG_NO_ENTER_ACTION;
        } else {
            info.imeOptions |= mode == TITLE ? EditorInfo.IME_ACTION_DONE : EditorInfo.IME_ACTION_SEARCH;
        }
        info.initialSelStart = Selection.getSelectionStart(text);
        info.initialSelEnd = Selection.getSelectionEnd(text);
        return connection = new Typed();
    }

    private final class Typed extends BaseInputConnection {
        private int batches, accent;

        Typed() {
            super(TextInput.this, true);
        }

        @Override
        public Editable getEditable() {
            return text;
        }

        @Override
        public void closeConnection() {
            accent = 0;
            if (connection == this && mode == PASSWORD) reset();
            super.closeConnection();
            if (connection == this) connection = null;
        }

        @Override
        public boolean beginBatchEdit() {
            batches++;
            return true;
        }

        @Override
        public boolean endBatchEdit() {
            if (batches > 0) batches--;
            if (batches == 0) {
                keyboard.updateSelection(TextInput.this, Selection.getSelectionStart(text), Selection.getSelectionEnd(text),
                    getComposingSpanStart(text), getComposingSpanEnd(text));
            }
            return batches > 0;
        }

        private String composing() {
            int from = getComposingSpanStart(text), to = getComposingSpanEnd(text);
            return from < 0 || to < 0 || from == to ? "" : text.subSequence(Math.min(from, to), Math.max(from, to)).toString();
        }

        @Override
        public boolean commitText(CharSequence typed, int cursor) {
            if (connection != this) return false;
            accent = 0;
            // Some keyboards commit Return as text. egui ignores a lone newline
            // in an IME commit, so pass it through the same path as an Enter key.
            if (mode == MULTILINE && ("\n".contentEquals(typed) || "\r".contentEquals(typed) || "\r\n".contentEquals(typed))) {
                finishComposingText();
                boolean done = super.commitText("\n", cursor);
                Bridge.nativeType(ENTER, null, 0, 0);
                return done;
            }
            boolean done = super.commitText(typed, cursor);
            Bridge.nativeType(COMMIT, typed.toString(), 0, 0);
            return done;
        }

        @Override
        public boolean setComposingText(CharSequence typed, int cursor) {
            if (connection != this) return false;
            accent = 0;
            boolean done = super.setComposingText(typed, cursor);
            Bridge.nativeType(COMPOSE, typed.toString(), 0, 0);
            return done;
        }

        /** A word already typed is taken up again: out of the field, and back in as composed. */
        @Override
        public boolean setComposingRegion(int start, int end) {
            if (connection != this) return false;
            finishComposingText();
            int from = Math.max(0, Math.min(start, end)), to = Math.min(text.length(), Math.max(start, end));
            int cursor = Selection.getSelectionEnd(text);
            boolean done = super.setComposingRegion(start, end);
            if (from >= to || cursor < from || cursor > to) return done;
            Bridge.nativeType(DELETE, null, Character.codePointCount(text, from, cursor), Character.codePointCount(text, cursor, to));
            Bridge.nativeType(COMPOSE, text.subSequence(from, to).toString(), 0, 0);
            return done;
        }

        @Override
        public boolean finishComposingText() {
            if (connection != this) return false;
            String word = composing();
            boolean done = super.finishComposingText();
            if (!word.isEmpty()) Bridge.nativeType(COMMIT, word, 0, 0);
            return done;
        }

        @Override
        public boolean deleteSurroundingText(int before, int after) {
            return delete(before, after, false);
        }

        @Override
        public boolean deleteSurroundingTextInCodePoints(int before, int after) {
            return delete(before, after, true);
        }

        private boolean delete(int before, int after, boolean points) {
            if (connection != this) return false;
            accent = 0;
            int a = Selection.getSelectionStart(text), b = Selection.getSelectionEnd(text);
            int from = Math.min(a, b), to = Math.max(a, b);
            if (before < 0 || after < 0 || from < 0 || to > text.length()) return false;
            // Both the selection and the word being composed stay.
            int start = getComposingSpanStart(text), end = getComposingSpanEnd(text);
            if (start >= 0 && end >= 0) {
                from = Math.min(from, Math.min(start, end));
                to = Math.max(to, Math.max(start, end));
            }
            int left = units(from, before, true, points), right = units(to, after, false, points);
            if (left < 0 || right < 0) return false;
            if (!points) {
                // Beyond our editable, a character for each unit. Subtract first to avoid overflow.
                before = before - left + Character.codePointCount(text, from - left, from);
                after = after - right + Character.codePointCount(text, to, to + right);
            }
            boolean done = super.deleteSurroundingText(left, right);
            if (done) Bridge.nativeType(DELETE, null, before, after);
            return done;
        }

        /** How many UTF-16 units are here. Never split a pair or pass an unpaired surrogate. */
        private int units(int from, int count, boolean back, boolean points) {
            int at = from;
            while (count > 0 && (back ? at > 0 : at < text.length())) {
                int code = back ? Character.codePointBefore(text, at) : Character.codePointAt(text, at);
                if (code >= Character.MIN_SURROGATE && code <= Character.MAX_SURROGATE) return -1;
                int width = Character.charCount(code);
                at += back ? -width : width;
                count -= points ? 1 : width;
            }
            return count < 0 ? -1 : Math.abs(at - from);
        }

        @Override
        public boolean performEditorAction(int action) {
            if (connection != this) return false;
            accent = 0;
            if (mode == MULTILINE) return commitText("\n", 1);
            finishComposingText();
            Bridge.nativeType(ENTER, null, 0, 0);
            return true;
        }

        @Override
        public boolean performContextMenuAction(int id) {
            if (id != android.R.id.paste && id != android.R.id.pasteAsPlainText) return false;
            ClipData clip = ((ClipboardManager) getContext().getSystemService(Context.CLIPBOARD_SERVICE)).getPrimaryClip();
            if (clip == null || clip.getItemCount() == 0) return false;
            CharSequence pasted = clip.getItemAt(0).coerceToText(getContext());
            return pasted != null && commitText(pasted, 1);
        }

        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            if (connection != this) return false;
            if (event.isCanceled()) {
                accent = 0;
                return true;
            }
            if (event.getAction() != KeyEvent.ACTION_DOWN) return true;
            switch (event.getKeyCode()) {
                case KeyEvent.KEYCODE_DEL:
                    if (accent != 0) {
                        accent = 0;
                        return true;
                    }
                    finishComposingText();
                    int cursor = Selection.getSelectionEnd(text);
                    if (cursor > 0) text.delete(Character.offsetByCodePoints(text, cursor, -1), cursor);
                    Bridge.nativeType(BACKSPACE, null, 0, 0);
                    return true;
                case KeyEvent.KEYCODE_ENTER:
                    return performEditorAction(EditorInfo.IME_ACTION_UNSPECIFIED);
                default:
                    return character(event.getUnicodeChar());
            }
        }

        private boolean character(int value) {
            int code = value & KeyCharacterMap.COMBINING_ACCENT_MASK;
            if (code == 0 || !Character.isValidCodePoint(code)
                    || (code >= Character.MIN_SURROGATE && code <= Character.MAX_SURROGATE)) return true;
            if (accent != 0) {
                int joined = Character.isBmpCodePoint(code) ? KeyCharacterMap.getDeadChar(accent, code) : 0;
                if (joined != 0) return commitText(new String(Character.toChars(joined)), 1);
                commitText(new String(Character.toChars(accent)), 1);
            }
            if ((value & KeyCharacterMap.COMBINING_ACCENT) != 0) {
                accent = code;
                return true;
            }
            return commitText(new String(Character.toChars(code)), 1);
        }
    }

    private static boolean scalar(int c) {
        return c > 0 && Character.isValidCodePoint(c) && (c < Character.MIN_SURROGATE || c > Character.MAX_SURROGATE);
    }
}
