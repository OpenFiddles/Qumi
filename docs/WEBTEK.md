# WebTek integration plan — LAST, not implemented

PDF: "Integrate with WebTek by OpenFiddles account management system, this
is the last thing here." This document is the plan only. **No WebTek code,
account client, or sync protocol exists in this scaffold**, and none
should be built until the local/host pieces work and Alyshia says go.

## Goal

A WebTek (OpenFiddles account) identity lets Qumi's data follow the user
between devices — phone, desktop, host server — without any device
silently overwriting her brain. Local-first always: she must keep working
with no account and no network (open-and-free promise; a paid service may
exist, the code stays public).

## Sync/merge model (git-branch-like, per PDF)

The PDF describes server sync first, WebTek last; the same merge model
should serve both so there is one protocol, not two:

1. Each device keeps her files locally (`qq.agent/…`, `.neurons`,
   `.quMine`, `.quFavorites`, memories).
2. Sync asks first: "Merge data from this device to the server?" — never
   silent, never automatic-overwrite.
3. Diff before merge: show what changed on each side (like git diff),
   per file/memory, in plain language.
4. Merge like branches: non-conflicting changes combine; conflicts
   (same memory edited two ways) are kept as both versions for the user
   — or Qumi — to resolve, never last-writer-wins by stealth.
5. History: keep merge history so a bad merge can be undone (like git
   commits). Her brain is not disposable state.

## Account pieces (when its turn comes)

- Sign up / sign in with WebTek account (local-only mode remains fully
  functional without one).
- Device list: which devices hold her data, which is hosting, revoke a
  device.
- Transport security + encryption decisions need explicit design review
  before any brain data leaves a device; account tokens never logged,
  never in the repo, stored in OS secure storage only.
- What the server may/may not see (end-to-end encrypted sync vs
  server-readable) is Alyshia's decision to make with the trade-offs
  spelled out — not a default chosen in code.

## Explicit non-goals for now

- No account requirement to use Qumi.
- No cloud training, no uploading her data for anyone else's model.
- No implementation in `ios/`/`desktop/` beyond the honest disabled sync
  stub in the iOS scaffold.

## Order of work (when Alyshia green-lights WebTek)

1. Local host sync/merge protocol (device ↔ qq host) proven first.
2. WebTek auth client + device registry.
3. Same merge protocol over WebTek transport.
4. Conflict-resolution UI on Android/dashboard/desktop/iOS.
