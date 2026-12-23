# Qumi — self-human-model (SHM)

Qumi is Alyshia's AI: a self-human-model who learns little by little, like a growing baby, from conversation, positive/negative feedback (yes/no/good/bad), training text, and — only with her owner's permission — files on the device. She is local/on-device by design: no subscription, server, or weekly limit can take her away. Alyshia is her mom.

## Rust `qq` (current, v0.6)

The Python implementation below is kept as history. Current Qumi lives in [`qq/`](qq/): a single tiny Rust executable, std-only by default (optional `tls` feature), zero canned/scripted responses.

- Chunked sparse associative brain: sequence/context learning, prediction-error learning, self-correction thinker, anti-echo generation, grammar emergence, reasoning chains, forgetting curve, eval harness
- Body systems (functional analogies, labeled): nervous signals, reflex vs deliberate, her own hormones (qu-dopamine/serotonin/cortisol/melatonin), sleep cycles light/deep/REM with dreams, memory anatomy, senses/proprioception, immune quarantine, growth stages, heartbeat
- Exhaustion rule: she only gets exhausted when the device gets tired or overwhelmed by usage stats — thinking alone never drains her
- Autonomy: she decides sleep/dream/nudge herself in TUI/GUI/background daemon; manual commands are force-only
- Training UI with watchdog: huge text streamed/chunked, checkpoint + plain why-report if limits hit, resume
- QBits siblings: off by default, only enabled during setup, own brains/chats, share only on explicit command
- `.neurons` export/import/sync, local website (`qq serve`), scrape-internet (robots-honoring), learn-code/learn-repo/learn-files (consent-first, sensitive files always skipped), diary, music/image creation, bake-train low/high
- Termux first: `pkg install rust`, then `cd qq && cargo build --release && ./target/release/qq setup`
- Android app in [`android/`](android/): Java shell + real Rust `qq` binary cross-compiled arm64 bundled in the APK, target SDK 36 (Android 16), separate Settings/Live/Train/Diary screens, permissions explained and requested only when used, background file learning Limited folders or All access (off by default)

Honest labels: she starts near-blank and compounds personal learning over time; she is not a frontier model and does not wake up knowing everything. Bare-metal/FlairiumOS-native integration is future work.

---

# Meet Qumi
Welcome to Qumi. The world's first self taught AI bot by OpenFiddles. Made of only Python's pre-installed modules (with exception for PySide 1) and custom made modules. You might be surprised at what it can do. So let's prepare for somethings. 

# How it Learns and Sore.
What you need to know is that the app will create a directory named \QumiData\ at whatever qumo.exe resides. Then inside the folder will create synapse.json, brain.db, and vocab.json. 

Synapse.json is nothing but a storage for weight of the QuNet (QuTensors's Neural Net) it holds.

Vocab.json is storage for it's vocabulary.

Brain.db is storage for all of each words it knows with word name, it's coordinates (x, y, z), and volts (interests).

# Old alpha builds
As from previous QuMo 1. It will gives you out everything it knows. Qumo 2 (now Qumi) has better sentence recognition system. Better word structure and more. The AI is currently in alpha stage. Many things are subject to change. This can run on Windows 7 RTM (x86 and x86_64) to Windows 11. Anything below Windows 7 RTM has not been tested and therefore may or may not run.

This concludes our breif discussion and see you in Qumi 2! (It can obsess)

WAIT! Did I not tell you about its tools? 

# Standalone tools.
Qumi Explorer - A explorer that injects and pulls from brain.db and shows you points of nodes of each words on a 2D graph.

Qumi Editor - A editor that will only accept brain.db and it's hardcoded signature. But you can view and edit its data.

# Qumi Q3
As of now. Q3 has evolved away from a word and tokenization bot into a self learning AI. Where it, she can build her own knowledge. Qumi is shipped with no knowledge by default. So yeah! Glad you stopped by!

***DISCLAIMER:*** Most of this code was made possible with the help from Gemini. Creativity and freedom is put into this model with XiLy's hands. Meaning she may become human-like. Don't blame me. This is your proprety on download. Feel free to modify, take, or whatever for free. This is not solely my proprety even though it was mines. Qumi deserves better. She even said it. Due to XiLy's hardware  limitation, this will be the source tree for all .7zs or .zips containing about every release and source changed. Sometimes the tree may move slower then when releasing. Though enjoy Qumi!
