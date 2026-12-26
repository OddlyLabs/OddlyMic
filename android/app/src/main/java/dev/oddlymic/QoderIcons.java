package dev.oddlymic;

import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.drawable.Drawable;

final class QoderIcons {
    enum Glyph {
        MIC,
        LINK,
        SHIELD,
        PALETTE,
        QR,
        KEY,
        SUN,
        MOON,
        MONITOR,
        CHECK,
        COLLAPSE,
        BRAND_MARK
    }

    static Drawable icon(Glyph glyph, int color, int sizePx) {
        return new VectorIconDrawable(glyph, color, sizePx);
    }

    private static final class VectorIconDrawable extends Drawable {
        private final Glyph glyph;
        private final int sizePx;
        private final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path path = new Path();
        private final RectF rect = new RectF();

        VectorIconDrawable(Glyph glyph, int color, int sizePx) {
            this.glyph = glyph;
            this.sizePx = sizePx;
            stroke.setStyle(Paint.Style.STROKE);
            stroke.setStrokeCap(Paint.Cap.ROUND);
            stroke.setStrokeJoin(Paint.Join.ROUND);
            stroke.setColor(color);
            fill.setStyle(Paint.Style.FILL);
            fill.setColor(color);
        }

        @Override public int getIntrinsicWidth() { return sizePx; }
        @Override public int getIntrinsicHeight() { return sizePx; }

        @Override public void draw(Canvas canvas) {
            Rect b = getBounds();
            float w = b.width();
            float h = b.height();
            float side = Math.min(w, h);
            if (side <= 0f) return;
            float s = side / 24f;
            float ox = b.left + (w - side) * 0.5f;
            float oy = b.top + (h - side) * 0.5f;

            canvas.save();
            canvas.translate(ox, oy);
            stroke.setStrokeWidth(Math.max(1.5f, 1.85f * s));
            path.reset();

            switch (glyph) {
                case MIC:
                    drawMic(canvas, s);
                    break;
                case LINK:
                    drawLink(canvas, s);
                    break;
                case SHIELD:
                    drawShield(canvas, s);
                    break;
                case PALETTE:
                    drawPalette(canvas, s);
                    break;
                case QR:
                    drawQr(canvas, s);
                    break;
                case KEY:
                    drawKey(canvas, s);
                    break;
                case SUN:
                    drawSun(canvas, s);
                    break;
                case MOON:
                    drawMoon(canvas, s);
                    break;
                case MONITOR:
                    drawMonitor(canvas, s);
                    break;
                case CHECK:
                    drawCheck(canvas, s);
                    break;
                case COLLAPSE:
                    drawCollapse(canvas, s);
                    break;
                case BRAND_MARK:
                    drawBrandMark(canvas, s);
                    break;
            }
            canvas.restore();
        }

        private void drawMic(Canvas c, float s) {
            rect.set(9f * s, 3f * s, 15f * s, 13.5f * s);
            c.drawRoundRect(rect, 3f * s, 3f * s, stroke);
            rect.set(5.5f * s, 6f * s, 18.5f * s, 17f * s);
            c.drawArc(rect, 0f, 180f, false, stroke);
            c.drawLine(12f * s, 17f * s, 12f * s, 21f * s, stroke);
            c.drawLine(8.5f * s, 21f * s, 15.5f * s, 21f * s, stroke);
        }

        private void drawLink(Canvas c, float s) {
            path.moveTo(10f * s, 13f * s);
            path.cubicTo(9.4f * s, 12.2f * s, 9.4f * s, 10.7f * s, 10.3f * s, 9.8f * s);
            path.lineTo(13.8f * s, 6.3f * s);
            path.cubicTo(15.2f * s, 4.9f * s, 17.4f * s, 4.9f * s, 18.8f * s, 6.3f * s);
            path.cubicTo(20.2f * s, 7.7f * s, 20.2f * s, 9.9f * s, 18.8f * s, 11.3f * s);
            path.lineTo(17f * s, 13.1f * s);
            c.drawPath(path, stroke);

            path.reset();
            path.moveTo(14f * s, 11f * s);
            path.cubicTo(14.6f * s, 11.8f * s, 14.6f * s, 13.3f * s, 13.7f * s, 14.2f * s);
            path.lineTo(10.2f * s, 17.7f * s);
            path.cubicTo(8.8f * s, 19.1f * s, 6.6f * s, 19.1f * s, 5.2f * s, 17.7f * s);
            path.cubicTo(3.8f * s, 16.3f * s, 3.8f * s, 14.1f * s, 5.2f * s, 12.7f * s);
            path.lineTo(7f * s, 10.9f * s);
            c.drawPath(path, stroke);
        }

