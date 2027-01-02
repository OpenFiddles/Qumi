#!/bin/bash
# Pure-Java state tests (desktop JDK). No Android SDK needed.
# Runs in CI and from build-apk.sh: first-run, crash card, offline line,
# model card, screen reader state, share-into-Qumi state and diary search state.
set -euo pipefail
cd "$(dirname "$0")"
rm -rf build/test-classes
mkdir -p build/test-classes
javac -source 17 -target 17 -d build/test-classes \
  app/src/org/openfiddles/qumi/FirstRunState.java \
  app/src/org/openfiddles/qumi/CrashState.java \
  app/src/org/openfiddles/qumi/OfflineState.java \
  app/src/org/openfiddles/qumi/ModelState.java \
  app/src/org/openfiddles/qumi/A11yState.java \
  app/src/org/openfiddles/qumi/ShareState.java \
  app/src/org/openfiddles/qumi/DiarySearchState.java \
  app/src/org/openfiddles/qumi/ChatResumeState.java \
  app/src/org/openfiddles/qumi/ThinkingState.java \
  app/src/org/openfiddles/qumi/SpeakState.java \
  app/src/org/openfiddles/qumi/CopyState.java \
  app/src/org/openfiddles/qumi/ChatsState.java \
  app/src/org/openfiddles/qumi/ChatFile.java \
  test/org/openfiddles/qumi/FirstRunStateTest.java \
  test/org/openfiddles/qumi/CrashStateTest.java \
  test/org/openfiddles/qumi/OfflineStateTest.java \
  test/org/openfiddles/qumi/ModelStateTest.java \
  test/org/openfiddles/qumi/A11yStateTest.java \
  test/org/openfiddles/qumi/ShareStateTest.java \
  test/org/openfiddles/qumi/DiarySearchStateTest.java \
  test/org/openfiddles/qumi/ChatResumeStateTest.java \
  test/org/openfiddles/qumi/ThinkingStateTest.java \
  test/org/openfiddles/qumi/SpeakStateTest.java \
  test/org/openfiddles/qumi/CopyStateTest.java \
  test/org/openfiddles/qumi/ChatsStateTest.java \
  test/org/openfiddles/qumi/ChatsSearchStateTest.java \
  test/org/openfiddles/qumi/ChatsPinStateTest.java
java -cp build/test-classes org.openfiddles.qumi.FirstRunStateTest
java -cp build/test-classes org.openfiddles.qumi.CrashStateTest
java -cp build/test-classes org.openfiddles.qumi.OfflineStateTest
java -cp build/test-classes org.openfiddles.qumi.ModelStateTest
java -cp build/test-classes org.openfiddles.qumi.A11yStateTest
java -cp build/test-classes org.openfiddles.qumi.ShareStateTest
java -cp build/test-classes org.openfiddles.qumi.DiarySearchStateTest
java -cp build/test-classes org.openfiddles.qumi.ChatResumeStateTest
java -cp build/test-classes org.openfiddles.qumi.ThinkingStateTest
java -cp build/test-classes org.openfiddles.qumi.SpeakStateTest
java -cp build/test-classes org.openfiddles.qumi.CopyStateTest
java -cp build/test-classes org.openfiddles.qumi.ChatsStateTest
java -cp build/test-classes org.openfiddles.qumi.ChatsSearchStateTest
java -cp build/test-classes org.openfiddles.qumi.ChatsPinStateTest
