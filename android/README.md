# Qumi Android app

Qumi as a real Android app for Alyshia's TCL. She lives on the phone:
no cloud, no account.

## Pin a chat to the top of your Chats page (issue #21, v0.9.9, versionCode 25)

- **Pin button on every row.** A 48dp pin button sits next to delete
  on each Chats page row. Its spoken label names the chat and the pin
  state: `Pin Talk about apples, not pinned` or `Unpin Talk about
  apples, pinned` (`ChatsState.pinLabel`). Two plain labels were added
  to `A11yState` (`Pin this chat to the top`, `Unpin this chat`).
- **One tap pins, tap again unpins.** Pinned chats sit above the rest,
  newest first inside each group; unpinned chats keep newest first
  below (`ChatsState.rows`). A small `📌 Pinned` mark shows on every
  pinned row, and the pin button is full colour when pinned.
- **Search keeps pinned first.** The #20 search filters pinned and
  unpinned rows the same way, and pinned matches stay above the rest
  (`ChatsState.matches`).
- **Saved in the chat file.** The pin is a `pinned` true/false flag on
  each chat in `files/chat-ui-v1.json` (`ChatFile`, pure Java, used by
  `ChatStore.setPinned`). It survives closing and opening the app. An
  older chat file with no flag reads as not pinned. Works offline, no
  new permission, no network call, nothing sent off the phone. Her
  diary, brain, `.neurons` and model files are never touched.
- **Honest lines:** `Chat pinned to the top.`, `Chat unpinned.`, and
  `The pin could not be saved.` (never claims a save that did not
  happen; a refused save puts the old pin state back). They show as a
  polite live region for TalkBack.
- **Kept:** Material 3 and the Ember look, #10 offline banner, #12
  TalkBack and large text, #15 keep chat and draft, #16 thinking card,
  #17 read reply aloud, #18 copy reply, #19 past chats list and #20
  chats search.
- `android/app/src/org/openfiddles/qumi/ChatsState.java` holds the pin
  state and `android/app/src/org/openfiddles/qumi/ChatFile.java` the
  real chat-file save/read. `android/test/org/openfiddles/qumi/ChatsPinStateTest.java`
  holds the desktop tests: pin, unpin, pinned order, pin saved and read
  back from a real temp chat file, older file without pin, search
  order, save refused, and spoken label and 48dp target. Each prints
  `PROVEN` because it really ran; none are seeded, mocked, blocked or
  untested. `test-state.sh` and CI run it, and all earlier state tests
  still run.
- Phone-untested (TCL K33): the pin button on the real screen, tapping
  pin and unpin, the pin mark and order after a restart, TalkBack
  reading of the pin label and the three lines, and large font scale.
  Proven: desktop `ChatsPinStateTest` and the other state tests, the
  shared Java + Compose Kotlin compile, and the CI APK build.

## Search your past chats by their words (issue #20, v0.9.8, versionCode 24)

