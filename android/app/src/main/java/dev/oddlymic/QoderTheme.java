package dev.oddlymic;

import android.app.Activity;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.graphics.drawable.StateListDrawable;
import android.os.Build;
import android.view.View;
import android.view.Window;
import android.view.WindowInsetsController;
import android.view.WindowManager;

final class QoderTheme {
    private static final String PREFS = "oddlymic_ui";
    private static final String KEY_FAMILY = "theme_family";
    private static final String KEY_MODE = "color_mode";
    private static final String KEY_DOCK_APPEARANCE = "dock_appearance";
    private static final String KEY_DOCK_COMPACT = "dock_compact";

    enum Family {
        FOREST("forest", "森林", "Forest"),
        MINT("mint", "薄荷", "Mint"),
        BEE("bee", "蜜蜂", "Bee"),
        PARCHMENT("parchment", "羊皮纸", "Parchment");

        final String id;
        final String label;
        final String subtitle;

        Family(String id, String label, String subtitle) {
            this.id = id;
            this.label = label;
            this.subtitle = subtitle;
        }

        static Family fromId(String id) {
            for (Family family : values()) {
                if (family.id.equals(id)) return family;
            }
            return FOREST;
        }
    }

    enum ColorMode {
        AUTO("auto", "系统"),
        LIGHT("light", "浅色"),
        DARK("dark", "深色");

        final String id;
        final String label;

        ColorMode(String id, String label) {
            this.id = id;
            this.label = label;
        }

        static ColorMode fromId(String id) {
            for (ColorMode mode : values()) {
                if (mode.id.equals(id)) return mode;
            }
            return AUTO;
        }
    }

    enum DockAppearance {
        APP("app", "跟随主题"),
        LIGHT("light", "浅色玻璃"),
        DARK("dark", "深色玻璃");

        final String id;
        final String label;

        DockAppearance(String id, String label) {
            this.id = id;
            this.label = label;
        }

        static DockAppearance fromId(String id) {
            for (DockAppearance appearance : values()) {
                if (appearance.id.equals(id)) return appearance;
            }
            return APP;
        }
    }

    static final class DockPalette {
        final int surface;
        final int border;
        final int rimTop;
        final int divider;
        final int ink;
        final int idleInk;
        final int activePill;
        final int activePillBorder;
        final int dotIdle;
        final int dotActive;
        final int ripple;

        DockPalette(int surface, int border, int rimTop, int divider, int ink, int idleInk,
                int activePill, int activePillBorder, int dotIdle, int dotActive, int ripple) {
            this.surface = surface;
            this.border = border;
            this.rimTop = rimTop;
            this.divider = divider;
            this.ink = ink;
            this.idleInk = idleInk;
            this.activePill = activePill;
            this.activePillBorder = activePillBorder;
            this.dotIdle = dotIdle;
            this.dotActive = dotActive;
            this.ripple = ripple;
        }
    }

    static final QoderTheme FOREST_LIGHT = new QoderTheme(
            Family.FOREST, false,
            0xFFFFFFFF, 0xFFFFFFFF, 0xFFF6F6F6, 0xFFFFFFFF, 0xFFF9F9F9, 0xFFFAFAFA, 0xFF080807,
            0xFFDFDFDF, 0xFFEFEFEF, 0xFFF6F6F6,
            0xFF141414, 0xFF636261, 0xFF797876, 0xFFFDFDFD,
            0xFFBCBBBA, 0xFFDDDDDD, 0xFFE6E6E6,
            0xFF4B6F5A, 0xFFF2F4F2, 0xFFD5DBD8, 0xFF4B6F5A,
            0xFF579B6E, 0xFFEBF7F0, 0xFFEFB041, 0xFFFEFBE8, 0xFFEC5B56, 0xFFFDF2F0, 0xFF3B81E9,
            0xFFF2F4F2, 0xFFF2F4F2, 0xFF4B765C, 0xFFFBFCFB, 0xFFD5DBD8, 0xFFC9CFCA
    );

    static final QoderTheme FOREST_DARK = new QoderTheme(
            Family.FOREST, true,
            0xFF242624, 0xFF242624, 0xFF242624, 0xFF191B1A, 0xFF252825, 0xFF292E2A, 0xFFFFFFFF,
            0xFF363D37, 0xFF2D332E, 0xFF252B26,
            0xFFD9DCD9, 0xFFB3BAB4, 0xFF949D96, 0xFF080807,
            0xFF4B554D, 0xFF404842, 0xFF363C37,
            0xFF4D9C61, 0xFF14261C, 0xFF335942, 0xFF8EE5A1,
            0xFF73CD94, 0xFF14261C, 0xFFFAAD14, 0xFF4A4019, 0xFFFF4D4F, 0xFF4A1A1B, 0xFF0B83F1,
            0xFF191B1A, 0xFF191B1A, 0xFF4D9C61, 0xFF252825, 0xFF363C37, 0xFF949D96
    );

