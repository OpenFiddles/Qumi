package org.openfiddles.qumi;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.view.View;
import org.json.JSONObject;
import java.util.List;
import java.util.Locale;

/**
 * Live stats graphs for the Java fallback UI, drawn from qq's real
 * /api/stats values (no fake data):
 *  - brain counts (chunks/associations/transitions/compounds/
 *    exchanges) as log-scale bars, exact numbers labeled
 *  - feelings 0..1 bars (curiosity/energy/confidence) + mood
 *    -1..1 diverging bar
 *  - qu-hormones (dopamine/serotonin/cortisol/melatonin) 0..1
 *  - heartbeat bpm bar
 *  - history line (chunks over recorded snapshots, StatsHistory)
 */
public class StatsChartView extends View {
    private JSONObject stats;
    private List<StatsHistory.Point> history;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final int fg, muted, accent, surface;

    public StatsChartView(Context c) {
        super(c);
        fg = Appearance.text(c);
        muted = Appearance.muted(c);
        accent = Appearance.accent(c);
        surface = Appearance.surface(c);
    }

    public void setData(JSONObject stats, List<StatsHistory.Point> history) {
        this.stats = stats;
        this.history = history;
        requestLayout();
        invalidate();
    }

    private float dp(float v) {
        return v * getResources().getDisplayMetrics().density;
    }

    /** Text size in sp, so the phone font scale grows it (issue #12). */
    private float sp(float v) {
        return A11yState.spPx(v, getResources().getDisplayMetrics().scaledDensity);
    }

    private float fontScale() {
        android.util.DisplayMetrics m = getResources().getDisplayMetrics();
        return Math.max(1f, m.scaledDensity / Math.max(0.1f, m.density));
    }

    // Line steps follow the text height so large text does not overlap.
    private float sectionStep() { return Math.max(dp(26), sp(16) + dp(10)); }
    private float rowStep() { return Math.max(dp(24), sp(13) + dp(11)); }

    @Override protected void onMeasure(int wSpec, int hSpec) {
        int w = MeasureSpec.getSize(wSpec);
        // Grow the chart height with the phone font scale.
        int h = (int) (dp(620) * (0.5f + 0.5f * fontScale()));
        setMeasuredDimension(w, h);
    }

    @Override protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        if (stats == null) return;
        float x = dp(4), w = getWidth() - dp(8);
        float y = dp(8);
        y = section(canvas, x, y, "Brain (log scale, exact counts labeled)");
        y = countBar(canvas, x, y, w, "Chunks", stats.optLong("chunks"));
        y = countBar(canvas, x, y, w, "Associations", stats.optLong("associations"));
        y = countBar(canvas, x, y, w, "Transitions", stats.optLong("transitions"));
        y = countBar(canvas, x, y, w, "Compounds", stats.optLong("compounds"));
        y = countBar(canvas, x, y, w, "Exchanges", stats.optLong("exchanges"));
        y = countBar(canvas, x, y, w, "Sources", stats.optLong("sources"));

        y = section(canvas, x, y + dp(8), "Feelings");
        y = moodBar(canvas, x, y, w, stats.optDouble("mood"));
        y = unitBar(canvas, x, y, w, "Curiosity", stats.optDouble("curiosity"));
        y = unitBar(canvas, x, y, w, "Energy", stats.optDouble("energy"));
        y = unitBar(canvas, x, y, w, "Hunger", stats.optDouble("hunger"));
        y = unitBar(canvas, x, y, w, "Confidence", stats.optDouble("confidence"));

        y = section(canvas, x, y + dp(8), "Qu-hormones");
        y = unitBar(canvas, x, y, w, "Dopamine", stats.optDouble("qu_dopamine"));
        y = unitBar(canvas, x, y, w, "Serotonin", stats.optDouble("qu_serotonin"));
        y = unitBar(canvas, x, y, w, "Cortisol", stats.optDouble("qu_cortisol"));
        y = unitBar(canvas, x, y, w, "Melatonin (sleep)", stats.optDouble("qu_melatonin"));

        y = section(canvas, x, y + dp(8), "Body");
        double bpm = stats.optDouble("heartbeat_bpm");
        y = bar(canvas, x, y, w, "Heartbeat",
                String.format(Locale.US, "%.0f bpm", bpm),
                Math.max(0, Math.min(1, (bpm - 30) / 120.0)));