- **Search box at the top of the Chats page.** It stays visible above
  the list, has a plain spoken label (`Search your past chats`, added
  to `A11yState`) and a 48dp target (#12).
- **Filters as you type.** A row matches when any of its messages holds
  the words, whatever the case (`ChatsState.setQuery`, `ChatsState.matches`).
  Matching rows still show the short title and the last used day.
- **Count line.** While a search is on, one small line says
  `1 chat matches.` or `3 chats match.` in a polite live region.
- **Tap a row** to open that chat again with its messages, the same as
  #19. The switch stops any reply being read aloud (#17), and the
  search box clears.
- **Honest lines:** an empty box shows every chat again. No match shows
  one plain line: `No chat holds those words.`
- **Local only:** the search reads only the chats loaded from
  `files/chat-ui-v1.json`. No network and no new permission.
- **Kept:** Material 3 and the Ember look, #10 offline banner, #12
  TalkBack and large text, #15 keep chat and draft, #16 thinking card,
  #17 read reply aloud, #18 copy reply and #19 past chats list.
- `android/app/src/org/openfiddles/qumi/ChatsState.java` holds the
  search state and `android/test/org/openfiddles/qumi/ChatsSearchStateTest.java`
  the desktop tests (finds a chat by a word, ignores case, empty box
  shows all, no match gives one plain line, tapping a result opens that
  chat, search label and 48dp target). Each result prints `PROVEN`
  because it really ran; none are seeded, mocked, blocked or untested.
  `test-state.sh` and CI run it, and all earlier state tests still run.
- Phone-untested (TCL K33): the search box on the real screen, typing
  with the phone keyboard, tapping a result, TalkBack reading of the
  box, count line and no-match line, and large font scale. Proven:
  desktop `ChatsSearchStateTest` and the other state tests, the shared
  Java + Compose Kotlin compile, and the CI APK build.

## Past chats list you can open again (issue #19, v0.9.7, versionCode 23)

- **One Chats page, newest first.** A plain list of past chats from the
  real `ChatStore` / `files/chat-ui-v1.json` (the app already kept more
  than one chat in that file; no second store was added). Each row
  shows the first words of the person's first message and when the
  chat was last used (`ChatsState.titleFor`, `ChatsState.whenLine`).
  Reach it from the Chats tab (bottom bar or side rail) or the drawer.
- **New chat button.** The Chats page button (and the existing top bar
  `New`) keeps the current chat in the list first, then starts a fresh
  one. Nothing is lost.
- **Tap a row** to open that chat again with its messages in the same
  bubbles as today. The reading from #17 stops on the switch.
- **Delete one chat after a plain ask.** The trash button on a row opens
  one plain ask that names the chat (`Delete Title? Only this chat is
  deleted. Her diary and brain stay safe.`). Cancel or the back action
  says no and deletes nothing. Yes removes only that chat from
  `chat-ui-v1.json` (`ChatStore.deleteSession`); it never touches her
  diary, her brain, `.neurons` or any model file.
- **Honest lines:** `No past chats yet. Your chats will show up here.`,
  `Chat deleted.`, and `The chat could not be deleted.` (never claims a
  delete that did not happen). They are spoken polite live regions.
- **Kept:** Material 3 and the Ember look, the #12 spoken labels and
  48dp targets, the #10 offline banner, the #16 thinking card, the #17
  speaker and the #18 copy button. Works offline on the phone only. No
  new permission.
- `android/app/src/org/openfiddles/qumi/ChatsState.java` holds the
  pure-Java page state and `android/test/org/openfiddles/qumi/ChatsStateTest.java`
  the desktop tests (save a chat, start a new chat, open an old chat,
  delete a chat, delete refused, empty/failure lines, title and when,
  labels and 48dp target). Each result prints `PROVEN` because it
  really ran; none are seeded, mocked, blocked or untested.
  `test-state.sh` and CI run it.
- Phone-untested (TCL K33): the page on the real screen, tapping rows,
  the delete ask and cancel, TalkBack reading of rows/lines/labels, and
  large font scale. Proven: desktop `ChatsStateTest` and the other
  state tests, the shared Java + Compose Kotlin compile, and the CI APK
  build.

## Copy Qumi's reply with one tap (issue #18, v0.9.6, versionCode 22)

- **Copy button next to the speaker on each of her replies.** A 48dp
  icon button sits next to the speaker button from issue #17 on every
  reply from Qumi (not on your own bubbles). Its plain spoken label is
  `Copy this reply` (added to `A11yState`). A reply with no text shows
  no copy button.
- **Whole reply text, word for word:** one tap puts `m.text` on the
  phone clipboard with `ClipData.newPlainText` (`ReplyClipboard.kt`).
  Nothing is stripped and nothing is added. Only her reply text is
  copied, never the thinking card from #16.
- **One short plain line:** after the tap, `Reply copied to the
  clipboard.` shows in a polite live region for TalkBack and hides by
  itself after 3 seconds (`CopyState.HIDE_AFTER_MS`).
- **Clipboard refused:** `The copy did not work. The clipboard refused
  the reply.` shows plainly. Qumi never claims a copy that did not
  happen.
- **Offline, no permission:** the clipboard is on the phone, so copy
  works offline and needs no new permission.
- **Kept:** Material 3 and the Ember look, the #12 accessibility work,
  the #10 offline banner, the #16 thinking card and the #17 speaker.
- `android/app/src/org/openfiddles/qumi/CopyState.java` holds the
  pure-Java state and `android/test/org/openfiddles/qumi/CopyStateTest.java`
  the desktop test (copy taken, clipboard refused, reply with no text,
  copied line hiding again, failed line hiding, word-for-word text,
  spoken label, 48dp target). `test-state.sh` and CI run it.
- Phone-untested (TCL K33): real tap on the copy button, pasting into
  another app, the copied line hiding on screen, TalkBack reading of
  the line and the button label, and a real clipboard refusal. Proven:
  desktop `CopyStateTest` and the other state tests, the shared Java +
  Compose Kotlin compile, and the CI APK build.

## Read Qumi's reply out loud (issue #17, v0.9.5, versionCode 21)

- **Speaker button next to each of her replies.** A 48dp icon button
  sits next to every reply from Qumi (not on your own bubbles). Its
  plain spoken label is `Read this reply out loud` while idle and
  `Stop reading this reply` while that reply is reading (added to
  `A11yState`).
- **Phone's own text to speech:** a tap reads that reply out loud with
  Android's `TextToSpeech` engine (`Speaker.kt`). The voice and the
  speed come from the phone settings, not from Qumi. It works offline
  because the phone's own voice does the work. No new permission. The
  manifest `<queries>` entry for `TTS_SERVICE` only lets Android 11+
  see installed voices.
- **One reply at a time:** tapping the same speaker again stops it;
  tapping another reply's speaker stops the first and starts the new
  one. The reading stops when the person leaves the chat (another tab,
  another chat, New chat), closes the app (`onStop`) or the engine
  finishes. `SpeakState` holds this decision logic in pure Java.
- **No voice installed:** one plain line says `This phone has no voice
  installed, so Qumi cannot read replies out loud.` with a 48dp link
  `Text to speech settings` that opens the phone's own text to speech
  settings (`com.android.settings.TTS_SETTINGS`). Never crashes and
  never stays silent. Tapping a speaker again re-checks for a voice.
- **Kept:** Material 3 look, the #12 accessibility work (labels, 48dp
  targets, `sp` text, live region), the #10 offline banner, #13 share
  in, #14 diary search, #15 chat and draft resume, and #16 thinking
  card.
- `android/app/src/org/openfiddles/qumi/SpeakState.java` holds the
  pure-Java state and `android/test/org/openfiddles/qumi/SpeakStateTest.java`
  the desktop test (start reading, stop reading, switch to another
  reply, no voice installed with plain line and settings link, stop on
  leave, blank guard, spoken labels, 48dp target). `test-state.sh` and
  CI run it.
- Phone-untested (TCL K33): real speech from the phone's voice engine,
  voice and speed following the phone settings, tap to switch and
  stop on the real screen, TalkBack reading of the speaker labels, and
  the no-voice line with a phone that has no engine. Proven: desktop
  `SpeakStateTest` and the other state tests, the shared Java +
  Compose Kotlin compile, and the CI APK build.

## Folded "Qumi's thinking" card above her reply (issue #16, v0.9.4, versionCode 20)

- **Folded card above each reply that carries thinking text.** The
  card is titled `Qumi's thinking`, starts folded, and one tap opens or
  folds it. The thinking text is shown as plain read-only text in `sp`,
  so it follows the phone font scale.
- **Real thinking only.** The reply path reads the `think` field that
  `qq` `/api/say` returns and the `{"type":"think"}` lines from
  `/api/say/stream` (`QumiApi.SayResult.think`). `ThinkingState.clean`
  removes only the `<|think_s>` and `<|think_e>` markers and keeps her
  real thinking words exactly. No thinking is invented.
- **No thinking text = no card.** A reply without thinking text shows
  no card and one small plain line says `No thinking text for this
  reply.` User bubbles and old saved chat messages carry no thinking
  text, so they show no card.