    static final QoderTheme MINT_LIGHT = new QoderTheme(
            Family.MINT, false,
            0xFFC9E8DD, 0xFFC9E8DD, 0xFFC9E8DD, 0xFFFFFFFF, 0xFFF9F9F9, 0xFFFAFAFA, 0xFF080807,
            0xFFDFDFDF, 0xFFEFEFEF, 0xFFF6F6F6,
            0xFF2F4B2D, 0xFF536157, 0xFF737F76, 0xFFF7FAF8,
            0xFFAFCBC1, 0xFFD1E4DD, 0xFFE1EEE9,
            0xFF3B8F76, 0xFFE6F5F0, 0xFFA9D8C8, 0xFF267861,
            0xFF579B6E, 0xFFEBF7F0, 0xFFEFB041, 0xFFFEFBE8, 0xFFEC5B56, 0xFFFDF2F0, 0xFF3B81E9,
            0xFFF1F8F5, 0xFFF1F8F5, 0xFF4FA98F, 0xFFFBFDFC, 0xFFD1E4DD, 0xFFAFCBC1
    );

    static final QoderTheme MINT_DARK = new QoderTheme(
            Family.MINT, true,
            0xFF0B110E, 0xFF0B110E, 0xFF112820, 0xFF121A16, 0xFF1A2420, 0xFF1A2822, 0xFFEAF3EF,
            0xFF2B3731, 0xFF232E29, 0xFF1A2420,
            0xFFEAF3EF, 0xFFB0C3BA, 0xFF788F85, 0xFF07130F,
            0xFF394A42, 0xFF314039, 0xFF27332E,
            0xFF62C9A8, 0xFF122A24, 0xFF285546, 0xFF75D7B7,
            0xFF73CD94, 0xFF14261C, 0xFFFAAD14, 0xFF4A4019, 0xFFFF4D4F, 0xFF4A1A1B, 0xFF0B83F1,
            0xFF0B110E, 0xFF0B110E, 0xFF62C9A8, 0xFF1A2420, 0xFF314039, 0xFF52645C
    );

    static final QoderTheme BEE_LIGHT = new QoderTheme(
            Family.BEE, false,
            0xFFE6E6B6, 0xFFC4D0DA, 0xFFEAEED9, 0xFFFFFFFF, 0xFFF9F9F9, 0xFFD5DCBB, 0xFF080807,
            0xFFDFDFDF, 0xFFEFEFEF, 0xFFF6F6F6,
            0xFF141414, 0xFF636261, 0xFF797876, 0xFFFDFDFD,
            0xFFBCBBBA, 0xFFDDDDDD, 0xFFE6E6E6,
            0xFF0D0D0D, 0xFFF5F2E4, 0xFFDED6B4, 0xFF4B6F5A,
            0xFF579B6E, 0xFFEBF7F0, 0xFFEFB041, 0xFFFEFBE8, 0xFFEC5B56, 0xFFFDF2F0, 0xFF3B81E9,
            0xFFF3EFC7, 0xFFDDE7EF, 0xFFC4B267, 0xFFF7F8F3, 0xFFE7E8DF, 0xFFB7BAB4
    );

    static final QoderTheme BEE_DARK = new QoderTheme(
            Family.BEE, true,
            0xFF201F12, 0xFF12181E, 0xFF10110E, 0xFF171814, 0xFF20221D, 0xFF292919, 0xFFF2F1E8,
            0xFF363830, 0xFF2C2E28, 0xFF23251F,
            0xFFF2F1E8, 0xFFC1BFB1, 0xFF89877A, 0xFF171407,
            0xFF47483F, 0xFF3B3D36, 0xFF30322D,
            0xFFE0C65C, 0xFF2E2916, 0xFF5A4D1F, 0xFFE6CE6A,
            0xFF73CD94, 0xFF14261C, 0xFFFAAD14, 0xFF4A4019, 0xFFFF4D4F, 0xFF4A1A1B, 0xFF0B83F1,
            0xFF292713, 0xFF17232C, 0xFFE0C65C, 0xFF1F211C, 0xFF3E4038, 0xFF6F6D5D
    );

