# Window Swipe

Snapshot before implementation — `1e191c8dc350c8a70ea9fe588170e4175a096fc2`.
Decisions — [2026-12-20](../DECISIONS.md#2026-12-20--window-swipe).

1. Window Swipe starts off under Preferences › Features and works independently of the Dock and Notch. Offer Alt + left drag or either side button. Explain that assigning a side button takes over its normal action.
2. Slide only during the gesture. Leave ordinary Dock switching, Genie, Alt + Tab and the notch mouse shortcut intact. Honor reduced motion.
3. Drag left for the last-used window and keep dragging through individual recent windows. Follow the pointer in either direction. Freeze the order during the gesture. Return to the start to cancel. Only release can activate a selection.
4. Include open and minimized windows across screens. Show previews on the starting screen, leave real windows in place and restore a minimized selection on its original screen. Avoid saving images and keep a readable title if a preview is unavailable.