- **TalkBack (issue #12):** the card has a plain spoken label that says
  a tap opens or folds it (`Qumi's thinking, folded. Tap to open it.` /
  `Qumi's thinking, open. Tap to fold it.`, added to `A11yState`), and
  the whole card is a touch target of at least 48dp by 48dp.
- **Kept:** the offline banner from issue #10 and the resume save,
  restore, long-draft rule and Clear draft action from issue #15 are
  unchanged. No new permission.
- `android/app/src/org/openfiddles/qumi/ThinkingState.java` holds the
  pure-Java state and `android/test/org/openfiddles/qumi/ThinkingStateTest.java`
  the desktop test (marker strip, no-thinking plain line, folded
  start, toggle, spoken labels, 48dp target). `test-state.sh` and CI
  run it.
- Phone-untested (TCL K33): the card on the real screen with a real
  qq reply, tap to open and fold, TalkBack reading of the label and
  the thinking text, and large font scale. Proven: desktop
  `ThinkingStateTest` and the other state tests, the shared Java +
  Compose Kotlin compile, and the CI APK build.

## Keep chat and draft when Android closes the app (issue #15, v0.9.3, versionCode 19)

- **Saved chat screen state:** the text in the message box and the last
  messages shown on screen are saved when Qumi goes to the background
  (`onStop`) and in `onSaveInstanceState`. The snapshot goes in the
  activity's saved instance state and in a small file,
  `files/chat-resume-v1.txt`, in the app's own folder (outside
  `files/qumi`, separate from `chat-ui-v1.json`). No new permission.
- **Restored on a cold start:** the box has the same text and the chat
  shows the same last messages. One plain line says `Picked up where you
  left off. Your saved text is back in the message box. Nothing was
  sent.` The app never sends a message by itself.
- **Long draft:** text over 20,000 characters keeps the newest 20,000
  characters, and one plain line says older text was dropped.
- **Server not ready after a restore:** one plain line says the chat is
  waiting and the saved text stays in the box. Nothing is sent.
- **Clear draft action:** a plain `Clear draft` button (48dp target,
  spoken label `Clear the saved draft text`) empties the box and deletes
  only `chat-resume-v1.txt`. Her saved chat history
  (`chat-ui-v1.json`), her diary and her brain folder are never touched.
- **Honest states, one plain line each:** restored, nothing to restore,
  older text dropped, server not ready so the chat is waiting, draft
  cleared. All shown in the polite live region with `sp` text.
- `android/app/src/org/openfiddles/qumi/ChatResumeState.java` holds the
  pure-Java state and `android/test/org/openfiddles/qumi/ChatResumeStateTest.java`
  the desktop test (blob round trip, long draft, plain lines, server
  waiting, 100-message bound, resume file save/load/clear-only-draft,
  spoken label). `test-state.sh` and CI run it.
- Phone-untested (TCL K33): real background kill and cold start on the
  phone, TalkBack reading of the restore lines, large font scale, and
  the Clear draft button on the real screen. Proven: desktop
  `ChatResumeStateTest`, the shared Java + Compose Kotlin compile, and
  the CI APK build.

## Diary search and mood filter (issue #14, v0.9.2, versionCode 18)

- **Search box and mood picker on the Diary page:** type words and tap
  **Search her diary** (or the keyboard search key) to find old days.
  The mood chips are Low, Mid and High; tapping the chosen mood again
  clears it. Words and mood work together.
- **Same matching as the CLI:** the phone calls the new read-only route
  `GET /api/diary/search?search=<words>&mood=low|mid|high` in
  `qq/src/serve.rs`. It calls the same Rust helper
  (`diary::search_diary_outcome`) that `qq diary --search` and `--mood`
  use, so there is no second copy of the matching or the mood bands. The
  route returns `lines_searched`, `lines_matched`, `shown`, `limit` (20)
  and `hits` (newest first). No diary line is written, no brain is saved,
  and no counter is touched.
- **Plain honest lines:** one counts line above the hits (lines searched
  and lines matched), a plain no-match line, a plain line when more than
  20 lines matched, a searching line, the offline line from issue #10,
  and a plain server-not-ready line. All announced through the polite
  live region.
- **Empty search and no mood** shows the newest lines exactly as before
  (same `/api/diary` call). `.neurons` and the diary file stay read-only.
- **Material 3 and access:** same Ember palette and cards, plain spoken
  labels for the search box, search button, refresh button and each mood
  chip (added to `A11yState`), 48dp minimum touch targets, and `sp` text
  that follows the phone font scale.
- `android/app/src/org/openfiddles/qumi/DiarySearchState.java` holds the
  pure-Java state and `android/test/org/openfiddles/qumi/DiarySearchStateTest.java`
  the desktop test (search box query path, mood picker toggle, empty
  result, too-many line, offline/server lines, spoken labels).
  `test-state.sh` and CI run it.
- Phone-untested (TCL K33): typing and searching on the real keyboard,
  mood chips and TalkBack reading on the phone, large font scale, and
  the real offline switch. Proven: Rust tests for the shared lookup and
  the new route, desktop `DiarySearchStateTest`, the shared Java +
  Compose Kotlin compile, and CI APK build.

## Share text into Qumi (issue #13, v0.9.1, versionCode 17)

- **Share sheet:** `.MainActivity` has an `ACTION_SEND` filter for
  `text/plain` only (exported, `singleTop`). Qumi appears in Android's
  share sheet when text is selected in another app. Images, files,
  HTML and multi-item shares are ignored.
- **Text lands in the message box:** the shared text is put in the chat
  input and the Chat screen opens. Nothing is sent by Qumi, nothing is
  posted, and no network call runs because of the share. The person
  still taps send. Normal text is kept exactly: nothing stripped and
  nothing added. An empty share opens the normal chat with an empty
  box.
- **Long text:** text over `ShareState.MAX_CHARS` (20,000 characters)
  is cut to the first 20,000, and the status line says plainly that the
  text was too long and the rest was not added. The line is announced
  by the existing polite live region.
- **Cold and warm start:** `onCreate` handles a cold start, `onNewIntent`
  handles a share while Qumi is already open (it replaces the draft and
  opens Chat). A share that arrives before the first-run guide ends is
  kept in app preferences and applied when the guide finishes.