    static final QoderTheme PARCHMENT_LIGHT = new QoderTheme(
            Family.PARCHMENT, false,
            0xFFFDFCFA, 0xFFFDFCFA, 0xFFF7F5F0, 0xFFFFFFFF, 0xFFF6F5F3, 0xFFFFFFFF, 0xFF202116,
            0xFFF1F0ED, 0xFFE9E8E5, 0xFFF5F4F1,
            0xFF202116, 0xFF4A463C, 0xFF6B665C, 0xFFFFF9F4,
            0xFFD4CFC6, 0xFFE5E1D9, 0xFFEDE9E2,
            0xFFC96442, 0xFFF5ECE8, 0xFFF2C7B6, 0xFFC96442,
            0xFF5A7A5E, 0xFFEEF2ED, 0xFF8A5A00, 0xFFFFFBE6, 0xFFC9363E, 0xFFFFF2F0, 0xFF3B81E9,
            0xFFFDFCFA, 0xFFFDFCFA, 0xFFC96442, 0xFFFAF9F6, 0xFFE5E1D9, 0xFFD4CFC6
    );

    static final QoderTheme PARCHMENT_DARK = new QoderTheme(
            Family.PARCHMENT, true,
            0xFF151310, 0xFF151310, 0xFF292017, 0xFF1B1815, 0xFF26221D, 0xFF2C251F, 0xFFF1ECE5,
            0xFF3B352F, 0xFF302B26, 0xFF26221D,
            0xFFF1ECE5, 0xFFC2B7AC, 0xFF8E8175, 0xFF1B0E09,
            0xFF4B433B, 0xFF413A33, 0xFF352F2A,
            0xFFE08A68, 0xFF321F19, 0xFF704233, 0xFFE79576,
            0xFF73CD94, 0xFF14261C, 0xFFFAAD14, 0xFF4A4019, 0xFFFF4D4F, 0xFF4A1A1B, 0xFF0B83F1,
            0xFF151310, 0xFF151310, 0xFFE08A68, 0xFF26221D, 0xFF413A33, 0xFF6E645B
    );

    final Family family;
    final boolean dark;
    final int windowTop, windowBot;
    final int shell, content, elevated, spotlight, highlight;
    final int fill, fill2, fill3;
    final int text, text2, text3, textOnPrimary;
    final int border, border2, border3;
    final int primary, primaryBg, primaryBorder, primaryText;
    final int success, successBg, warn, warnBg, error, errorBg, info;
    final int swatchBgTop, swatchBgBot, swatchAccent, swatchCard, swatchBorder, swatchLines;

    private QoderTheme(
            Family family, boolean dark,
            int windowTop, int windowBot, int shell, int content, int elevated, int spotlight, int highlight,
            int fill, int fill2, int fill3,
            int text, int text2, int text3, int textOnPrimary,
            int border, int border2, int border3,
            int primary, int primaryBg, int primaryBorder, int primaryText,
            int success, int successBg, int warn, int warnBg, int error, int errorBg, int info,
            int swatchBgTop, int swatchBgBot, int swatchAccent, int swatchCard, int swatchBorder, int swatchLines) {
        this.family = family;
        this.dark = dark;
        this.windowTop = windowTop;
        this.windowBot = windowBot;
        this.shell = shell;
        this.content = content;
        this.elevated = elevated;
        this.spotlight = spotlight;
        this.highlight = highlight;
        this.fill = fill;
        this.fill2 = fill2;
        this.fill3 = fill3;
        this.text = text;
        this.text2 = text2;
        this.text3 = text3;
        this.textOnPrimary = textOnPrimary;
        this.border = border;
        this.border2 = border2;
        this.border3 = border3;
        this.primary = primary;
        this.primaryBg = primaryBg;
        this.primaryBorder = primaryBorder;
        this.primaryText = primaryText;
        this.success = success;
        this.successBg = successBg;
        this.warn = warn;
        this.warnBg = warnBg;
        this.error = error;
        this.errorBg = errorBg;
        this.info = info;
        this.swatchBgTop = swatchBgTop;
        this.swatchBgBot = swatchBgBot;
        this.swatchAccent = swatchAccent;
        this.swatchCard = swatchCard;
        this.swatchBorder = swatchBorder;
        this.swatchLines = swatchLines;
    }

    // Separate preferences file so Config.prefs("oddlymic") remains untouched.
    private static SharedPreferences uiPrefs(Context context) {
        return context.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
    }

    static Family savedFamily(Context context) {
        return Family.fromId(uiPrefs(context).getString(KEY_FAMILY, Family.FOREST.id));
    }

    static ColorMode savedColorMode(Context context) {
        return ColorMode.fromId(uiPrefs(context).getString(KEY_MODE, ColorMode.AUTO.id));
    }

