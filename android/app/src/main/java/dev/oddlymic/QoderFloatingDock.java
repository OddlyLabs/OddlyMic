package dev.oddlymic;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewOutlineProvider;
import android.view.animation.DecelerateInterpolator;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

final class QoderFloatingDock extends FrameLayout {
    interface Listener {
        void onTabSelected(int index);
        void onCompactToggled(boolean compact);
    }

    static final int TAB_COUNT = 4;
    private static final String[] LABELS = {"控制", "连接", "守护", "外观"};
    private static final QoderIcons.Glyph[] GLYPHS = {
            QoderIcons.Glyph.MIC,
            QoderIcons.Glyph.LINK,
            QoderIcons.Glyph.SHIELD,
            QoderIcons.Glyph.PALETTE
    };

    private final float density;
    private final FrameLayout fullCapsule;
    private final LinearLayout fullContent;
    private final FrameLayout tabsHost;
    private final View pillIndicator;
    private final LinearLayout tabsRow;
    private final FrameLayout[] tabContainers = new FrameLayout[TAB_COUNT];
    private final ImageView[] tabIcons = new ImageView[TAB_COUNT];
    private final TextView[] tabLabels = new TextView[TAB_COUNT];
    private final View liveDot;
    private final View divider;
    private final FrameLayout collapseButton;
    private final ImageView collapseIcon;

    private final LinearLayout compactCapsule;
    private final View[] compactDots = new View[TAB_COUNT];

    private Listener listener;
    private QoderTheme theme = QoderTheme.FOREST_LIGHT;
    private QoderTheme.DockAppearance appearance = QoderTheme.DockAppearance.APP;
    private QoderTheme.DockPalette palette;
    private int selectedTab = 0;
    private boolean compact = false;
    private boolean liveActive = false;
    private boolean liveWarn = false;
    private ValueAnimator pillAnimator;

    QoderFloatingDock(Context context) {
        super(context);
        density = context.getResources().getDisplayMetrics().density;
        setClipChildren(false);
        setClipToPadding(false);

        fullCapsule = new FrameLayout(context);
        fullCapsule.setElevation(dp(12));
        fullCapsule.setOutlineProvider(ViewOutlineProvider.BACKGROUND);
        fullCapsule.setClipToOutline(false);
        fullCapsule.setPadding(dp(6), dp(5), dp(6), dp(5));

        fullContent = new LinearLayout(context);
        fullContent.setOrientation(LinearLayout.HORIZONTAL);
        fullContent.setGravity(Gravity.CENTER_VERTICAL);
        fullCapsule.addView(fullContent, new LayoutParams(LayoutParams.WRAP_CONTENT, dp(46)));

        tabsHost = new FrameLayout(context);
        tabsHost.setClipChildren(false);
        fullContent.addView(tabsHost, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.MATCH_PARENT));

        pillIndicator = new View(context);
        tabsHost.addView(pillIndicator, new LayoutParams(dp(64), LayoutParams.MATCH_PARENT));

