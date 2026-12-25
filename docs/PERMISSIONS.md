# Qumi permissions — off by default, warned, user's decision

PDF rules that govern everything here:

- "Uses every permissions possible (sensitive ones must be warned and it's
  their decision to enable it)."
- "Warn users that it's advised not to install unofficial versions, some
  could be spies, your choice, your responsibility."
- "She can train using the available permissions. (Only when she is sleep
  or you force it.)"

## Hard rules

1. **Everything off by default**, on every platform. No permission is
   requested at first launch; each is asked for only when the user turns
   it on in settings, with a plain-language warning first.
2. **Sensitive = warned.** Location, health, SMS, call logs, screen
   content, notifications, admin, assistant replacement: extra warning
   explaining what she could learn and that training may use it while
   asleep/forced.
3. **Training use is gated:** permitted data is used for training only
   while she is asleep or when the user forces it. Never live-harvested
   into training while chatting.
4. **Unofficial-build warning** in first-run + permissions UI on every
   platform: only install Qumi from official OpenFiddles sources;
   unofficial builds could be spies; your choice, your responsibility.
   This matters most exactly because these permissions exist.
5. **Revoking works:** turning a permission off stops collection and
   stops future training use; already-trained weights cannot be
   "untrained" — say that honestly in the UI instead of promising it.
6. Platform presentation (PDF): **macOS** sensitive permissions in a
   hidden menu, all off; **Windows/Linux** sensitive menu not hidden,
   right beside regular permissions; **Android/iOS** warned in place.

## Permission map

| Permission (PDF) | Android | iOS | Desktop | Notes |
|---|---|---|---|---|
| Read notifications | possible (notification listener), sensitive | **impossible** for apps | OS-dependent | Android: warn heavily. |
| Replace Google/default assistant | possible (assistant role) | **impossible** (cannot replace Siri) | n/a | |
| See content off your screen | possible (accessibility / media projection), sensitive | **impossible** outside user-started share | possible with OS capture consent, sensitive | Accessibility-service abuse is exactly the spy pattern — warn. |
| Run commands in Termux | possible only if Termux installed — **detect first, only offer then** (PDF) | impossible (no Termux) | n/a (native shell is a separate, dangerous decision) | Never offer the toggle when Termux is absent. |
| Health status | Health Connect, sensitive | HealthKit, sensitive | n/a mostly | OS consent sheet still applies. |
| Call logs | possible, sensitive | **impossible** | n/a | |
| SMS read | possible, sensitive | **impossible** | n/a | |
| SMS write/send | possible, sensitive | **impossible** to send silently | n/a | Sending as the user needs per-message confirmation design. |
| SMS premium | possible, **money risk** | impossible | n/a | Premium SMS can charge the user; strongest warning, maybe refuse to ship. Alyshia's call. |
| Admin app | device admin, sensitive | **impossible** for App Store apps | admin/elevation is a separate decision | |
| Location | possible, sensitive | possible, sensitive | OS-dependent | Precise vs approximate choice where OS offers it. |

"Impossible" means the OS does not offer it to apps — the UI must say so
(as the iOS scaffold does) instead of showing a dead toggle that pretends.

## Scaffold state

- iOS: `PermissionsView` lists these off-by-default with warnings and
  impossible-on-iOS labels; toggles only record choice, request nothing.
- Desktop: no permission code; menu placement rules recorded in
  `desktop/README.md`.
- Android/qq/dashboard: owned by those trees; this document is the rule
  they must implement. Verify there — not certified here.