- `android/app/src/org/openfiddles/qumi/ShareState.java` holds the pure
  logic and `android/test/org/openfiddles/qumi/ShareStateTest.java` the
  desktop test (exact text, empty share, 20,000 limit and plain note,
  text/plain only, choose-to-send status line). `test-state.sh` and CI
  run it.
- Phone-untested (TCL K33): Android share sheet entry, cold and warm
  share on the real phone, very large real shares, and TalkBack reading
  of the share line. Proven: desktop `ShareStateTest`, the shared Java +
  Compose Kotlin compile, and CI APK build.

## Shipped APK: Compose Material 3 (0.9.0, versionCode 16)

- **The shipped APK is the Compose Material 3 app in `compose/`.**
  GitHub Actions (`qumi-android`) builds it with Gradle and uploads
  `app-debug.apk` as the `qumi-android-debug-apk` artifact. The old
  hand-drawn Java fallback in `app/` is no longer what ships; its
  pure-Java state tests still run in CI.
- **Material 3 / Material You everywhere in the main UI:**
  `MaterialTheme` with full light/dark Ember color roles (baby sky
  `#8FD4F5`, softened ember orange `#F07840`), Android 12+ dynamic
  color (`dynamicLight/DarkColorScheme`) as the default, and the
  purple night theme with stars while she sleeps. Top app bar,
  navigation bar (5 tabs: Chat, Live, Diary, Train, Settings) and
  navigation rail on wide screens, modal drawer (recent chats, her
  windows, QBits, Models, Export/Import, LAN link), cards, filled and
  outlined buttons, switches, text fields, filter chips in wrapping
  rows, progress bars, dialogs and live-region announcements.
- **Every flow wired in Compose:** first-run guide opens on a fresh
  install (`FirstRunActivity`, restart row in Settings); chat with
  streaming, mic voice input, file upload training, export/import
  `.neurons`; Live stats, Dreams, Diary, Train, QBits, Models
  (sideload), and Settings with Doctor, Assistant actions, Train A/B/C,
  Linux env, dashboard, server token, CPU/tools, permissions, hidden
  developer pairing, Update card (GitHub check, download, install
  hand-off) and Model download card (free-space check, progress,
  cancel, Replace confirm, checksum), plus the full legacy settings.
- **Issue #12 kept in Compose:** plain spoken labels on every icon
  button and card (no file names or code words), `sp` type scale,
  48dp minimum touch targets, wrapping text, live-region announcements
  for offline line, crash card, update check, download progress and
  errors. No liquid glass.
- **Crash card and offline line are Compose components** using the
  same real `qq verify`/`qq backup` and `ConnectivityWatcher` as
  before. `QumiApp` application class (crash handler + network
  watcher), `FirstRunActivity` and `UpdateApkProvider` are declared in
  the Compose manifest.
- **Stable debug key:** `android/debug.keystore` is committed (debug
  only, password `android`), so every CI APK from now on has the same
  signature and installs over the previous one. Builds before this
  round created a fresh key per run; that old key is gone, so one
  uninstall is needed once when moving from the old APK (export
  `.neurons` first).
- **CI (`qumi-android`):** runs `cargo test` in `qq`, the desktop
  Java state tests (`android/test-state.sh`: FirstRunState, CrashState,
  OfflineState, ModelState, A11yState), cross-compiles `qq` for
  arm64-v8a + x86_64 (`android/build-qq-android.sh`), then
  `./gradlew :app:assembleDebug` and uploads `app-debug.apk`.
- Phone-untested (TCL K33): install-over, dynamic color on the real
  wallpaper, TalkBack reading order, large font scale on the phone
  screen, mic, SAF file pickers, update/model downloads on a real
  network. Proven in CI: the Rust tests, the Java state tests, the
  Compose Kotlin + shared Java compile, and the Gradle debug build.

## What it is

- Native Java shell (Java chosen over Kotlin: no Kotlin plugin/Gradle
  weight, the whole APK builds with aapt2 + javac + d8 by hand).
- Bundles the Rust `qq` binary (v0.4.0 tree) for **arm64-v8a** (her TCL)
  and **x86_64** (emulator) as `lib/<abi>/libqq.so` — the
  executable-in-jniLibs trick so Android extracts it executable.
- On launch: `qq setup` if she has no data yet, then
  `qq serve --port 7777` with data in app-private storage
  (`files/qumi/`), WebView shows her own chat website at
  `http://127.0.0.1:7777`. Same brain/memory as Termux/CLI.
- Top bar: **Export .neurons** / **Import** via Android file picker.
  Import stops her server, imports with `--force` (qq backs up first),
  restarts her.
- Package `org.openfiddles.qumi`, minSdk 26, targetSdk 35.
- Permissions: INTERNET + ACCESS_NETWORK_STATE — for her local server
  and scrape-internet (only URLs/topics her person gives her).
  Cleartext HTTP allowed **only** to 127.0.0.1/localhost
  (network_security_config); everything else must be HTTPS.
- Icon: simple generated sky-ring + ember flame, no AI-slop artwork.

## Install on her TCL

Debug-signed APK (sideload only; release signing with her own key later):

1. Get `qumi-debug.apk` onto the phone (download, USB, or
   `adb install qumi-debug.apk` with platform-tools).
2. Tap it; allow "install unknown apps" for the file manager/browser
   when Android asks.
3. Open **Qumi**. First launch generates her files and wakes her up.
   Talk to her in the chat. Export `.neurons` from the top bar anytime.

## Build

`bash build-apk.sh` — rebuilds qq from `../qq` (latest tree) for both
ABIs, compiles resources, dexes Java, packages, zipaligns, debug-signs,
verifies. Tooling lives in `sdk/` (cmdline-tools 15859902, platform 35,
build-tools 35.0.0, platform-tools, NDK r27c) — installed from official
dl.google.com zips directly because sdkmanager could not tunnel through
this VM's proxy. JDK 21 (javac) installed via apt. No Gradle, no
Android Studio.

## Verified / untested, honestly

