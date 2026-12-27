package org.openfiddles.qumi;

import android.content.Context;
import org.json.JSONArray;
import org.json.JSONObject;
import java.util.ArrayList;
import java.util.List;

/**
 * Real stats history for the Live graphs. qq's /api/stats is a
 * snapshot (no time series), so the app records each observed
 * snapshot on-device when Live is opened / refreshed. Graphs draw
 * only these recorded points — never invented data. Capped at
 * 240 points, min 60s apart unless values changed a lot.
 */
public final class StatsHistory {
    private StatsHistory() {}

    public static final class Point {
        public long at;
        public long chunks, associations, exchanges;
        public double mood, curiosity, energy, heartbeat;
    }

    public static synchronized void record(Context c, JSONObject stats) {
        try {
            JSONArray arr = load(c);
            long now = System.currentTimeMillis();
            if (arr.length() > 0) {
                JSONObject last = arr.getJSONObject(arr.length() - 1);
                boolean same = last.optLong("chunks") == stats.optLong("chunks")
                        && last.optLong("exchanges") == stats.optLong("exchanges");
                if (same && now - last.optLong("at") < 5 * 60_000) return;
            }
            JSONObject o = new JSONObject();
            o.put("at", now);
            o.put("chunks", stats.optLong("chunks"));
            o.put("associations", stats.optLong("associations"));
            o.put("exchanges", stats.optLong("exchanges"));
            o.put("mood", stats.optDouble("mood"));
            o.put("curiosity", stats.optDouble("curiosity"));
            o.put("energy", stats.optDouble("energy"));
            o.put("heartbeat", stats.optDouble("heartbeat_bpm"));
            arr.put(o);
            while (arr.length() > 240) arr.remove(0);
            QumiService.prefs(c).edit().putString("stats_history", arr.toString()).apply();
        } catch (Exception ignored) {}
    }

    private static JSONArray load(Context c) {
        try {
            return new JSONArray(QumiService.prefs(c).getString("stats_history", "[]"));
        } catch (Exception e) { return new JSONArray(); }
    }

    public static synchronized List<Point> points(Context c) {
        List<Point> out = new ArrayList<>();
        JSONArray arr = load(c);
        for (int i = 0; i < arr.length(); i++) {
            JSONObject o = arr.optJSONObject(i);
            if (o == null) continue;
            Point p = new Point();
            p.at = o.optLong("at");
            p.chunks = o.optLong("chunks");
            p.associations = o.optLong("associations");
            p.exchanges = o.optLong("exchanges");
            p.mood = o.optDouble("mood");
            p.curiosity = o.optDouble("curiosity");
            p.energy = o.optDouble("energy");
            p.heartbeat = o.optDouble("heartbeat");
            out.add(p);
        }
        return out;
    }
}