        y = section(canvas, x, y + dp(8),
                "Chunks history (recorded on this phone)");
        historyChart(canvas, x, y, w, dp(110));
    }

    private float section(Canvas canvas, float x, float y, String title) {
        paint.setColor(fg);
        paint.setTextSize(sp(16));
        paint.setTypeface(android.graphics.Typeface.DEFAULT_BOLD);
        canvas.drawText(title, x, y + sp(16), paint);
        paint.setTypeface(android.graphics.Typeface.DEFAULT);
        return y + sectionStep();
    }

    private float countBar(Canvas canvas, float x, float y, float w,
                           String label, long value) {
        double frac = value <= 0 ? 0
                : Math.log10(value + 1) / Math.log10(100_001);
        return bar(canvas, x, y, w, label, String.valueOf(value),
                Math.min(1, frac));
    }

    private float unitBar(Canvas canvas, float x, float y, float w,
                          String label, double value) {
        return bar(canvas, x, y, w, label,
                String.format(Locale.US, "%.2f", value),
                Math.max(0, Math.min(1, value)));
    }

    private float bar(Canvas canvas, float x, float y, float w,
                      String label, String valueText, double frac) {
        float labelW = dp(130);
        paint.setTextSize(sp(13));
        paint.setColor(fg);
        float textY = y + sp(13);
        canvas.drawText(label, x, textY, paint);
        float barX = x + labelW;
        float barW = w - labelW - dp(64);
        float barH = Math.max(dp(14), sp(13) * 0.8f);
        paint.setColor(surface);
        canvas.drawRoundRect(barX, y + dp(2), barX + barW, y + dp(2) + barH,
                dp(7), dp(7), paint);
        paint.setColor(accent);
        if (frac > 0) {
            canvas.drawRoundRect(barX, y + dp(2),
                    barX + (float) (barW * frac), y + dp(2) + barH, dp(7), dp(7), paint);
        }
        paint.setColor(muted);
        canvas.drawText(valueText, barX + barW + dp(8), textY, paint);
        return y + rowStep();
    }

    private float moodBar(Canvas canvas, float x, float y, float w, double mood) {
        float labelW = dp(130);
        paint.setTextSize(sp(13));
        paint.setColor(fg);
        float textY = y + sp(13);
        canvas.drawText("Mood", x, textY, paint);
        float barX = x + labelW;
        float barW = w - labelW - dp(64);
        float mid = barX + barW / 2;
        float barH = Math.max(dp(14), sp(13) * 0.8f);
        paint.setColor(surface);
        canvas.drawRoundRect(barX, y + dp(2), barX + barW, y + dp(2) + barH,
                dp(7), dp(7), paint);
        paint.setColor(mood >= 0 ? accent : 0xFF7B5CD6);
        float end = mid + (float) (barW / 2 * Math.max(-1, Math.min(1, mood)));
        canvas.drawRoundRect(Math.min(mid, end), y + dp(2),
                Math.max(mid, end), y + dp(2) + barH, dp(7), dp(7), paint);
        paint.setColor(muted);
        canvas.drawText(String.format(Locale.US, "%+.2f", mood),
                barX + barW + dp(8), textY, paint);
        return y + rowStep();
    }

    private void historyChart(Canvas canvas, float x, float y, float w, float h) {
        paint.setColor(surface);
        canvas.drawRoundRect(x, y, x + w, y + h, dp(12), dp(12), paint);
        if (history == null || history.size() < 2) {
            paint.setColor(muted);
            paint.setTextSize(sp(13));
            float step = Math.max(dp(20), sp(13) + dp(8));
            canvas.drawText("Open Live a few times over days — her growth",
                    x + dp(12), y + dp(6) + sp(13), paint);
            canvas.drawText("line records real snapshots here.",
                    x + dp(12), y + dp(6) + sp(13) + step, paint);
            if (history != null && history.size() == 1) {
                canvas.drawText("1 point so far: " + history.get(0).chunks + " chunks",
                        x + dp(12), y + dp(6) + sp(13) + step * 2, paint);
            }
            return;
        }
        long max = 1;
        for (StatsHistory.Point p : history) max = Math.max(max, p.chunks);
        paint.setColor(accent);
        paint.setStrokeWidth(dp(2.5f));
        paint.setStyle(Paint.Style.STROKE);
        android.graphics.Path path = new android.graphics.Path();
        for (int i = 0; i < history.size(); i++) {
            float px = x + dp(10) + (w - dp(20)) * i / (history.size() - 1);
            float py = y + h - dp(14)
                    - (h - dp(34)) * history.get(i).chunks / (float) max;
            if (i == 0) path.moveTo(px, py); else path.lineTo(px, py);
        }
        canvas.drawPath(path, paint);
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(muted);
        paint.setTextSize(sp(12));
        canvas.drawText(history.get(0).chunks + " → "
                        + history.get(history.size() - 1).chunks + " chunks · "
                        + history.size() + " snapshots",
                x + dp(12), y + dp(18), paint);
    }
}