- Verified: apksigner v2+v3, aapt badging (package/version/permissions/
  minSdk), APK contents, arm64 `libqq.so` is aarch64 ELF PIE with
  `/system/bin/linker64` interpreter, qq cross-compiled clean both ABIs.
- Untested: install/run on her TCL, WebView chat on device, export/
  import pickers on device, background survival (Android may kill her
  server when app is backgrounded; reopening restarts her, memory
  persists in app storage), emulator (no KVM here).
- Debug keystore `debug.keystore` (password `android`) is for sideload
  builds only. Release/Play signing needs Alyshia's own key later.

## v0.4.1 polish (2026-12-23)
- Android 16: compile/target SDK 36 (platform android-36 + build-tools 36.0.0), minSdk 26. Edge-to-edge insets handled, predictive back registered, adjustResize keyboard.
- Prettier/faster: native pill top bar, splash until qq serve responds, server-death watchdog restart, hardware-accelerated WebView, mobile-first GUI (safe-area, 48px touch targets, sticky input, no 360px overflow).
- File upload: Train panel file picker (multiple text/md/json/csv/code files) works in WebView via onShowFileChooser; files are read in 256KB slices, cut at sentence boundaries, POSTed chunk by chunk — whole file never in RAM; progress bar + watchdog why-report in UI.
- Is that really Rust in a .apk? YES. The brain is the real Rust `qq` binary cross-compiled for arm64-v8a (aarch64 ELF PIE) bundled as `lib/arm64-v8a/libqq.so` (executable-in-jniLibs trick). Java is only the shell: it starts `qq serve` and shows her page in a WebView.
- Install over existing: same package `org.openfiddles.qumi` + same debug signature, versionCode 2 — installing updates in place and her data in app storage is preserved.

## Permissions (v0.4.2) — all optional, mom-approved
In-app **Permissions** button explains each in plain words and requests
only on tap. Denied = that feature off, Qumi still works. Nothing silent.
| Permission | For | If denied |
|---|---|---|
| POST_NOTIFICATIONS | her nudges | no nudge notifications |
| PACKAGE_USAGE_STATS (settings) | she feels device tiredness/overwhelm; exhaustion only when device tired | no usage feeling |
| READ_CONTACTS | knowing your people; on-device only, learned only on explicit teach/share, never uploaded | no contacts |
| RECORD_AUDIO | voice talk | no mic |
| CAMERA | vision bits | no camera |
| READ_MEDIA_IMAGES | upload training files/photos | picker still works via system chooser |
| FOREGROUND_SERVICE (+specialUse) | her server/daemon survives background | Android may kill her; reopen restarts |
| WAKE_LOCK / RECEIVE_BOOT_COMPLETED | wake after reboot | manual open |
| REQUEST_IGNORE_BATTERY_OPTIMIZATIONS | stay awake in background | battery saver may pause her |
Device stats (battery %, charging, 24h foreground usage if granted) are
written every minute to `device.json` in her data dir; path passed to the
Rust side as `QQ_DEVICE_STATS` env when starting `qq serve`.

## v0.6 anti-echo, Settings + Live screens, file learning
- Chat decluttered: messages + Upload + Mic + input, bottom nav
  Chat | Live | Train | Diary | Settings. Live polls every 2s:
  hormones, heartbeat, mood/curiosity, energy/device, signals,
  reflex/deliberate, chunks/associations, training progress,
  last decision. Debug toggle (confidence/echo/why) lives in Live.
- Separate native Settings screen: permissions with status/grant,
  Learn-from-my-files (off default; Limited SAF folders or All
  access), QBits opt-in, contacts teach, camera vision, background
  controls, export/import, body/device stats, about/birthday.
- Permissions actually used: nudge notifications when she decides,
  usage stats into device.json/exhaustion, contacts teach (names
  only, explicit tap), mic speech input, camera -> qq see, media
  upload, boot restart, wake lock during file scans.
- Background file learning in foreground service every ~15 min when
  enabled: granted folders only (or all storage in All mode),
  caps, sensitive-name skips, notification summary. Privacy:
  everything stays on device; disabling/revoking stops it.

## v0.7.0 native shell, sensitive permissions, LAN dashboard (2026-12-25)

Alyshia's PDF plan, Android side. Honest scope first: **this is not a
full Compose/Material 3 rewrite** (not feasible in one session without
huge deps). Native now: top bar, animated sidebar drawer (recent
chats/QBits from `/api/qbits`, launching WebView routes), splash,
Settings, appearance. Chat content is still the Rust-served WebView
page; `/dashboard` and other server routes are sibling qq work — the
shell loads them and falls back to chat with a plain toast on 404.

- **File-scan bug fixed:** granting All Files Access in system
  Settings used to leave `learn_mode=limited` with no picked folders,
  so scans kept demanding "pick a folder". `QumiService.effectiveLearnMode()`
  now reconciles: all-access granted + no explicit Limited choice =
  mode `all`, no folder needed, Settings hides the picker and says so.
  An explicit Limited tap is always respected. Background learning
  still off by default, sensitive names still skipped.
- **Appearance:** Settings > Appearance — system/light/dark, accent
  dynamic (Material You `system_accent1` palette, Android 12+, no
  extra dependency) / Ember / Sky / Grape / Mint. Solid Ember, no
  liquid glass on phone. Older Android: same shell, chosen accent,
  WebView chat fallback.
- **Sensitive permissions, all OFF by default**, plain-words warning
  dialog before any system request, unofficial-build spy warning in
  Settings: notification read (`QumiNotificationListener`), default
  assistant role request (RoleManager + legacy ASSIST intent; full
  VoiceInteractionService is future work, system may decline),
  screen content (`QumiAccessibilityService` stub — config does NOT
  retrieve window content, only app-open events), Termux
  RUN_COMMAND (only offered when Termux is installed), Health
  Connect steps/heart/sleep, call log, SMS read, SMS send/premium
  (system premium consent still applies; app never sends by itself),
  device admin (no lock/wipe policies), location. Train-from-
  permissions queues on-device text and trains **only while she is
  asleep** (polled from `/api/stats`, she decides sleep) **or forced**
  in Settings, with per-source opt-in toggles separate from OS grants.
