# Venu Privacy Policy
Last updated: 22 December 2026

Venu is developed by Nakul Srivastava and published by JagatBandhu. This policy describes Venu 0.11.0 and its optional integrations.

## Local processing
Venu processes desktop features on your device. Depending on the features you use, this can include media titles, artists and artwork, system statistics, calendar event details, reminders and status items, selected images, Shelf file paths, clipboard text, Windows notification content, developer-tool usage data, and messages sent to its local notification endpoint. Glass rendering reads desktop pixels behind the notch into memory. No Venu account is required.

## Local configuration
Preferences and content you enter, including reminder text, priorities, image paths, Shelf paths and folder settings, and calendar feed URLs, are saved in a local configuration file, normally %APPDATA%\venu\config.json. This file is not encrypted. Treat private calendar links as secrets. Venu may import an older configuration from %APPDATA%\movingtext\config.json. A local startup log at %LOCALAPPDATA%\Venu\startup.log records limited lifecycle and diagnostic information.

## Dock
The optional Dock stores pinned paths and separators in local preferences. While enabled it checks open windows, reads program paths and icons and displays window titles in the app menu. It samples the pixels behind its glass. Window previews are off by default. When enabled, resting the pointer over a running app requests an in-memory window snapshot or reuses a minimized image from Genie. Venu discards the hover preview when you move away. Opening an app menu asks Windows for that app’s recent items. Venu displays up to five filesystem destinations and does not save a history of them. A local helper temporarily hides Windows taskbars while the Dock is enabled. The optional clock panel reads local system status. The Dock reads your Windows taskbar pins without changing them. Choosing Keep in Venu for a Windows shortcut saves a local copy under Dock/Pins in the preferences folder.

Genie checks the active window’s position and matches Venu launches to the corresponding app. It can prepare an image of the active window and keep up to eight minimized window images in memory, with a combined limit of 32 MiB for those minimized images. Restoring or closing a window releases its saved picture. Venu does not upload or write these images to disk. You can disable Genie separately. Pin and open only files you trust.

## Control Center and Switch Windows
Control Center reads Windows device status, nearby Wi-Fi networks, tray icons, media and notifications for its panels. Opening a supported app’s menu in the Dock or Control Center requests a CPU and memory sample. Switch Windows uses window titles and live previews from Windows to show your choices during a gesture. The Settings previews for Switch Windows and Control Center use sample content.

## Shelf
Shelf stores paths rather than copies of your files. It reads configured folders to show recent files and can generate local thumbnails in memory. Selecting a pinned item can open the file or folder, launch an application, or run a script using Windows. Only pin and open items you trust.

## Clipboard history
Clipboard collection is off by default. If enabled, Venu reads Unicode text from the Windows clipboard and keeps its history in memory, with text limited to 4,000 characters per entry. It honors supported private-clipboard markers and the Windows flag that excludes content from clipboard history, but cannot guarantee that every sensitive item is marked by its source. Avoid copying sensitive text while history is enabled. Disabling clipboard history clears its in-memory entries. Clipboard history is not saved as a permanent archive.

## Windows notifications
In the packaged Store version, Windows notification collection is optional and off by default. After you connect it and grant Windows permission, Venu can read current Windows toast notifications, including the source app, title, body, and time, and display them in the notch. Retained records are in memory only and are not a permanent or restart-persistent archive. Removing a notification from Windows does not necessarily remove the retained Venu record immediately. Disconnecting stops collection but does not itself clear already retained notifications; use Venu dismissal or clear controls, or exit Venu, to remove them from memory. You can revoke access through Windows settings.

## Other in-memory data
Media details, parsed calendar events, the latest coding-tool usage snapshot, image and rendering caches, and Venu notifications are held in memory for the application session. Original images, files, and calendars remain under your control.

## Optional network connections
If you configure an online iCal feed, Venu downloads it directly from the URL you provide. The feed provider receives the request and ordinary connection information such as your IP address. Use a trusted HTTPS feed; a local ICS file can be used instead. Third-party calendar and media services have their own privacy practices.

## Update checks
Outside the Microsoft Store version, Venu asks GitHub (api.github.com) whether a newer version exists shortly after it starts and then once a day, and whenever you press Check for updates. GitHub receives the request and ordinary connection information such as your IP address, plus a User-Agent header naming Venu and its version. If you press Update, Venu downloads the new version from github.com and installs it only if it matches the checksum GitHub publishes. No other data is sent. Turn off automatic checks in Preferences › General › Check automatically; manual checks still work. GitHub's privacy practices apply to these requests.

## Developer integrations
Local reading under Widgets › AI usage is off by default. When enabled, displaying the widget starts a background read of recent Claude Code and Codex session files, including any second history folders you choose. These files can contain conversations. Venu keeps counters, timestamps, hashed identifiers for removing duplicates and file positions in memory. It does not save or transmit conversation text. Additional folder paths are saved in preferences. Counts from logins sharing a folder are combined. Disabling local reading clears the local reports.

Refresh limits through Codex is optional and off by default. It starts the installed Codex app server to request current limits for the primary signed-in profile. Codex handles authentication and may contact OpenAI. Venu does not read sign-in secrets.

Optional scripts send selected coding-tool usage metrics or event messages to a local HTTP endpoint, normally 127.0.0.1:18923. Some notification hooks can include an excerpt from tool output. Review the scripts and avoid sending sensitive content. The endpoint is bound to this computer and is not authenticated; other local software can submit events.

## Your choices and deletion
Disable optional collection and integrations in Settings, remove Shelf entries and calendar feeds, and clear Venu notifications using the in-app controls. To reset stored preferences, exit Venu and delete %APPDATA%\venu. If present, remove the legacy %APPDATA%\movingtext\config.json to prevent it being imported again. Delete %LOCALAPPDATA%\Venu\startup.log to remove the diagnostic log. Paths can differ because of Windows packaged-app storage behavior. Remove separately configured agent hooks to stop their submissions. Do not rely on uninstalling alone to remove all settings or other local data. These steps do not delete your original pinned files, images, scripts, or calendar files.

## Questions
Contact the developer through https://github.com/imnakul/venu---Dynamic-Notch-for-Windows/issues. Do not post private calendar links, clipboard contents, notification text, or other sensitive data in a public issue.

This policy will be updated if Venu introduces new data-handling features.
