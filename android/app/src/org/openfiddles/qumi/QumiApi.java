package org.openfiddles.qumi;

import android.content.Context;
import android.net.Uri;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.BufferedReader;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.List;

/** Native client for qq serve. No WebView anywhere in the main UI.
 *
 *  Streaming: tries POST /api/say/stream first (SSE `data:` lines or
 *  NDJSON, each carrying {"token": "..."} / {"reply": "..."} /
 *  plain text). If this qq build has no streaming endpoint (404),
 *  falls back to POST /api/say and reveals the reply token-by-token
 *  locally — and says so in the UI via {@link SayResult#streamed}
 *  being false, so the fallback is labeled, never faked as live. */
public final class QumiApi {
    private QumiApi() {}

    public interface TokenListener { void onToken(String partialReply); }

    public static final class SayResult {
        public String reply = "";
        public String think = "";
        public boolean streamed = false;
        public String error = null;
    }

    private static HttpURLConnection conn(Context c, String path, String method)
            throws Exception {
        HttpURLConnection conn = (HttpURLConnection)
                new URL(QumiServer.baseUrl() + path).openConnection();
        conn.setConnectTimeout(4000);
        conn.setReadTimeout(60000);
        conn.setRequestMethod(method);
        String t = QumiServer.token(c);
        if (!t.isEmpty()) conn.setRequestProperty("X-QQ-Token", t);
        return conn;
    }

    public static JSONObject getJson(Context c, String path) throws Exception {
        HttpURLConnection conn = conn(c, path, "GET");
        int code = conn.getResponseCode();
        String body = read(code >= 400 ? conn.getErrorStream() : conn.getInputStream());
        if (code != 200) throw new Exception("HTTP " + code + " " + path + ": " + body);
        return new JSONObject(body);
    }

    public static JSONObject postJson(Context c, String path, JSONObject payload)
            throws Exception {
        HttpURLConnection conn = conn(c, path, "POST");
        conn.setDoOutput(true);
        conn.setRequestProperty("Content-Type", "application/json");
        try (OutputStream os = conn.getOutputStream()) {
            os.write(payload.toString().getBytes("UTF-8"));
        }
        int code = conn.getResponseCode();
        String body = read(code >= 400 ? conn.getErrorStream() : conn.getInputStream());
        if (code < 200 || code >= 300) throw new Exception("HTTP " + code + " " + path + ": " + body);
        return body.trim().isEmpty() ? new JSONObject() : new JSONObject(body);
    }

    private static String read(InputStream in) throws Exception {
        if (in == null) return "";
        StringBuilder sb = new StringBuilder();
        byte[] buf = new byte[8192]; int n;
        while ((n = in.read(buf)) != -1) sb.append(new String(buf, 0, n, "UTF-8"));
        return sb.toString();
    }

