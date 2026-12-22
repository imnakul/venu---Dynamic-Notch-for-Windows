# Parked ideas

## Arc Quick Action Center

Parked on 19 December 2026. The following is the original discussion, saved in full for later.

---

*(Discuss)* **Locked — the Arc becomes Venu’s Quick Action Center.**

I like this direction because the Dock already handles launching applications. The Arc can focus on getting things done without interrupting your current work.

## 1. How the Arc would work

Hover near the screen edge, and a curved arrangement of icons appears. Scroll to rotate through actions. Each icon can behave differently.

| Action | Behaviour |
|---|---|
| 🎙️ Microphone | Toggle mute, with live status |
| 📷 Screenshot | Capture a selected area |
| ⏺️ Screen recording | Open recording controls |
| 🔊 Volume | Expand a small volume slider |
| 🌙 Do Not Disturb | Toggle notification suppression |
| 💬 Teams | Show recent messages and available actions |
| ✳️ Claude | Open a compact conversation panel where supported |
| 📁 Custom shortcut | Execute a configured shortcut or open a folder |

## 2. How we avoid maintaining every application individually

**My take — build three reusable capabilities.**

### A. Native quick actions

Venu controls these directly. We already have microphone, sound and several other controls implemented.

### B. Universal application cards

Whenever someone adds an application, Venu can automatically provide:

- Application icon and name.
- Recent permitted notifications.
- Available Windows actions.
- Custom shortcuts.
- An option to open the full application.

**Research** — Windows also provides [App Actions](https://learn.microsoft.com/en-us/windows/ai/app-actions/actions-consume), which allow applications to expose supported actions to other software. We can use these wherever available.

### C. Compact web applications

This is the most interesting part.

We can build a reusable, miniature browser inside Venu using Microsoft's **WebView2**. When someone clicks a compatible application, a glass panel expands beside the Arc and loads its web interface.

Potential candidates include:

- Claude
- ChatGPT
- Microsoft Teams
- WhatsApp Web
- Gmail
- Slack
- Notion

We build the surrounding interface once. Each service continues maintaining its own web application.

Compatibility and sign-in behaviour need testing individually, particularly for enterprise applications.

## 3. Where custom development is still necessary

| Feature | Maintenance effort |
|---|---|
| System toggles | Low |
| Screenshots and recording shortcuts | Low |
| Application notification cards | Low |
| Custom shortcuts and commands | Low |
| Embedded web applications | Medium |
| Fully custom Teams inbox with replies | High |
| Fully custom Claude conversation history | High, with access limitations |

**Research** — Microsoft officially supports [reading Teams messages](https://learn.microsoft.com/en-us/graph/api/chat-list-messages) and [sending messages](https://learn.microsoft.com/en-us/graph/api/chat-post-messages) through its developer interface for supported work and school accounts.

Claude is different. Its [Messages API](https://platform.claude.com/docs/en/build-with-claude/working-with-messages) requires the developer to supply conversation history, and [API usage is billed separately](https://support.claude.com/en/articles/9876003-why-is-claude-api-usage-billed-separately-from-my-paid-claude-plan). I couldn't verify an official way to retrieve an ordinary Claude.ai user's existing conversations through that interface. An embedded web view is worth testing first.

## 4. Keeping Venu lightweight

I would implement the following behaviour from the beginning.

- No browser running until a web application is requested.
- Only one web application active at a time.
- Release its resources after inactivity.
- Preserve sign-in sessions where supported.
- No continuous background checking of every pinned application.
- Reuse Venu's existing notification system.
- Match the Dock's glass appearance and monitor refresh rate.

## 5. Locked decisions

- **Arc interaction** — edge hover, curved icons and mouse-wheel rotation.
- **Mixed actions** — toggles, commands, shortcuts and expandable application cards.
- **Application cards** — recent alerts, available actions and a compact web view where compatible.
- **Visual design** — Venu's existing frosted glass language.
- **Extensibility** — one shared implementation, with additional application-specific capabilities where worthwhile.

**My take** — this could become one of Venu's strongest distinguishing features. The first technical milestone should be proving that Claude and Teams work comfortably inside a compact web panel, including sign-in, memory consumption and keyboard input, before committing to the full implementation.

New terms: **WebView2** — Microsoft's component for displaying interactive websites inside a Windows application · **API** — an official way for applications to exchange information and perform actions.