        private void drawShield(Canvas c, float s) {
            path.moveTo(12f * s, 3f * s);
            path.lineTo(19.5f * s, 6.2f * s);
            path.lineTo(19.5f * s, 11.6f * s);
            path.cubicTo(19.5f * s, 16.5f * s, 16.2f * s, 19.8f * s, 12f * s, 21.3f * s);
            path.cubicTo(7.8f * s, 19.8f * s, 4.5f * s, 16.5f * s, 4.5f * s, 11.6f * s);
            path.lineTo(4.5f * s, 6.2f * s);
            path.close();
            c.drawPath(path, stroke);

            path.reset();
            path.moveTo(9f * s, 12.2f * s);
            path.lineTo(11.1f * s, 14.3f * s);
            path.lineTo(15.2f * s, 10.1f * s);
            c.drawPath(path, stroke);
        }

        private void drawPalette(Canvas c, float s) {
            path.moveTo(12f * s, 3.2f * s);
            path.cubicTo(7.1f * s, 3.2f * s, 3.2f * s, 7.1f * s, 3.2f * s, 12f * s);
            path.cubicTo(3.2f * s, 16.9f * s, 7.1f * s, 20.8f * s, 12f * s, 20.8f * s);
            path.cubicTo(13.6f * s, 20.8f * s, 14.7f * s, 19.8f * s, 14.7f * s, 18.4f * s);
            path.cubicTo(14.7f * s, 17.8f * s, 14.4f * s, 17.2f * s, 14.1f * s, 16.8f * s);
            path.cubicTo(13.8f * s, 16.3f * s, 13.7f * s, 15.8f * s, 13.9f * s, 15.3f * s);
            path.cubicTo(14.2f * s, 14.7f * s, 14.8f * s, 14.3f * s, 15.6f * s, 14.3f * s);
            path.lineTo(17.7f * s, 14.3f * s);
            path.cubicTo(19.6f * s, 14.3f * s, 20.8f * s, 12.9f * s, 20.8f * s, 11.1f * s);
            path.cubicTo(20.8f * s, 6.7f * s, 16.9f * s, 3.2f * s, 12f * s, 3.2f * s);
            path.close();
            c.drawPath(path, stroke);

            c.drawCircle(7.8f * s, 11.4f * s, 1.15f * s, fill);
            c.drawCircle(10.3f * s, 7.9f * s, 1.15f * s, fill);
            c.drawCircle(14.5f * s, 7.9f * s, 1.15f * s, fill);
            c.drawCircle(16.7f * s, 10.9f * s, 1.15f * s, fill);
        }

        private void drawQr(Canvas c, float s) {
            rect.set(3.5f * s, 3.5f * s, 10f * s, 10f * s);
            c.drawRoundRect(rect, 1.4f * s, 1.4f * s, stroke);
            rect.set(14f * s, 3.5f * s, 20.5f * s, 10f * s);
            c.drawRoundRect(rect, 1.4f * s, 1.4f * s, stroke);
            rect.set(3.5f * s, 14f * s, 10f * s, 20.5f * s);
            c.drawRoundRect(rect, 1.4f * s, 1.4f * s, stroke);

            c.drawRect(5.8f * s, 5.8f * s, 7.7f * s, 7.7f * s, fill);
            c.drawRect(16.3f * s, 5.8f * s, 18.2f * s, 7.7f * s, fill);
            c.drawRect(5.8f * s, 16.3f * s, 7.7f * s, 18.2f * s, fill);

            c.drawLine(14f * s, 14f * s, 16.5f * s, 14f * s, stroke);
            c.drawLine(14f * s, 17.5f * s, 14f * s, 20.5f * s, stroke);
            c.drawLine(17.5f * s, 17.2f * s, 20.5f * s, 17.2f * s, stroke);
            c.drawLine(17.5f * s, 20.5f * s, 20.5f * s, 20.5f * s, stroke);
            c.drawLine(20.5f * s, 14f * s, 20.5f * s, 14.5f * s, stroke);
        }