- **LAN dashboard:** `qq serve --lan` by default (binds 0.0.0.0,
  token gate in qq; shell captures the token from qq stdout, keeps it
  in private prefs, sends it on its own API calls). Dashboard URL
  (`http://<wifi-ip>:7777/dashboard?token=...`) shown in drawer +
  Settings, tap to copy. Plain HTTP, trusted network only; toggle
  off in Settings (applies next app open).
- **Icon:** Q with an eye pupil — adaptive icon
  (`mipmap-anydpi-v26`, foreground/background vectors, monochrome
  themed layer), legacy PNG fallback for pre-26.
- **Backwards compatibility / libqq-minimum:** minSdk stays **26**.
  The Java shell is now mostly API-24-ready (guarded Notification
  channels, no `String.join`), but the bundled `libqq.so` is built
  with the API-26 NDK clang, so lowering minSdk today would install
  on old phones and then fail to exec her brain — dishonest. The
  libqq-minimum path (Android below 10 / API <26): rebuild qq with
  an older NDK clang target (e.g. `aarch64-linux-android24-clang`),
  trim features to the ~3 MB `libqq-minimum.so`, ship as a separate
  APK flavor with minSdk 24; Java guards above are the prep. Not
  built/tested yet — needs qq-side work + an old device/emulator.
- **Size:** APK 2,057,719 bytes (~2.0 MB) with both ABIs —
  arm64 `libqq.so` 906,800 B, x86_64 1,062,904 B (already stripped;
  build now strips packaged copies only). Well under the ~15 MB
  budget; dropping x86_64 from release builds would nearly halve it.
  `QUMI_SKIP_QQ_BUILD=1 bash build-apk.sh` packages existing
  `app/lib` binaries without rebuilding qq (needs `jdk/bin` on PATH).
- Install-over preserves data: same package + debug signature,
  versionCode 7. Brain in app storage untouched. Debug signing only;
  no release key. Phone-untested (TCL K33): drawer, dynamic color,
  LAN token flow, permission flows, icon masking all need on-device
  verification.

## v0.8.0 maximum native + minimum (2026-12-26)

Alyshia's Dec 26 plan, Android side. The WebView main UI and its
huge header are gone.

- **Compose Material 3 / Material You** (`compose/`): official
  setup per developer.android.com/develop/ui/compose/
  designsystems/material3 + m3.material.io — Compose BOM
  2025.09.01, material3, `dynamicLight/DarkColorScheme` on
  Android 12+, Ember baby-sky/soft-orange fallback, purple/blue
  stars sleep scheme. Slim TopAppBar, ModalNavigationDrawer
  (recent chats + QBits), NavigationBar portrait /
  NavigationRail landscape-wide, streaming chat bubbles.
- **Java fallback** (this folder, `build-apk.sh`): same native UI
  shape without Gradle — slim 52dp bar, bottom nav / rail,
  drawer, Live/QBits pages, sleep stars. Always buildable with
  aapt2+javac+d8. Shared core: `QumiServer`, `QumiApi`,
  `ChatStore`, `PermissionCatalog`, `SettingsExtra`.
- **Chat session restore fixed:** transcripts persist to
  `files/chat-ui-v1.json` (outside her brain dir) on every
  message and restore on launch; recent chats in the drawer.
- **Streaming:** client tries `POST /api/say/stream` (SSE/NDJSON
  tokens) first; older qq builds lack it, so it
  falls back to `/api/say` and reveals tokens locally — labeled
  in the status line, never faked as live streaming.
- **QBits menu:** create (name + optional seed topic, via
  `qq qbit spawn`, opt-in gate in qq) and open/talk, in drawer
  and QBits page.
- **Settings:** server token show/copy/rotate (restart = new
  token, old links die)/LAN-off with warnings (no unsafe
  LAN-without-token mode); appearance system/light/dark +
  Material You/Ember/Sky/Grape/Mint; CPU cores choice
  (`QQ_CPU_CORES` env); bundled-tools choice (ffmpeg/browser/
  node not bundled yet — labeled; Termux detected); deep-hidden
  ADB/wireless/Shizuku pairing section (7 taps on version;
  instructions + system-settings intents + pairing-code note;
  Qumi never bypasses pairing).
- **New permissions, all off-by-default warned stubs**
  (`PermissionCatalog`): email (intent-only, no Android
  permission exists), Android Auto/car, body sensors + physical
  activity (teen+ age-gate note), draw-over-apps, modes/DND,
  media output, PiP (manifest-declared), premium SMS
  (declare-only, never sent, not even requested from the stub),
  install-unknown-apps (Android confirmation only), exact
  alarms, full-screen notifications, Wi-Fi/nearby. Premium SMS
  and VR helper were cut as pointless for an assistant.
  **Ignore-warnings consent:** 10 escalating dialogs per
  permission, then locked-enabled — but the feature runs only
  if Android actually granted it; denial stays off.
- **Minimum edition:** `../android-minimum` — separate WebView
  full-featured app, own package, minSdk 26 (libqq floor,
  documented).
- Install-over: same package + debug signature, versionCode 8.
  Brain in app storage untouched. Phone-untested (TCL K33)
  until Alyshia installs it.

- **Permission → assistant feature mapping** (every permission
  must name its feature; shown in Settings under each entry):
  screen streaming/MediaProjection → she sees your screen with
  per-session consent and helps (H.264 encoder, local HTTP,
  Stop in notification); notifications → nudges/alerts;
  files/photos → learn/look on tap; mic → voice input on tap;
  camera → vision on tap; draw-over → floating bubble assistant;
  PiP → mini assistant window; alarms → reminders; Wi-Fi/host →
  LAN dashboard hosting; email → draft in your mail app; car →
  Android Auto driving assistant; body sensors/activity →
  health/movement context (teen+); modes → Focus/DND respect;
  media output → voice routing; install apps → her own updates
  via Android installer; full-screen → urgent alerts only.
  All off-by-default, warned, denial = feature off.

## Update check, APK download, Android install screen (2026-12-31)