    static DockAppearance savedDockAppearance(Context context) {
        return DockAppearance.fromId(uiPrefs(context).getString(KEY_DOCK_APPEARANCE, DockAppearance.APP.id));
    }

    static boolean savedDockCompact(Context context) {
        return uiPrefs(context).getBoolean(KEY_DOCK_COMPACT, false);
    }

    static void setFamily(Context context, Family family) {
        uiPrefs(context).edit().putString(KEY_FAMILY, family.id).apply();
    }

    static void setColorMode(Context context, ColorMode mode) {
        uiPrefs(context).edit().putString(KEY_MODE, mode.id).apply();
    }

    static void setDockAppearance(Context context, DockAppearance appearance) {
        uiPrefs(context).edit().putString(KEY_DOCK_APPEARANCE, appearance.id).apply();
    }

    static void setDockCompact(Context context, boolean compact) {
        uiPrefs(context).edit().putBoolean(KEY_DOCK_COMPACT, compact).apply();
    }

    static boolean isSystemDark(Context context) {
        int mask = context.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
        return mask == Configuration.UI_MODE_NIGHT_YES;
    }

    static boolean isDark(Context context, ColorMode mode) {
        if (mode == ColorMode.DARK) return true;
        if (mode == ColorMode.LIGHT) return false;
        return isSystemDark(context);
    }

    static QoderTheme of(Family family, boolean dark) {
        switch (family) {
            case MINT: return dark ? MINT_DARK : MINT_LIGHT;
            case BEE: return dark ? BEE_DARK : BEE_LIGHT;
            case PARCHMENT: return dark ? PARCHMENT_DARK : PARCHMENT_LIGHT;
            case FOREST:
            default: return dark ? FOREST_DARK : FOREST_LIGHT;
        }
    }

    static QoderTheme resolve(Context context) {
        return of(savedFamily(context), isDark(context, savedColorMode(context)));
    }

    static int dialogThemeRes(Context context) {
        return resolve(context).dark
                ? android.R.style.Theme_Material_Dialog_Alert
                : android.R.style.Theme_Material_Light_Dialog_Alert;
    }

    static int withAlpha(int color, int alpha) {
        return (color & 0x00FFFFFF) | ((alpha & 0xFF) << 24);
    }

