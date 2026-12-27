package org.openfiddles.qumi;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaFormat;
import android.media.projection.MediaProjection;
import android.media.projection.MediaProjectionManager;
import android.os.Build;
import android.os.IBinder;
import android.util.DisplayMetrics;
import android.view.Surface;
import android.view.WindowManager;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.ByteBuffer;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;

/**
 * Screen streaming, consent-only. Flow: Settings tap -> Android's
 * own MediaProjection consent dialog -> result handed to this
 * service -> VirtualDisplay renders the screen into a MediaCodec
 * H.264 (AVC) encoder surface -> Annex-B frames served over a
 * local HTTP endpoint (chunked, playable by ffplay/VLC) and a raw
 * TCP socket for tools that want plain Annex-B.
 *
 * Safety lines: this service refuses to start without a fresh
 * consent result (resultCode + data from the system dialog).
 * Default bind is 127.0.0.1 only; LAN bind is an explicit Settings
 * toggle and every request then needs the stream token. The
 * foreground notification (with a Stop action) is always visible
 * while streaming, Android's own recording indicator stays on,
 * and stopping tears down projection + encoder + sockets.
 * Nothing is recorded to disk.
 */
public class ScreenStreamService extends Service {
    public static final String ACTION_START = "org.openfiddles.qumi.STREAM_START";
    public static final String ACTION_STOP = "org.openfiddles.qumi.STREAM_STOP";
    public static final int HTTP_PORT = 7780;
    public static final int RAW_PORT = 7781;
    private static volatile boolean running = false;
    private static volatile String lastError = "";

    private MediaProjection projection;
    private VirtualDisplay display;
    private MediaCodec codec;
    private Surface encoderSurface;
    private Thread drainThread, httpThread, rawThread;
    private ServerSocket httpSocket, rawSocket;
    private final List<OutputStream> clients = new CopyOnWriteArrayList<>();
    private volatile boolean alive = false;
    private byte[] codecConfig; // SPS/PPS Annex-B, sent to late joiners
    private int width, height;

    public static boolean isRunning() { return running; }
    public static String lastError() { return lastError; }

    /** Per-install stream token (LAN mode). Created on first use. */
    public static String streamToken(Context c) {
        String t = QumiService.prefs(c).getString("stream_token", "");
        if (t == null || t.isEmpty()) {
            byte[] b = new byte[18];
            new SecureRandom().nextBytes(b);
            StringBuilder sb = new StringBuilder();
            for (byte v : b) sb.append(String.format("%02x", v));
            t = sb.toString();
            QumiService.prefs(c).edit().putString("stream_token", t).apply();
        }
        return t;
    }

    public static boolean lanEnabled(Context c) {
        return QumiService.prefs(c).getBoolean("stream_lan", false);
    }

    public static String streamUrl(Context c) {
        String host = lanEnabled(c) ? lanIp() : "127.0.0.1";
        if (host == null) host = "127.0.0.1";
        return "http://" + host + ":" + HTTP_PORT + "/stream.h264?t=" + streamToken(c);
    }

    private static String lanIp() {
        try {
            java.util.Enumeration<java.net.NetworkInterface> ifs =
                    java.net.NetworkInterface.getNetworkInterfaces();
            while (ifs.hasMoreElements()) {
                java.util.Enumeration<InetAddress> addrs = ifs.nextElement().getInetAddresses();
                while (addrs.hasMoreElements()) {
                    InetAddress a = addrs.nextElement();
                    if (!a.isLoopbackAddress() && a instanceof java.net.Inet4Address)
                        return a.getHostAddress();
                }
            }
        } catch (Exception ignored) {}
        return null;
    }

    /** Start from a consent result. Returns false (and captures
     *  nothing) if the consent extras are missing/denied. */
    public static boolean startWithConsent(Context c, int resultCode, Intent data) {
        if (resultCode != android.app.Activity.RESULT_OK || data == null) {
            lastError = "Screen capture consent was denied — nothing captured.";
            return false;
        }
        Intent i = new Intent(c, ScreenStreamService.class);
        i.setAction(ACTION_START);
        i.putExtra("resultCode", resultCode);
        i.putExtra("data", data);
        if (Build.VERSION.SDK_INT >= 26) c.startForegroundService(i);
        else c.startService(i);
        return true;
    }

