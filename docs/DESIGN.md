# Venu design language

Everything Venu draws takes its sizes, corners and text strengths from
`src/design.rs`. New UI uses these tokens and the shared parts below, and
does not paint its own controls or pick its own numbers.

## Shared tokens (`src/design.rs`)

| Group | Tokens |
| --- | --- |
| Corners | `CHIP` 6, `CONTROL` 10, `CARD` 16, `PANEL` 24 |
| Text size | `SMALL` 11, `BODY` 13, `HEADING` 15, `TITLE` 20, `NUMBER` 30 |
| Icons | `ICON_SMALL` 12, `ICON` 16 |
| Text strength on glass | `HIGH` .97, `MID` .74, `LOW` .60 |
| Fills and lines on glass | `CARD_FILL` .08, `HOVER_FILL` .11, `TRACK_FILL` .19, `SEPARATOR` .16, `DIVIDER` .30 |
| Status colours | `DANGER`, `WARNING` |
| Parts | `menu`, `switch`, `slider`: the row, knob and track sizes every surface shares |

## Rules for the notch, Dock, Control Center and menus

- **Accent and font** come from the notch settings. An accent too dark for
  glass goes through `design::on_glass` before it is painted.
- **The user's settings win.** Roundness, opacity, size and spacing the user
  picks override the tokens. Roundness 0 is square all the way in.
- **Small text needs 4.5:1 contrast** against solid themes
  ([WCAG 1.4.3](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html)).
  See-through themes put a soft dark backing behind small text.
- **Apply opacity once.** Multiply a colour's strength where it is painted
  or in the colour itself, never both.

## The automatic check

`settings_has_no_one_off_sizes` in `src/design.rs` runs with `cargo test`. It
reads `src/gui/*.rs` and fails, naming the file and line, on a gap, corner or
text size outside the shared steps. It covers Settings only: the notch, Dock
and Control Center scale their sizes, so review those by eye.

# Settings

## Colour tokens (`src/gui/theme.rs`)

| Token | Use |
| --- | --- |
| `bg`, `sidebar` | Window glass, tinted with the accent. |
| `card` | Dark glass card behind each group of settings rows in Old View. |
| `surface` / `surface_hover` / `surface_active` | Control fills: rest, hover, open or pressed. |
| `field` | Text box and slider-value wells. |
| `outline` / `outline_strong` | Control border at rest / on hover. |
| `divider` | Hairlines between rows and the card border. |
| `rail` | Slider track and switch track when off. |
| `accent`, `accent_wash` | Selected, on, focused. The wash is the soft selected fill. |
| `text_primary` / `text_secondary` / `text_tertiary` | Labels / help text / hints and section titles. |

Control colours are **solid** (97% opaque). Windows brightens thin
white films on this acrylic window many times over, which made translucent
controls look milky. The window and cards stay glass with the accent tint; cards use a dark tint, which is not brightened.

## Components (`src/gui/controls.rs`)

| Component | Call | Notes |
| --- | --- | --- |
| Button | `controls::button`, `Btn::new(..)` | `.primary()` main action, `.ghost()` quiet, `.danger()` remove or clear, `.small()` 26 px, `.selected(bool)` |
| Checkbox | `controls::check` | For picking several items. Tick draws in over 0.12 s. |
| Switch | `ui.toggle(..)` (`ToggleExt`) | For turning one setting on or off. |
| Dropdown | `controls::combo`, `controls::choice`, `controls::pick` | Chevron flips when open; selected row shows an accent tick. |
| Text box | `controls::field`, `controls::area` | Shared margin `FIELD_MARGIN`. |
| Slider | `controls::Slider` | Thin rail, accent fill, white knob, value box on the right. |
| Tabs | `controls::tabs` | Underline under the current tab; hover pill reaches 10 px past each side of the label. |
| Colour | `color_picker::color_picker_button` | Same height, corners and outline as a dropdown. |

## Sizes

- Control height `CONTROL_HEIGHT` 30, corners `CONTROL_RADIUS` 10 (`design::CONTROL`), Old View cards the same.
- Type: Geist; body 13, button labels Medium 13, help 12, section titles SemiBold.
- Spacing: 2, 4, 8, 12, 16 or 24; 8 between items (`GAP_S`), 12 between parts of a group (`GAP_M`). Rows are padded by `ROW_PAD_Y` inside cards.

## Rows (`src/gui/rows.rs`)

Label and help on the left, one control at the right edge.

| Row | Call |
| --- | --- |
| Slider | `row_slider`, or `slider_line` inside a group |
| Dropdown | `row_select` |
| Switch, with help | `feature_switch` |
| Heading, with help | `section_title`, `section_help`, `row_group` |
| Reset or match button | `row_action` |
| Wide content under its label | `row_stacked` |

## Page layout

- **Old View:** each page lists its sections, folded under titles, with
  every group of rows on a `card`.
- **New View and Experimental:** every page but Widgets has one tab per
  section. Rows sit flat on the window with full-width `divider`
  hairlines and no card; group titles are SemiBold 16 (`SIZE_HEADING`)
  in `text_primary`, the same as Appearance's own headings.
- A feature not yet tried can carry a small accent **New** pill over
  the top-right corner of its control, until it is first used.
- **Sidebar:** the pages, then a `divider` hairline and Preferences, which
  shapes the whole Settings window rather than one feature. The bottom
  holds only Star on GitHub and the version, greeting and heart line.
- **Notch preview (stage):** the notch is drawn by its own painter
  (`src/notch/preview.rs`), never copied in egui. It is shown at 1:1 or
  smaller, never enlarged, and moves on the notch's own springs. Only
  the desktop backdrop, frame and tools around it are egui.

## Motion

- Press: scale to 0.97 over 0.08 s.
- Hover and colour changes: 0.12 s.
- No motion on keyboard actions.