        tabsRow = new LinearLayout(context);
        tabsRow.setOrientation(LinearLayout.HORIZONTAL);
        tabsRow.setGravity(Gravity.CENTER_VERTICAL);
        tabsHost.addView(tabsRow, new LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.MATCH_PARENT));

        View dotRef = null;
        for (int i = 0; i < TAB_COUNT; i++) {
            final int index = i;
            FrameLayout item = new FrameLayout(context);
            item.setClickable(true);
            item.setFocusable(true);
            item.setContentDescription(LABELS[i]);

            LinearLayout inner = new LinearLayout(context);
            inner.setOrientation(LinearLayout.VERTICAL);
            inner.setGravity(Gravity.CENTER);
            inner.setPadding(dp(12), dp(2), dp(12), dp(2));

            FrameLayout iconFrame = new FrameLayout(context);
            ImageView icon = new ImageView(context);
            icon.setScaleType(ImageView.ScaleType.CENTER_INSIDE);
            LayoutParams iconLp = new LayoutParams(dp(19), dp(19), Gravity.CENTER);
            iconFrame.addView(icon, iconLp);

            if (i == 0) {
                dotRef = new View(context);
                dotRef.setVisibility(View.GONE);
                LayoutParams dotLp = new LayoutParams(dp(6), dp(6), Gravity.TOP | Gravity.END);
                dotLp.topMargin = dp(1);
                dotLp.rightMargin = dp(0);
                iconFrame.addView(dotRef, dotLp);
            }

            inner.addView(iconFrame, new LinearLayout.LayoutParams(dp(24), dp(21)));

            TextView label = new TextView(context);
            label.setText(LABELS[i]);
            label.setTextSize(10.5f);
            label.setSingleLine(true);
            label.setGravity(Gravity.CENTER);
            LinearLayout.LayoutParams labelLp = new LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT);
            labelLp.topMargin = dp(1);
            inner.addView(label, labelLp);

            item.addView(inner, new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
            item.setMinimumWidth(dp(64));
            attachPressScale(item);
            item.setOnClickListener(v -> {
                setSelectedTab(index, true);
                if (listener != null) listener.onTabSelected(index);
            });

            tabContainers[i] = item;
            tabIcons[i] = icon;
            tabLabels[i] = label;
            tabsRow.addView(item, new LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.MATCH_PARENT));
        }
        liveDot = dotRef;

        divider = new View(context);
        LinearLayout.LayoutParams divLp = new LinearLayout.LayoutParams(Math.max(1, dp(1)), dp(22));
        divLp.leftMargin = dp(5);
        divLp.rightMargin = dp(4);
        fullContent.addView(divider, divLp);

        collapseButton = new FrameLayout(context);
        collapseButton.setClickable(true);
        collapseButton.setFocusable(true);
        collapseButton.setContentDescription("收起悬浮栏");
        collapseIcon = new ImageView(context);
        collapseIcon.setScaleType(ImageView.ScaleType.CENTER_INSIDE);
        collapseButton.addView(collapseIcon, new LayoutParams(dp(18), dp(18), Gravity.CENTER));
        attachPressScale(collapseButton);
        collapseButton.setOnClickListener(v -> {
            setCompact(true, true);
            if (listener != null) listener.onCompactToggled(true);
        });
        fullContent.addView(collapseButton, new LinearLayout.LayoutParams(dp(36), dp(36)));

        LayoutParams fullLp = new LayoutParams(LayoutParams.WRAP_CONTENT, dp(56), Gravity.CENTER_HORIZONTAL | Gravity.BOTTOM);
        addView(fullCapsule, fullLp);

        compactCapsule = new LinearLayout(context);
        compactCapsule.setOrientation(LinearLayout.HORIZONTAL);
        compactCapsule.setGravity(Gravity.CENTER);
        compactCapsule.setElevation(dp(8));
        compactCapsule.setPadding(dp(14), dp(8), dp(14), dp(8));
        compactCapsule.setClickable(true);
        compactCapsule.setFocusable(true);
        compactCapsule.setContentDescription("展开悬浮栏");
        for (int i = 0; i < TAB_COUNT; i++) {
            View dot = new View(context);
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(dp(6), dp(6));
            if (i > 0) lp.leftMargin = dp(8);
            compactCapsule.addView(dot, lp);
            compactDots[i] = dot;
        }
        attachPressScale(compactCapsule);
        compactCapsule.setOnClickListener(v -> {
            setCompact(false, true);
            if (listener != null) listener.onCompactToggled(false);
        });
        compactCapsule.setVisibility(View.GONE);
        LayoutParams compactLp = new LayoutParams(LayoutParams.WRAP_CONTENT, dp(28), Gravity.CENTER_HORIZONTAL | Gravity.BOTTOM);
        addView(compactCapsule, compactLp);

        tabsRow.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> snapPillToSelected());
        applyTheme(theme, appearance);
    }

    void setListener(Listener listener) {
        this.listener = listener;
    }

    void setSelectedTab(int index, boolean animate) {
        if (index < 0 || index >= TAB_COUNT) return;
        selectedTab = index;
        updateItemStyles();
        if (animate && tabsRow.getWidth() > 0 && fullCapsule.getVisibility() == View.VISIBLE) {
            animatePillToSelected();
        } else {
            snapPillToSelected();
        }
        updateCompactDots();
    }

    void setCompact(boolean compact, boolean animate) {
        if (this.compact == compact) return;
        this.compact = compact;
        if (!animate) {
            fullCapsule.setVisibility(compact ? View.GONE : View.VISIBLE);
            compactCapsule.setVisibility(compact ? View.VISIBLE : View.GONE);
            fullCapsule.setAlpha(1f);
            fullCapsule.setScaleX(1f);
            fullCapsule.setScaleY(1f);
            compactCapsule.setAlpha(1f);
            compactCapsule.setScaleX(1f);
            compactCapsule.setScaleY(1f);
            if (!compact) tabsRow.post(this::snapPillToSelected);
            return;
        }
        View showing = compact ? compactCapsule : fullCapsule;
        View hiding = compact ? fullCapsule : compactCapsule;
        hiding.animate().cancel();
        showing.animate().cancel();
        hiding.animate()
                .alpha(0f)
                .scaleX(0.88f)
                .scaleY(0.88f)
                .setDuration(140)
                .withEndAction(() -> {
                    hiding.setVisibility(View.GONE);
                    hiding.setAlpha(1f);
                    hiding.setScaleX(1f);
                    hiding.setScaleY(1f);
                })
                .start();
        showing.setAlpha(0f);
        showing.setScaleX(0.88f);
        showing.setScaleY(0.88f);
        showing.setVisibility(View.VISIBLE);
        if (!compact) tabsRow.post(this::snapPillToSelected);
        showing.animate()
                .alpha(1f)
                .scaleX(1f)
                .scaleY(1f)
                .setDuration(200)
                .setInterpolator(new DecelerateInterpolator(2f))
                .start();
    }

    void setLiveState(boolean active, boolean warn) {
        if (this.liveActive == active && this.liveWarn == warn) return;
        this.liveActive = active;
        this.liveWarn = warn;
        updateLiveDot();
        updateCompactDots();
    }

    void applyTheme(QoderTheme theme, QoderTheme.DockAppearance appearance) {
        this.theme = theme;
        this.appearance = appearance;
        this.palette = theme.dockPalette(appearance);

        fullCapsule.setBackground(new CapsuleDrawable(palette.surface, palette.border, palette.rimTop, dp(28), Math.max(1, dp(1))));
        compactCapsule.setBackground(new CapsuleDrawable(palette.surface, palette.border, palette.rimTop, dp(14), Math.max(1, dp(1))));
        pillIndicator.setBackground(theme.rounded(palette.activePill, palette.activePillBorder, dp(23), Math.max(1, dp(1))));
        divider.setBackgroundColor(palette.divider);

        collapseButton.setBackground(theme.rippleRounded(0x00000000, 0x00000000, dp(18), 0, palette.ripple));
        collapseIcon.setImageDrawable(QoderIcons.icon(QoderIcons.Glyph.COLLAPSE, palette.idleInk, dp(18)));

        for (int i = 0; i < TAB_COUNT; i++) {
            tabContainers[i].setBackground(theme.rippleRounded(0x00000000, 0x00000000, dp(23), 0, palette.ripple));
        }
        updateItemStyles();
        updateLiveDot();
        updateCompactDots();
    }

    private void updateItemStyles() {
        if (palette == null) return;
        for (int i = 0; i < TAB_COUNT; i++) {
            boolean active = i == selectedTab;
            int color = active ? palette.ink : palette.idleInk;
            tabIcons[i].setImageDrawable(QoderIcons.icon(GLYPHS[i], color, dp(19)));
            tabLabels[i].setTextColor(color);
            tabLabels[i].setTypeface(active ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        }
    }

    private void updateLiveDot() {
        if (liveActive || liveWarn) {
            GradientDrawable dot = new GradientDrawable();
            dot.setShape(GradientDrawable.OVAL);
            dot.setColor(liveWarn ? theme.warn : theme.success);
            liveDot.setBackground(dot);
            liveDot.setVisibility(View.VISIBLE);
        } else {
            liveDot.setVisibility(View.GONE);
        }
    }

    private void updateCompactDots() {
        if (palette == null) return;
        for (int i = 0; i < TAB_COUNT; i++) {
            GradientDrawable d = new GradientDrawable();
            d.setShape(GradientDrawable.OVAL);
            boolean active = i == selectedTab;
            int color;
            if (i == 0 && (liveActive || liveWarn)) {
                color = liveWarn ? theme.warn : theme.success;
            } else {
                color = active ? palette.dotActive : palette.dotIdle;
            }
            d.setColor(color);
            compactDots[i].setBackground(d);
            LinearLayout.LayoutParams lp = (LinearLayout.LayoutParams) compactDots[i].getLayoutParams();
            int size = active ? dp(7) : dp(5);
            if (lp.width != size || lp.height != size) {
                lp.width = size;
                lp.height = size;
                compactDots[i].setLayoutParams(lp);
            }
        }
    }

    private void snapPillToSelected() {
        View target = tabContainers[selectedTab];
        if (target.getWidth() <= 0) return;
        if (pillAnimator != null) pillAnimator.cancel();
        LayoutParams lp = (LayoutParams) pillIndicator.getLayoutParams();
        if (lp.width != target.getWidth()) {
            lp.width = target.getWidth();
            pillIndicator.setLayoutParams(lp);
        }
        pillIndicator.setTranslationX(target.getLeft());
    }

    private void animatePillToSelected() {
        View target = tabContainers[selectedTab];
        if (target.getWidth() <= 0) {
            snapPillToSelected();
            return;
        }
        if (pillAnimator != null) pillAnimator.cancel();
        final float startX = pillIndicator.getTranslationX();
        final float endX = target.getLeft();
        final int startW = pillIndicator.getWidth() > 0 ? pillIndicator.getWidth() : target.getWidth();
        final int endW = target.getWidth();

        pillAnimator = ValueAnimator.ofFloat(0f, 1f);
        pillAnimator.setDuration(210);
        pillAnimator.setInterpolator(new DecelerateInterpolator(2.2f));
        pillAnimator.addUpdateListener(anim -> {
            float f = (float) anim.getAnimatedValue();
            pillIndicator.setTranslationX(startX + (endX - startX) * f);
            int w = Math.round(startW + (endW - startW) * f);
            LayoutParams lp = (LayoutParams) pillIndicator.getLayoutParams();
            if (lp.width != w) {
                lp.width = w;
                pillIndicator.setLayoutParams(lp);
            }
        });
        pillAnimator.start();
    }

    @android.annotation.SuppressLint("ClickableViewAccessibility")
    private void attachPressScale(View view) {
        view.setOnTouchListener((v, event) -> {
            int action = event.getActionMasked();
            if (action == MotionEvent.ACTION_DOWN) {
                v.animate().scaleX(0.94f).scaleY(0.94f).setDuration(90).start();
            } else if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
                v.animate().scaleX(1f).scaleY(1f).setDuration(140).start();
            }
            return false;
        });
    }

    private int dp(int value) {
        return Math.round(density * value);
    }

    private static final class CapsuleDrawable extends Drawable {
        private final Paint fillPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint borderPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint rimPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final float radius;
        private final float stroke;
        private final RectF boundsF = new RectF();

        CapsuleDrawable(int fillColor, int borderColor, int rimColor, float radius, float stroke) {
            this.radius = radius;
            this.stroke = stroke;
            fillPaint.setStyle(Paint.Style.FILL);
            fillPaint.setColor(fillColor);
            borderPaint.setStyle(Paint.Style.STROKE);
            borderPaint.setStrokeWidth(stroke);
            borderPaint.setColor(borderColor);
            rimPaint.setStyle(Paint.Style.STROKE);
            rimPaint.setStrokeWidth(Math.max(1f, stroke));
            rimPaint.setStrokeCap(Paint.Cap.ROUND);
            rimPaint.setColor(rimColor);
        }

        @Override public void draw(Canvas canvas) {
            Rect b = getBounds();
            float inset = stroke * 0.5f;
            boundsF.set(b.left + inset, b.top + inset, b.right - inset, b.bottom - inset);
            float r = Math.min(radius, Math.min(boundsF.width(), boundsF.height()) * 0.5f);
            canvas.drawRoundRect(boundsF, r, r, fillPaint);
            canvas.drawRoundRect(boundsF, r, r, borderPaint);
            float rimY = b.top + stroke * 1.5f;
            float rimInset = Math.max(r * 0.72f, stroke * 2f);
            if (b.right - rimInset > b.left + rimInset) {
                canvas.drawLine(b.left + rimInset, rimY, b.right - rimInset, rimY, rimPaint);
            }
        }

        @Override public void getOutline(android.graphics.Outline outline) {
            Rect b = getBounds();
            float r = Math.min(radius, Math.min(b.width(), b.height()) * 0.5f);
            outline.setRoundRect(b, r);
        }

        @Override public void setAlpha(int alpha) {
            fillPaint.setAlpha(alpha);
            borderPaint.setAlpha(alpha);
            rimPaint.setAlpha(alpha);
        }

        @Override public void setColorFilter(ColorFilter colorFilter) {
            fillPaint.setColorFilter(colorFilter);
            borderPaint.setColorFilter(colorFilter);
            rimPaint.setColorFilter(colorFilter);
        }

        @SuppressWarnings("deprecation")
        @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
    }
}