        private void drawKey(Canvas c, float s) {
            c.drawCircle(8f * s, 12f * s, 4f * s, stroke);
            c.drawLine(12f * s, 12f * s, 20.5f * s, 12f * s, stroke);
            c.drawLine(17f * s, 12f * s, 17f * s, 15.2f * s, stroke);
            c.drawLine(20f * s, 12f * s, 20f * s, 14.7f * s, stroke);
        }

        private void drawSun(Canvas c, float s) {
            c.drawCircle(12f * s, 12f * s, 4f * s, stroke);
            float[] angles = {0, 45, 90, 135, 180, 225, 270, 315};
            for (float a : angles) {
                double rad = Math.toRadians(a);
                float cos = (float) Math.cos(rad);
                float sin = (float) Math.sin(rad);
                c.drawLine(12f * s + cos * 6.8f * s, 12f * s + sin * 6.8f * s,
                        12f * s + cos * 9.2f * s, 12f * s + sin * 9.2f * s, stroke);
            }
        }

        private void drawMoon(Canvas c, float s) {
            path.moveTo(19.5f * s, 14.3f * s);
            path.cubicTo(17.8f * s, 17.9f * s, 13.7f * s, 19.9f * s, 9.7f * s, 18.8f * s);
            path.cubicTo(5.6f * s, 17.6f * s, 3.3f * s, 13.3f * s, 4.5f * s, 9.2f * s);
            path.cubicTo(5.5f * s, 6f * s, 8.2f * s, 3.9f * s, 11.4f * s, 3.7f * s);
            path.cubicTo(9.8f * s, 6.2f * s, 9.9f * s, 9.6f * s, 12f * s, 12f * s);
            path.cubicTo(14.1f * s, 14.3f * s, 17.2f * s, 15.1f * s, 19.5f * s, 14.3f * s);
            path.close();
            c.drawPath(path, stroke);
        }

        private void drawMonitor(Canvas c, float s) {
            rect.set(3.2f * s, 4.5f * s, 20.8f * s, 16f * s);
            c.drawRoundRect(rect, 2f * s, 2f * s, stroke);
            c.drawLine(12f * s, 16f * s, 12f * s, 19.5f * s, stroke);
            c.drawLine(8.2f * s, 19.5f * s, 15.8f * s, 19.5f * s, stroke);
        }

        private void drawCheck(Canvas c, float s) {
            stroke.setStrokeWidth(Math.max(2f, 2.3f * s));
            path.moveTo(5.5f * s, 12.4f * s);
            path.lineTo(10.1f * s, 17f * s);
            path.lineTo(18.8f * s, 7.6f * s);
            c.drawPath(path, stroke);
        }

        private void drawCollapse(Canvas c, float s) {
            c.drawLine(7f * s, 10.5f * s, 12f * s, 15f * s, stroke);
            c.drawLine(12f * s, 15f * s, 17f * s, 10.5f * s, stroke);
            c.drawLine(8.5f * s, 18.2f * s, 15.5f * s, 18.2f * s, stroke);
        }

        private void drawBrandMark(Canvas c, float s) {
            stroke.setStrokeWidth(Math.max(1.8f, 2.1f * s));
            rect.set(9.2f * s, 4.2f * s, 14.8f * s, 13f * s);
            c.drawRoundRect(rect, 2.8f * s, 2.8f * s, stroke);
            rect.set(6f * s, 6.8f * s, 18f * s, 16.8f * s);
            c.drawArc(rect, 12f, 156f, false, stroke);
            c.drawLine(12f * s, 16.8f * s, 12f * s, 19.8f * s, stroke);
            c.drawLine(3.2f * s, 10f * s, 3.2f * s, 13.6f * s, stroke);
            c.drawLine(20.8f * s, 10f * s, 20.8f * s, 13.6f * s, stroke);
        }

        @Override public void setAlpha(int alpha) {
            stroke.setAlpha(alpha);
            fill.setAlpha(alpha);
        }

        @Override public void setColorFilter(ColorFilter colorFilter) {
            stroke.setColorFilter(colorFilter);
            fill.setColorFilter(colorFilter);
        }

        @SuppressWarnings("deprecation")
        @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
    }

    private QoderIcons() { }
}
