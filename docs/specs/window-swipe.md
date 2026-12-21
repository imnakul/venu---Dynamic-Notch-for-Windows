# Window Swipe

Snapshot before the dedicated page and sensitivity update — `a7ef9cb`.
Decisions — [2026-12-21](../DECISIONS.md#2026-12-21--window-swipe-controls-and-previews).

1. Window Swipe starts off under Preferences › Features and works independently of the Dock and Notch. Show New on Preferences, Features and the Window Swipe row through the first visible visit. Track it separately from the Dock and Control Center badges.
2. Slide only during the gesture. Leave ordinary Dock switching, Genie, Alt + Tab and the notch mouse shortcut intact. Honor reduced motion.
3. Hold Alt or a chosen key. Swipe mouse uses horizontal movement without a click. Scroll mouse slides left on wheel up and right on wheel down. Keep the order fixed. Release the key to activate the selection. Escape or returning to the current window cancels.
4. Include open and minimized windows across screens. Show previews on the starting screen, leave real windows in place and restore a minimized selection on its original screen. Avoid saving images and keep a readable title if a preview is unavailable.
5. Start with the current window in the center, the most recent on the left and older ones to the right. Enlarge the center preview, show smaller neighbors and outline the selection in the Settings accent color.
6. Migrate prior trigger choices to Alt and Swipe mouse. Leave Back and Forward available to apps. Explain that a custom letter, number or function key can also reach the active app.
7. Keep only the switch in Preferences › Features. When enabled, show Window Swipe after Dock in the sidebar in every layout. Its Controls page contains Mouse gesture, Hold key and Sensitivity. The announcement opens this page when enabled and the feature switch otherwise.
8. Remember sensitivity separately for each gesture. Keep 100% as the default for existing and new settings. Lower values require more movement or scrolling. At 50% a full wheel notch counts as half a window. Keep the last window reachable near a screen edge.
9. Above 100%, speed up consecutive wheel notches. Keep an isolated notch and the first notch after reversing at one window so every window stays reachable.