    /** Talk to Qumi (target "qumi") or a QBit by name. Blocking; call
     *  off the UI thread. onToken receives the growing partial reply. */
    public static SayResult say(Context c, String target, String text,
                                TokenListener onToken) {
        SayResult r = new SayResult();
        boolean qbit = target != null && !"qumi".equals(target);
        String streamPath = qbit
                ? "/api/qbit/" + Uri.encode(target) + "/say/stream"
                : "/api/say/stream";
        String sayPath = qbit
                ? "/api/qbit/" + Uri.encode(target) + "/say"
                : "/api/say";
        try {
            JSONObject payload = new JSONObject().put("text", text);
            HttpURLConnection conn = conn(c, streamPath, "POST");
            conn.setDoOutput(true);
            conn.setRequestProperty("Content-Type", "application/json");
            conn.setRequestProperty("Accept", "text/event-stream, application/x-ndjson");
            try (OutputStream os = conn.getOutputStream()) {
                os.write(payload.toString().getBytes("UTF-8"));
            }
            int code = conn.getResponseCode();
            if (code == 200) {
                StringBuilder partial = new StringBuilder();
                try (BufferedReader br = new BufferedReader(new InputStreamReader(
                        conn.getInputStream(), "UTF-8"))) {
                    String line;
                    while ((line = br.readLine()) != null) {
                        String data = line.trim();
                        if (data.startsWith("data:")) data = data.substring(5).trim();
                        if (data.isEmpty() || "[DONE]".equals(data)) continue;
                        String piece = null;
                        if (data.startsWith("{")) {
                            JSONObject o = new JSONObject(data);
                            // qq NDJSON: {"type":"think"|"token","text":...}
                            // then {"type":"done","reply":...}.
                            String type = o.optString("type", "");
                            if ("token".equals(type)) piece = o.optString("text");
                            else if ("think".equals(type)) {
                                r.think = (r.think.isEmpty() ? "" : r.think + "\n")
                                        + o.optString("text");
                            } else if ("done".equals(type) || o.has("reply")) {
                                r.reply = o.optString("reply", r.reply);
                                if (o.has("think") && r.think.isEmpty())
                                    r.think = o.optString("think");
                            } else if (o.has("token")) piece = o.optString("token");
                            else if (o.has("delta")) piece = o.optString("delta");
                            if (o.has("error")) r.error = o.optString("error");
                        } else {
                            piece = data;
                        }
                        if (piece != null && !piece.isEmpty()) {
                            if (partial.length() > 0
                                    && !partial.toString().endsWith(" ")
                                    && !piece.startsWith(" ")) partial.append(' ');
                            partial.append(piece);
                            if (onToken != null) onToken.onToken(partial.toString());
                        }
                    }
                }
                if (r.reply.isEmpty()) r.reply = partial.toString();
                if (!r.reply.isEmpty() || r.error != null) {
                    r.streamed = true;
                    return r;
                }
                // Empty stream body: treat as no streaming endpoint.
            }
            // Fallback (labeled): whole-reply endpoint, local reveal.
            JSONObject resp = postJson(c, sayPath, payload);
            r.reply = resp.optString("reply", "");
            r.think = resp.optString("think", "");
            r.streamed = false;
            if (onToken != null && !r.reply.isEmpty()) {
                String[] words = r.reply.split(" ");
                StringBuilder partial = new StringBuilder();
                for (String w : words) {
                    if (partial.length() > 0) partial.append(' ');
                    partial.append(w);
                    onToken.onToken(partial.toString());
                    try { Thread.sleep(28); } catch (InterruptedException e) {
                        Thread.currentThread().interrupt(); break;
                    }
                }
            }
            return r;
        } catch (Exception e) {
            r.error = e.getMessage();
            return r;
        }
    }

    public static final class QBitInfo {
        public String name; public long chunks; public double mood; public long exchanges;
    }

    public static boolean qbitsEnabled(Context c) {
        try { return getJson(c, "/api/qbits").optBoolean("enabled", false); }
        catch (Exception e) { return false; }
    }

    public static List<QBitInfo> qbits(Context c) {
        List<QBitInfo> out = new ArrayList<>();
        try {
            JSONArray arr = getJson(c, "/api/qbits").optJSONArray("qbits");
            if (arr != null) for (int i = 0; i < arr.length(); i++) {
                JSONObject o = arr.getJSONObject(i);
                QBitInfo q = new QBitInfo();
                q.name = o.optString("name", "qbit");
                q.chunks = o.optLong("chunks", 0);
                q.mood = o.optDouble("mood", 0);
                q.exchanges = o.optLong("exchanges", 0);
                out.add(q);
            }
        } catch (Exception ignored) {}
        return out;
    }

    /** Create a QBit via the qq CLI (opt-in gate lives in qq itself:
     *  refuses unless qbits_enabled). Never overwrites a sibling. */
    public static String createQBit(Context c, String name, String topic) throws Exception {
        // Prefer the server API (POST /api/qbits, opt-in gated in
        // qq); fall back to the CLI on older qq builds.
        try {
            String text = (topic == null || topic.trim().isEmpty())
                    ? name : name + "|" + topic.trim();
            JSONObject resp = postJson(c, "/api/qbits",
                    new JSONObject().put("text", text));
            return resp.optString("report", "QBit " + name + " created");
        } catch (Exception apiError) {
            if (topic == null || topic.trim().isEmpty())
                return QumiService.runQq(c, "qbit", "spawn", name, "--blank");
            return QumiService.runQq(c, "qbit", "spawn", name,
                    "--from-topic", topic.trim());
        }
    }

    /** Recent server-side sessions (preview lines) for the drawer.
     *  Local ChatStore sessions remain the restore source of truth. */
    public static List<String[]> serverSessions(Context c) {
        List<String[]> out = new ArrayList<>();
        try {
            JSONArray arr = getJson(c, "/api/sessions").optJSONArray("sessions");
            if (arr != null) for (int i = 0; i < arr.length(); i++) {
                JSONObject o = arr.getJSONObject(i);
                out.add(new String[]{o.optString("id", ""),
                        o.optString("preview", ""), String.valueOf(o.optLong("lines", 0))});
            }
        } catch (Exception ignored) {}
        return out;
    }

    public static boolean sleeping(Context c) {
        try { return getJson(c, "/api/stats").optBoolean("sleeping", false); }
        catch (Exception e) { return false; }
    }
}