- **Settings > Update** asks her local `qq serve` (`GET /api/update?installed=<app build>`).
  The Rust side reuses the same GitHub release parser and version compare as
  `qq update-check`, and also reads the release `SHA256SUMS` asset when present.
- One plain line shows the installed build, newest release, and whether a newer
  one is out. Honest states: no network, GitHub says no, no release published yet,
  release has no APK file, download failed, download done. Never claims a fake build.
- When a newer release with an APK exists, a button downloads it into app storage
  (`files/updates/`) with percentage progress. SHA-256 is checked against the
  release `SHA256SUMS` when it is there; when it is missing, the line says so plainly.
- When the download finishes, the button opens Android's own install screen
  (`UpdateApkProvider` serves the APK over `content://`; no androidx/FileProvider
  needed). **Never silent:** the user taps Install. If Android has not allowed
  installs from Qumi yet, the button opens that one system setting first.
- Read-only on her brain and diary. `REQUEST_INSTALL_PACKAGES` added to the
  manifest. `build-apk.sh` now builds qq with `--features tls` so the bundled
  binary can reach GitHub over HTTPS, and copies `Cargo.lock` for pinning.
- Phone-untested (TCL K33): update card, real GitHub download, permission prompt,
  content URI install hand-off. Proven offline: Rust parser/hash/status tests and
  real `no release published yet` reply from GitHub.

## AREA B additions (2026-12-26 evening, uncommitted working tree)

- **Screen streaming (real encoder):** `ScreenStreamService` —
  MediaProjection consent per session (refuses without it) →
  VirtualDisplay → MediaCodec H.264 → HTTP chunked Annex-B on
  `127.0.0.1:7780/stream.h264?t=<token>` (ffplay/VLC) + raw TCP
  7781. LAN bind is a separate toggle, token always required.
  Foreground notification with Stop; `/stop?t=` also stops.
  Nothing recorded to disk.
- **Floating bubble:** `BubbleService`, draw-over grant gated,
  drag + spring snap-to-edge, tap opens Qumi, long-press hides.