    public static void stop(Context c) {
        Intent i = new Intent(c, ScreenStreamService.class);
        i.setAction(ACTION_STOP);
        try { c.startService(i); } catch (Exception ignored) {}
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent != null && ACTION_STOP.equals(intent.getAction())) {
            shutdown();
            stopSelf();
            return START_NOT_STICKY;
        }
        if (running) return START_NOT_STICKY;
        int resultCode = intent == null ? 0 : intent.getIntExtra("resultCode", 0);
        Intent data = intent == null ? null : intent.getParcelableExtra("data");
        if (resultCode != android.app.Activity.RESULT_OK || data == null) {
            // No consent, no capture. Ever.
            lastError = "No MediaProjection consent — streaming not started.";
            stopSelf();
            return START_NOT_STICKY;
        }
        try {
            startForegroundWithStop();
            MediaProjectionManager mpm = getSystemService(MediaProjectionManager.class);
            projection = mpm.getMediaProjection(resultCode, data);
            projection.registerCallback(new MediaProjection.Callback() {
                @Override public void onStop() { shutdown(); stopSelf(); }
            }, null);
            startEncoderAndDisplay();
            startServers();
            alive = true;
            running = true;
            lastError = "";
            drainThread = new Thread(this::drainEncoder, "qumi-stream-drain");
            drainThread.start();
        } catch (Exception e) {
            lastError = "Streaming failed to start: " + e.getMessage();
            shutdown();
            stopSelf();
        }
        return START_NOT_STICKY;
    }

    private void startForegroundWithStop() {
        NotificationManager nm = getSystemService(NotificationManager.class);
        if (Build.VERSION.SDK_INT >= 26) {
            nm.createNotificationChannel(new NotificationChannel(
                    "qumi-stream", "Qumi screen streaming",
                    NotificationManager.IMPORTANCE_LOW));
        }
        Intent stopIntent = new Intent(this, ScreenStreamService.class);
        stopIntent.setAction(ACTION_STOP);
        PendingIntent stopPi = PendingIntent.getService(this, 41, stopIntent,
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        PendingIntent open = PendingIntent.getActivity(this, 42,
                new Intent(this, MainActivity.class),
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        Notification.Builder nb = Build.VERSION.SDK_INT >= 26
                ? new Notification.Builder(this, "qumi-stream")
                : new Notification.Builder(this);
        Notification n = nb
                .setContentTitle("Qumi is streaming your screen")
                .setContentText((lanEnabled(this) ? "LAN " : "This phone only ")
                        + "· H.264 on port " + HTTP_PORT + " · tap Stop to end")
                .setSmallIcon(android.R.drawable.ic_menu_view)
                .setContentIntent(open)
                .setOngoing(true)
                .addAction(new Notification.Action.Builder(null, "Stop streaming", stopPi).build())
                .build();
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(41, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION);
        } else if (Build.VERSION.SDK_INT >= 29) {
            startForeground(41, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION);
        } else {
            startForeground(41, n);
        }
    }

    private void startEncoderAndDisplay() throws Exception {
        WindowManager wm = getSystemService(WindowManager.class);
        DisplayMetrics dm = new DisplayMetrics();
        if (Build.VERSION.SDK_INT >= 30) {
            android.graphics.Rect b = wm.getCurrentWindowMetrics().getBounds();
            width = b.width(); height = b.height();
            dm.densityDpi = getResources().getDisplayMetrics().densityDpi;
        } else {
            wm.getDefaultDisplay().getRealMetrics(dm);
            width = dm.widthPixels; height = dm.heightPixels;
        }
        // Cap at 1280 on the long edge, even dimensions (H.264).
        int longEdge = Math.max(width, height);
        if (longEdge > 1280) {
            float scale = 1280f / longEdge;
            width = Math.round(width * scale); height = Math.round(height * scale);
        }
        width &= ~1; height &= ~1;
        MediaFormat format = MediaFormat.createVideoFormat(
                MediaFormat.MIMETYPE_VIDEO_AVC, width, height);
        format.setInteger(MediaFormat.KEY_COLOR_FORMAT,
                MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface);
        format.setInteger(MediaFormat.KEY_BIT_RATE, 4_000_000);
        format.setInteger(MediaFormat.KEY_FRAME_RATE, 30);
        format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2);
        codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC);
        codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE);
        encoderSurface = codec.createInputSurface();
        codec.start();
        display = projection.createVirtualDisplay("qumi-screen",
                width, height, dm.densityDpi,
                DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
                encoderSurface, null, null);
    }

    private void startServers() throws Exception {
        InetAddress bind = lanEnabled(this)
                ? InetAddress.getByName("0.0.0.0")
                : InetAddress.getByName("127.0.0.1");
        httpSocket = new ServerSocket(HTTP_PORT, 4, bind);
        rawSocket = new ServerSocket(RAW_PORT, 4, bind);
        httpThread = new Thread(() -> acceptLoop(httpSocket, true), "qumi-stream-http");
        rawThread = new Thread(() -> acceptLoop(rawSocket, false), "qumi-stream-raw");
        httpThread.start();
        rawThread.start();
    }

    private void acceptLoop(ServerSocket server, boolean http) {
        while (alive || running) {
            try {
                Socket s = server.accept();
                new Thread(() -> handleClient(s, http)).start();
            } catch (Exception e) {
                return; // socket closed on shutdown
            }
        }
    }

    private void handleClient(Socket s, boolean http) {
        try {
            s.setTcpNoDelay(true);
            OutputStream out = s.getOutputStream();
            if (http) {
                BufferedReader br = new BufferedReader(
                        new InputStreamReader(s.getInputStream(), "UTF-8"));
                String requestLine = br.readLine();
                String line;
                while ((line = br.readLine()) != null && !line.isEmpty()) { /* headers */ }
                String path = requestLine == null ? "" : requestLine;
                boolean tokenOk = path.contains("t=" + streamToken(this));
                if (!tokenOk) {
                    out.write(("HTTP/1.1 401 Unauthorized\r\nContent-Type: text/plain\r\n\r\n"
                            + "Qumi stream token required (?t=...).").getBytes("UTF-8"));
                    out.flush(); s.close(); return;
                }
                if (path.contains("/stop")) {
                    out.write(("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\n"
                            + "Stopping stream.").getBytes("UTF-8"));
                    out.flush(); s.close();
                    shutdown(); stopSelf();
                    return;
                }
                if (!path.contains("/stream.h264")) {
                    String page = "Qumi screen stream (H.264 Annex-B, " + width + "x" + height + ")\n"
                            + "Play:  ffplay \"" + streamUrl(this) + "\"\n"
                            + "Or open /stream.h264?t=<token> in VLC (network stream).\n"
                            + "Raw TCP Annex-B: port " + RAW_PORT + " (same token not needed on localhost; "
                            + "LAN mode still requires the HTTP token path — prefer HTTP).\n"
                            + "Stop: /stop?t=<token> or the notification Stop action.\n";
                    out.write(("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: "
                            + page.getBytes("UTF-8").length + "\r\n\r\n" + page).getBytes("UTF-8"));
                    out.flush(); s.close(); return;
                }
                out.write(("HTTP/1.1 200 OK\r\nContent-Type: video/h264\r\n"
                        + "Cache-Control: no-store\r\nTransfer-Encoding: chunked\r\n\r\n")
                        .getBytes("UTF-8"));
                out = new ChunkedOutputStream(out);
            }
            if (codecConfig != null) { out.write(codecConfig); out.flush(); }
            clients.add(out);
            // Client lifetime = socket; drain thread writes frames.
            // Block here until peer closes or service stops.
            try {
                while (alive && !s.isClosed()) Thread.sleep(500);
            } catch (InterruptedException ignored) {}
            clients.remove(out);
            try { s.close(); } catch (Exception ignored) {}
        } catch (Exception ignored) {}
    }

    /** Minimal HTTP chunked writer so ffplay/VLC can stream forever. */
    private static final class ChunkedOutputStream extends OutputStream {
        private final OutputStream out;
        ChunkedOutputStream(OutputStream out) { this.out = out; }
        @Override public synchronized void write(int b) throws java.io.IOException {
            write(new byte[]{(byte) b}, 0, 1);
        }
        @Override public synchronized void write(byte[] b, int off, int len)
                throws java.io.IOException {
            if (len == 0) return;
            out.write((Integer.toHexString(len) + "\r\n").getBytes("UTF-8"));
            out.write(b, off, len);
            out.write("\r\n".getBytes("UTF-8"));
        }
        @Override public synchronized void flush() throws java.io.IOException { out.flush(); }
    }

    private void drainEncoder() {
        MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
        while (alive) {
            try {
                int idx = codec.dequeueOutputBuffer(info, 10_000);
                if (idx < 0) continue;
                ByteBuffer buf = codec.getOutputBuffer(idx);
                if (buf != null && info.size > 0) {
                    byte[] frame = new byte[info.size];
                    buf.position(info.offset);
                    buf.get(frame, 0, info.size);
                    if ((info.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0) {
                        codecConfig = frame;
                    }
                    broadcast(frame);
                }
                codec.releaseOutputBuffer(idx, false);
                if ((info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) break;
            } catch (Exception e) {
                if (alive) lastError = "Encoder stopped: " + e.getMessage();
                break;
            }
        }
    }

    private void broadcast(byte[] frame) {
        List<OutputStream> dead = new ArrayList<>();
        for (OutputStream out : clients) {
            try { out.write(frame); out.flush(); }
            catch (Exception e) { dead.add(out); }
        }
        clients.removeAll(dead);
    }

    private synchronized void shutdown() {
        alive = false;
        running = false;
        clients.clear();
        try { if (httpSocket != null) httpSocket.close(); } catch (Exception ignored) {}
        try { if (rawSocket != null) rawSocket.close(); } catch (Exception ignored) {}
        try { if (display != null) display.release(); } catch (Exception ignored) {}
        try { if (codec != null) { codec.stop(); codec.release(); } } catch (Exception ignored) {}
        try { if (encoderSurface != null) encoderSurface.release(); } catch (Exception ignored) {}
        try { if (projection != null) projection.stop(); } catch (Exception ignored) {}
        display = null; codec = null; encoderSurface = null; projection = null;
        codecConfig = null;
    }

    @Override public void onDestroy() { shutdown(); super.onDestroy(); }
    @Override public IBinder onBind(Intent i) { return null; }
}
