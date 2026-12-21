# Window Swipe

Snapshot before the controls and preview update — `a1286d6`.
Decisions — [2026-12-21](../DECISIONS.md#2026-12-21--window-swipe-controls-and-previews).

1. Window Swipe starts off under Preferences › Features and works independently of the Dock and Notch. Show New on Preferences, Features and the Window Swipe row through the first visible visit. Track it separately from the Dock and Control Center badges.
2. Slide only during the gesture. Leave ordinary Dock switching, Genie, Alt + Tab and the notch mouse shortcut intact. Honor reduced motion.
3. Hold Alt or a chosen key. Swipe mouse uses horizontal movement without a click. Scroll mouse slides left on wheel up and right on wheel down. Keep the order fixed. Release the key to activate the selection. Escape or returning to the current window cancels.
4. Include open and minimized windows across screens. Show previews on the starting screen, leave real windows in place and restore a minimized selection on its original screen. Avoid saving images and keep a readable title if a preview is unavailable.
5. Start with the current window in the center, the most recent on the left and older ones to the right. Enlarge the center preview, show smaller neighbors and outline the selection in the Settings accent color.
6. Migrate prior trigger choices to Alt and Swipe mouse. Leave Back and Forward available to apps. Explain that a custom letter, number or function key can also reach the active app.
