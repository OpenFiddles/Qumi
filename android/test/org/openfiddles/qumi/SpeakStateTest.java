package org.openfiddles.qumi;

/** Real desktop-JDK tests for reading Qumi's reply out loud (issue
 *  #17): start reading, stop reading, switch to another reply, and no
 *  voice installed with one plain line and a link to the phone's text
 *  to speech settings. Also the plain spoken labels and the 48dp touch
 *  target. No Android classes and no fakes. */
public class SpeakStateTest {
    private static int passed = 0, failed = 0;

    interface Check { void run() throws Exception; }

    private static void test(String name, Check c) {
        try {
            c.run();
            passed++;
            System.out.println("PASS " + name);
        } catch (Throwable t) {
            failed++;
            System.out.println("FAIL " + name + ": " + t);
        }
    }

    private static void eq(Object expected, Object actual) {
        if (expected == null ? actual != null : !expected.equals(actual)) {
            throw new AssertionError("expected " + expected + " but got " + actual);
        }
    }

    private static void ok(boolean cond, String why) {
        if (!cond) throw new AssertionError(why);
    }

    public static void main(String[] args) {
        test("start reading: one tap on a reply's speaker reads that reply", () -> {
            SpeakState s = new SpeakState();
            ok(s.isVoiceAvailable(), "phone with a voice is available by default");
            eq("", s.playingId());
            eq(SpeakState.Action.SPEAK, s.tap("msg-1", "Hello from Qumi."));
            eq("msg-1", s.playingId());
            ok(s.isPlaying("msg-1"), "msg-1 is reading");
            ok(!s.isPlaying("msg-2"), "msg-2 is not reading");
            eq(SpeakState.labelFor(true), s.spokenLabel("msg-1"));
            eq(A11yState.LABEL_STOP_SPEAK, s.spokenLabel("msg-1"));
        });

        test("stop reading: tapping the same speaker again stops it", () -> {
            SpeakState s = new SpeakState();
            eq(SpeakState.Action.SPEAK, s.tap("msg-1", "Hello from Qumi."));
            eq(SpeakState.Action.STOP, s.tap("msg-1", "Hello from Qumi."));
            eq("", s.playingId());
            ok(!s.isPlaying("msg-1"), "stopped");
            eq(A11yState.LABEL_SPEAK_REPLY, s.spokenLabel("msg-1"));
            // A tap after a stop starts reading again.
            eq(SpeakState.Action.SPEAK, s.tap("msg-1", "Hello from Qumi."));
            eq("msg-1", s.playingId());
        });

        test("switch to another reply: the first stops and the new one starts", () -> {
            SpeakState s = new SpeakState();
            eq(SpeakState.Action.SPEAK, s.tap("msg-1", "First reply."));
            eq(SpeakState.Action.SPEAK, s.tap("msg-2", "Second reply."));
            eq("msg-2", s.playingId());
            ok(!s.isPlaying("msg-1"), "first reply stopped");
            ok(s.isPlaying("msg-2"), "second reply reads now");
            eq(A11yState.LABEL_STOP_SPEAK, s.spokenLabel("msg-2"));
            eq(A11yState.LABEL_SPEAK_REPLY, s.spokenLabel("msg-1"));
            // Only one reply plays at a time.
            eq(SpeakState.Action.STOP, s.tap("msg-2", "Second reply."));
            eq("", s.playingId());
        });

        test("no voice installed: plain line and a link to the phone's text to speech settings", () -> {
            SpeakState s = new SpeakState();
            s.setVoiceAvailable(false);
            ok(!s.isVoiceAvailable(), "no voice reported");
            eq(SpeakState.Action.NO_VOICE, s.tap("msg-1", "Hello from Qumi."));
            eq("", s.playingId());
            String line = s.noVoiceLine();
            eq(SpeakState.NO_VOICE_LINE, line);
            ok(line.toLowerCase().contains("no voice"), line);
            ok(A11yState.isPlainLabel(line), "plain line: " + line);
            eq("com.android.settings.TTS_SETTINGS", s.settingsAction());
            eq(SpeakState.SETTINGS_LINK_TEXT, s.settingsLinkText());
            ok(A11yState.isPlainLabel(s.settingsLinkText()),
                    "plain link: " + s.settingsLinkText());
            // No voice also stops a reply that was reading.
            SpeakState t = new SpeakState();
            eq(SpeakState.Action.SPEAK, t.tap("msg-1", "First reply."));
            t.setVoiceAvailable(false);
            eq("", t.playingId());
            eq(SpeakState.Action.NO_VOICE, t.tap("msg-2", "Second reply."));
            // A voice that comes back lets the next tap read.
            t.setVoiceAvailable(true);
            eq(SpeakState.Action.SPEAK, t.tap("msg-2", "Second reply."));
            eq("msg-2", t.playingId());
        });

        test("leaving the chat, closing the app or clearing the chat stops reading", () -> {
            SpeakState s = new SpeakState();
            eq(SpeakState.Action.SPEAK, s.tap("msg-1", "Hello from Qumi."));
            s.stop();
            eq("", s.playingId());
            ok(!s.isPlaying("msg-1"), "stopped on leave");
            // The phone finishing a reply clears only the playing one.
            eq(SpeakState.Action.SPEAK, s.tap("msg-3", "Third reply."));
            ok(!s.finished("msg-1"), "a stale finish does not clear msg-3");
            eq("msg-3", s.playingId());
            ok(s.finished("msg-3"), "finishing the playing reply clears it");
            eq("", s.playingId());
            ok(!s.finished(null), "null finish is ignored");
        });

        test("blank reply or blank id does nothing", () -> {
            SpeakState s = new SpeakState();
            eq(SpeakState.Action.NONE, s.tap("", "Hello."));
            eq(SpeakState.Action.NONE, s.tap(null, "Hello."));
            eq(SpeakState.Action.NONE, s.tap("msg-1", ""));
            eq(SpeakState.Action.NONE, s.tap("msg-1", "   \n "));
            eq(SpeakState.Action.NONE, s.tap("msg-1", null));
            eq("", s.playingId());
        });

        test("speaker labels are plain words and the target is at least 48dp", () -> {
            eq(A11yState.LABEL_SPEAK_REPLY, SpeakState.labelFor(false));
            eq(A11yState.LABEL_STOP_SPEAK, SpeakState.labelFor(true));
            ok(A11yState.isPlainLabel(A11yState.LABEL_SPEAK_REPLY),
                    A11yState.LABEL_SPEAK_REPLY);
            ok(A11yState.isPlainLabel(A11yState.LABEL_STOP_SPEAK),
                    A11yState.LABEL_STOP_SPEAK);
            ok(A11yState.isPlainLabel(A11yState.LABEL_TTS_SETTINGS),
                    A11yState.LABEL_TTS_SETTINGS);
            ok(SpeakState.MIN_SPEAK_TOUCH_DP >= 48, "48dp minimum");
            eq(A11yState.MIN_TOUCH_DP, SpeakState.MIN_SPEAK_TOUCH_DP);
            ok(A11yState.meetsTouchTarget(
                    A11yState.touchPx(SpeakState.MIN_SPEAK_TOUCH_DP, 3f),
                    A11yState.touchPx(SpeakState.MIN_SPEAK_TOUCH_DP, 3f), 3f),
                    "48dp meets the touch target rule");
        });

        System.out.println("SpeakStateTest: " + passed + " passed, " + failed + " failed");
        if (failed > 0) System.exit(1);
    }
}