- **Assistant actions:** `AssistantActions` — AlarmManager
  reminders (exact only if granted, else labeled approximate),
  tap-only single location fix, SMS/call-log/notification
  read-only summaries (opt-in + grant; no send path, never
  premium SMS; SMS draft opens the user's SMS app), Termux
  detection + RUN_COMMAND intent (user-typed, visible session).
  Accessibility screen-text is a separate opt-in (password fields
  skipped, capped/throttled, queued asleep/forced only).
- **ADB/Shizuku deep menu:** `DeepMenu` live status (dev options /
  adb / wireless debugging flags, Shizuku installed+version),
  pairing instructions + code-note entry, system-settings
  intents. No Shizuku API library bundled, no bypass.
- **libqq-env:** `EnvInstaller` — not bundled; on confirm,
  downloads Alpine minirootfs from dl-cdn.alpinelinux.org only,
  SHA-256 vs Alpine's published checksum (+ optional pin),
  traversal/symlink/device-safe tar.gz unpack. Files only, not
  executed yet.
- **Bundled dashboard:** `DashboardRunner` + build-apk.sh package
  `dashboard/target/<triple>/release/qq-dashboard` as
  `libqq-dashboard.so` when present; Settings says plainly when
  it is not bundled. Token via `QUMI_DASH_TOKEN` env.
- **Train A/B/C UI** wired to qq `/api/train`,
  `/api/train/pairs`, `/api/train/scrape?consent=1` (+ status /
  cancel) in both Settings UIs.
- Chat spring pop-in (Compose spring + Java overshoot), twinkling
  sleep stars, PiP button + auto-PiP while streaming, QBits mood,
  ChatStore .bak restore fallback + restore report, landscape
  rail / rotation without losing chat.
- Phone-untested (TCL K33); no emulator/screenshot claim.

## First-run guide (issue #8, v0.8.3)

- A fresh install opens `FirstRunActivity` before the main screen. The
  guide is: hello card, brain folder, each permission in
  `PermissionCatalog` one at a time (one plain sentence on what it does
  for her and one on what it costs the person), QBits left off, then a
  summary. `Skip for now` at hello or `Open Qumi` writes the
  `first-run` marker in Qumi's own SharedPreferences. The second launch
  and install-over updates skip the guide.
- Every permission starts off and stays off unless the person taps to
  ask Android. Skipping records nothing. Accessibility, notification
  access and device admin are never offered or enabled by the guide,
  and the guide says so. The guide never creates anything in the brain
  folder until the person chooses. A chosen folder is read through
  Android's folder picker: a `.neurons` export is imported with the real
  `qq import`, brain state files are copied only after yes, and an
  unreadable folder shows a plain error so the person can pick again.
  Her working brain always stays in Qumi's private `files/qumi` folder.
- Settings has a `Restart the guide` row that opens it again from step
  one without writing or turning on anything.
- `build-apk.sh` compiles and runs `FirstRunStateTest` with the desktop
  JDK before the APK build. It covers the `first-run` marker, restart,
  the default-off permission choices, restricted permissions, brain
  file detection and size text.

## Screen reader and large text (issue #12, v0.8.7)

- **Spoken labels.** Every button and card has a spoken label in plain words.
  Icon-only top-bar buttons say what they do (`Open the menu`, `Start a new
  chat`, `Show Qumi in a small floating window`, `Open settings`); the input
  row says `Talk to Qumi with your voice`, `Share a file with Qumi to learn
  from`, `Send your message`. Navigation tabs, drawer items, chat bubbles (who
  said it), the offline line, the crash card, the first-run buttons, the
  update card and the model card have labels too. Buttons on the model card
  say `Download this model to the phone` instead of reading a file name.
- **Large text.** Every text size is in `sp`, so the phone font scale grows
  it. Fixed heights that could cut text (bottom nav bar, buttons, switches,
  chart rows) now wrap with at least 48dp height. The stats chart text uses
  `sp` and the chart grows taller with the font scale.
- **Touch targets.** Every button, switch, tab, drawer row and clickable chip
  is at least 48dp by 48dp with space between rows. Size helpers round up so
  a 48dp target is never smaller.
- **Announcements.** The offline line, crash card, update check result (when a
  newer update is found), update download progress, model download progress,
  download result, first-run errors and permission status are live regions
  and announce themselves when they change. Progress speaks at the start,
  every 10 percent and the end, not on every small byte jump.
- **Solid Ember kept.** No liquid glass on the phone.
- `build-apk.sh` compiles and runs the pure-Java `A11yStateTest` with the
  desktop JDK beside the other state tests. It checks plain labels, one-time
  announcements, progress steps, 48dp targets and `sp` scaling.
- Phone-untested (TCL K33): TalkBack reading order, real live-region speech,
  double-tap targets, and large font scale layout on the phone screen. Proven
  offline: desktop `A11yStateTest` and the Java compile against `android.jar`.

## Model download card (issue #11, v0.8.6)

- **Settings > Model** lists the model files Qumi can use. The list comes from
  her local `qq serve` (`GET /api/models`), which reads the newest GitHub release
  through the same release parser as issue #7. Only `.gguf` assets from an
  `OpenFiddles/Qumi` release link are accepted. Each file shows its name, size
  and whether it is already on the phone. When GitHub reports no size, the card
  says plainly `size not known`.
- **Space check first.** The card shows the real free space on the phone and
  whether the model fits. A download never starts offline, for an unknown size,
  or when the model does not fit.
- **One tap, no background fetch.** Nothing downloads at launch or in the
  background. Tapping Download starts the real download once. Replacing a model
  already on the phone needs a clear yes in a confirm dialog; the old file is
  deleted only after the new copy arrives and passes its check.
- **Progress and cancel.** The card shows percent and bytes while it runs. Cancel
  stops it and deletes the `.part` half file.
- **Checksum.** When the release `SHA256SUMS` has an entry, the finished file is
  checked against it and the line says whether it matches. A mismatch deletes
  the file. Without a published checksum the line says plainly that it was not
  checked.
- **Folder.** The model goes in `files/qumi/qq.agent/models/<name>/` with a
  `model.txt` manifest, the folder qq already uses for her models. Her `.neurons`
  data and diary are never touched. Honest states: no network, no free space,
  download failed, download cancelled, download done, checksum mismatch, no
  model published yet.
- Reuses `ConnectivityWatcher` from issue #10, `QumiApi`, `UpdateChecker.sha256Hex`
  and the Rust release parser from issue #7. `build-apk.sh` runs `ModelStateTest`.
- Phone-untested (TCL K33): the card, real GitHub download, cancel and replace
  dialog need on-device verification. Proven offline: desktop `ModelStateTest`
  and Rust `version` tests.

## Offline line and honest update skip (issue #10, v0.8.5)

- One shared connectivity listener, `ConnectivityWatcher`, is installed
  once from `QumiApp`. It uses Android's own default network callback
  (`ACCESS_NETWORK_STATE`, already in the manifest; no new permission)
  and reads the real network state: a network counts as usable only if
  Android says it has internet and is validated. No polling loop, no
  retry loop, no wake lock, no network request of its own.
- On Main, Settings and First run, `OfflineLine` shows one small plain
  line at the top when there is no usable network:
  `Qumi is offline. Talking to her, her memory, her diary and the backups
  still work.` No pop-up and no dialog. When the network comes back it
  shows `Qumi is back online.` and hides itself after 3 seconds, with no
  tap. The pure-Java wording and banner state live in `OfflineState`.
- The update check in Settings skips when the phone is offline and says
  `Qumi update check: offline, so I cannot check for a release right now.`
  It makes no request and does not retry in a loop. When the network
  comes back while that line is shown, it runs one real check. Nothing is
  queued or sent later, and her brain and diary are read-only.
- `build-apk.sh` runs `OfflineStateTest` with the desktop JDK beside the
  other state tests: the plain words and the banner transitions with
  explicit caller times. The test never pretends a real network state.
- Phone-untested (TCL K33): the line on a real phone with airplane mode
  or no signal, the back-online line hiding itself, and the update skip
  with the real Android network callback. Proven on desktop: the
  pure-Java state tests, and the Java compile against `android.jar`.

## Crash recovery card (issue #9, v0.8.4)

- `QumiApp` installs `QumiCrashHandler` when the process starts. If the
  main thread dies from an uncaught error, it writes one small line to
  `files/last-crash.txt` (unix time, error type, last screen name from
  `QumiCrashHandler.setScreen`, set by Main, Settings and First run),
  then hands the error to Android's own handler. Android still shows
  its normal crash dialog. Nothing is hidden and nothing is sent
  anywhere.
- On the next start, when that file exists, `CrashCard` sits at the top
  of the first screen (above the top bar and drawer; also on the
  first-run screen). It says what happened, when, and that it was the
  last run. Two buttons: `Save a backup` runs the real `qq backup`
  binary (`QumiService.runQqReadOnly`) and the card shows where the
  copy went, or plainly that the backup could not be made and why;
  `Start Qumi` dismisses the card and deletes the crash file, so one
  crash shows at most one card.
- A third line runs the real `qq verify` binary on live data
  (`runQqReadOnly`, read-only, same check as `qq verify`, no second
  copy of the logic). Honest states: `Her data is whole: N of M files
  are readable.`, `Her data is not whole: <file> is missing/unreadable/
  not valid ...`, or `Her data could not be checked: <reason>.`
- `runQqReadOnly` never writes `crash.log` into her data folder when
  qq exits non-zero, so verify's exit 1 and a refused backup stay
  read-only on her brain and diary.
- `build-apk.sh` runs `CrashStateTest` with the desktop JDK beside
  `FirstRunStateTest`: the crash line, time text, card words, and the
  parsing of real `qq verify` and `qq backup` output. The tests never
  trigger a crash in the app.
- Phone-untested (TCL K33): real crash dialog after the handler writes
  the note, the card on screen after a real crash, the backup button
  and verify line on live phone data. Proven on desktop: the pure-Java
  state tests, and the existing Rust tests that pin the `qq verify` and
  `qq backup` output formats this card reads.
