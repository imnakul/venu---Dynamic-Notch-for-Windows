# Switch Windows

Snapshot before the dedicated page and sensitivity update — `a7ef9cb`.
Snapshot before the Switch Windows rename, hint and backgrounds — `ae5e7aa`.
Snapshot before the slide and border fixes — `fca7197`.
Decisions — [2026-12-21](../DECISIONS.md#2026-12-21--window-swipe-controls-and-previews).

1. Switch Windows starts off under Preferences › Features and works independently of the Dock and Notch. Show New on Preferences, Features and the Switch Windows row through the first visible visit. Track it separately from the Dock and Control Center badges.
2. Slide only during the gesture. Leave ordinary Dock switching, Genie, Alt + Tab and the notch mouse shortcut intact. Honor reduced motion.
3. Hold Alt or a chosen key. Swipe mouse uses horizontal movement without a click. Scroll mouse slides left on wheel up and right on wheel down. Keep the order fixed. Release the key to activate the selection. Escape or returning to the current window cancels.
4. Include open and minimized windows across screens. Show previews on the starting screen, leave real windows in place and restore a minimized selection on its original screen. Avoid saving images and keep a readable title if a preview is unavailable.
5. Start with the current window in the center, the most recent on the left and older ones to the right. Enlarge the center preview, show smaller neighbors and outline the selection in the Settings accent color.
6. Migrate prior trigger choices to Alt and Swipe mouse. Leave Back and Forward available to apps unless one is chosen as the hold key (see 13). Explain that a custom letter, number or function key can also reach the active app.
7. Keep only the switch in Preferences › Features. When enabled, show Switch Windows after Dock in the sidebar in every layout. Its Controls page contains Mouse gesture, Hold key, Sensitivity, Background and Show activation hint. The announcement opens this page when enabled and the feature switch otherwise.
8. Remember sensitivity separately for each gesture. Keep 100% as the default for existing and new settings. Lower values require more movement or scrolling. At 50% a full wheel notch counts as half a window. Keep the last window reachable near a screen edge.
9. Above 100%, speed up consecutive wheel notches. Keep an isolated notch and the first notch after reversing at one window so every window stays reachable.
10. Holding the key alone for 300 ms shows an optional hint near the pointer. Default to on. Start any gesture immediately. Release, other shortcuts or a foreground change dismiss the hint without selecting anything.
11. Default to Frosted glass. Offer Transparent tint, None (previews and captions only) and Solid. Keep the old saved feature and shortcut keys. Sample glass once per gesture. Solid keeps the original painted background.
12. Keep the larger center preview. Ease its magnification at both ends and keep horizontal movement continuous through fast scrolling and reversals. Small pointer movements around halfway must leave the outline stable, including near screen edges. Keep a distant wheel destination visible in the leading side slot until it slides into place. Release uses the selected swipe preview or the requested wheel destination even during a slide. Keep reduced motion immediate.
13. Accept the Back and Forward mouse buttons as the hold key. Hold the press back from the app while held. A release within 300 ms that never browsed windows is sent on as a normal click. Longer holds are not sent. Leave the button alone when another key or mouse button is already down. A notch shortcut on the same button wins over the notch.
14. Custom key replaces the dropdown with a set button and Cancel. Click the set button, then press a key or side button. A click elsewhere stops listening. Cancel, Esc, leaving the page or closing Settings restores the dropdown with the old key.