    Drawable shellBackdrop() {
        if (windowTop != windowBot) {
            return new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, new int[]{windowTop, windowBot});
        }
        return new ColorDrawable(shell);
    }

    DockPalette dockPalette(DockAppearance appearance) {
        boolean lightSurface = appearance == DockAppearance.LIGHT;
        if (!lightSurface) {
            int surface = dark ? withAlpha(spotlight, 0xF0) : withAlpha(highlight, 0xEC);
            int ink = dark ? text : textOnPrimary;
            int activeBg = dark ? withAlpha(ink, 0x26) : withAlpha(ink, 0x2A);
            int activeBorder = dark ? withAlpha(ink, 0x33) : withAlpha(ink, 0x30);
            int dotActive = dark ? primary : textOnPrimary;
            return new DockPalette(
                    surface,
                    withAlpha(0xFFFFFFFF, dark ? 0x22 : 0x1E),
                    withAlpha(0xFFFFFFFF, dark ? 0x2E : 0x36),
                    withAlpha(ink, 0x34),
                    ink,
                    withAlpha(ink, 0xA8),
                    activeBg,
                    activeBorder,
                    withAlpha(ink, 0x7A),
                    dotActive,
                    withAlpha(ink, 0x24)
            );
        } else {
            int base = (family == Family.BEE && !dark) ? 0xFFFFFFFF : (dark ? highlight : spotlight);
            int ink = dark ? textOnPrimary : text;
            return new DockPalette(
                    withAlpha(base, 0xF2),
                    withAlpha(ink, 0x24),
                    0xD6FFFFFF,
                    withAlpha(ink, 0x2A),
                    ink,
                    withAlpha(ink, 0x9C),
                    withAlpha(ink, 0x18),
                    withAlpha(ink, 0x22),
                    withAlpha(ink, 0x66),
                    ink,
                    withAlpha(ink, 0x18)
            );
        }
    }

    GradientDrawable rounded(int fillColor, int strokeColor, float radiusPx, int strokePx) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(fillColor);
        d.setCornerRadius(radiusPx);
        if (strokePx > 0) d.setStroke(strokePx, strokeColor);
        return d;
    }

    GradientDrawable topRounded(int fillColor, int strokeColor, float radiusPx, int strokePx) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(fillColor);
        d.setCornerRadii(new float[]{radiusPx, radiusPx, radiusPx, radiusPx, 0f, 0f, 0f, 0f});
        if (strokePx > 0) d.setStroke(strokePx, strokeColor);
        return d;
    }

    Drawable rippleRounded(int fillColor, int strokeColor, float radiusPx, int strokePx, int rippleColor) {
        GradientDrawable contentDrawable = rounded(fillColor, strokeColor, radiusPx, strokePx);
        GradientDrawable mask = new GradientDrawable();
        mask.setColor(0xFFFFFFFF);
        mask.setCornerRadius(radiusPx);
        return new RippleDrawable(ColorStateList.valueOf(rippleColor), contentDrawable, mask);
    }

    Drawable primaryButtonBg(float density) {
        return rippleRounded(primary, primary, 12f * density, Math.max(1, Math.round(density)),
                withAlpha(textOnPrimary, dark ? 0x36 : 0x30));
    }

    Drawable secondaryButtonBg(float density) {
        return rippleRounded(fill3, border2, 12f * density, Math.max(1, Math.round(density)),
                withAlpha(highlight, 0x1A));
    }

    Drawable tintedButtonBg(int bgColor, int strokeColor, int rippleBase, float density) {
        return rippleRounded(bgColor, strokeColor, 12f * density, Math.max(1, Math.round(density)),
                withAlpha(rippleBase, 0x28));
    }

    Drawable inputFieldBg(float density) {
        int strokeNormal = Math.max(1, Math.round(density));
        int strokeFocus = Math.max(2, Math.round(1.5f * density));
        float radius = 10f * density;
        StateListDrawable states = new StateListDrawable();
        states.addState(new int[]{android.R.attr.state_focused},
                rounded(content, primary, radius, strokeFocus));
        states.addState(new int[]{-android.R.attr.state_enabled},
                rounded(fill3, border3, radius, strokeNormal));
        states.addState(new int[]{},
                rounded(elevated, border2, radius, strokeNormal));
        return states;
    }

    ColorStateList enabledTextColors() {
        return new ColorStateList(
                new int[][]{{-android.R.attr.state_enabled}, {}},
                new int[]{text3, text}
        );
    }

    ColorStateList checkBoxTint() {
        return new ColorStateList(
                new int[][]{{-android.R.attr.state_enabled}, {android.R.attr.state_checked}, {}},
                new int[]{border, primary, text3}
        );
    }

    ColorStateList switchThumbTint() {
        return new ColorStateList(
                new int[][]{{android.R.attr.state_checked}, {}},
                new int[]{primary, dark ? text2 : content}
        );
    }

    ColorStateList switchTrackTint() {
        return new ColorStateList(
                new int[][]{{android.R.attr.state_checked}, {}},
                new int[]{withAlpha(primary, dark ? 0x80 : 0x5C), dark ? fill : border}
        );
    }

    Drawable dashedDividerDrawable(float density) {
        return new DashedLineDrawable(border2, density);
    }

    @SuppressWarnings("deprecation")
    void applySystemBars(Activity activity) {
        Window window = activity.getWindow();
        if (window == null) return;
        window.addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS);
        int topColor = windowTop != windowBot ? windowTop : shell;
        int botColor = windowTop != windowBot ? windowBot : shell;
        window.setStatusBarColor(topColor);
        window.setNavigationBarColor(botColor);
        View decor = window.getDecorView();
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = decor != null ? decor.getWindowInsetsController() : null;
            if (controller != null) {
                int mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                        | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                controller.setSystemBarsAppearance(dark ? 0 : mask, mask);
            }
        } else if (decor != null) {
            int flags = decor.getSystemUiVisibility();
            int lightFlags = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
            decor.setSystemUiVisibility(dark ? (flags & ~lightFlags) : (flags | lightFlags));
        }
    }

    private static final class DashedLineDrawable extends Drawable {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final float dash;
        private final float gap;

        DashedLineDrawable(int color, float density) {
            paint.setColor(color);
            paint.setStrokeWidth(Math.max(1f, density));
            paint.setStrokeCap(Paint.Cap.ROUND);
            dash = 4f * density;
            gap = 4f * density;
        }

        @Override public void draw(Canvas canvas) {
            Rect b = getBounds();
            float y = (b.top + b.bottom) * 0.5f;
            float x = b.left;
            while (x < b.right) {
                float end = Math.min(x + dash, b.right);
                canvas.drawLine(x, y, end, y, paint);
                x += dash + gap;
            }
        }

        @Override public void setAlpha(int alpha) { paint.setAlpha(alpha); }
        @Override public void setColorFilter(ColorFilter colorFilter) { paint.setColorFilter(colorFilter); }
        @SuppressWarnings("deprecation")
        @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
    }
}
