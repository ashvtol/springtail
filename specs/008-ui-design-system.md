# 008 · UI design system: Little Snitch-like layout, native macOS feel

Status: Approved (10 Dec 2026) · Cross-cutting (set up in S0, used from S2 on) · Size about 1 week to set up, then ongoing

_Scope change (10 Dec 2026): the parts that need the firewall (S4) or the Rules window (S5) moved to [008b-ui-firewall-behaviours](008b-ui-firewall-behaviours.md): confirmation sheets (R-UI-10), alert keyboard answers (R-UI-12), system notifications (R-UI-13) and the rule items in table context menus (R-UI-17). Everything left here applies to the windows that exist now: the monitor, the history and map panels, and the Control Center._

## Context
Ashish's direction (10 Dec 2026): **"make the UI comparable to Little Snitch, with default macOS design principles where needed."**

So Springtail matches Little Snitch 7's **structure and workflows** (the same surfaces, the same three-pane layouts, alerts that work the same way), and follows **Apple's Human Interface Guidelines (HIG)** for everything else, so it feels like a native Mac app even though GPUI draws its own UI.

What "comparable" means here: the same information architecture and interactions. It doesn't mean copying Little Snitch's artwork, icons, app name or exact pixels. Springtail keeps its own icon, colours and name (see constitution rule 6).

## 1. Screen map (Little Snitch 7 → Springtail)

| Little Snitch 7 surface | Springtail surface | Layout (macOS pattern) |
|---|---|---|
| Connection alert | **Alert panel** | Floating utility panel (NSPanel-style), top of the screen, stays above other windows, doesn't steal focus from typing. Header: app icon + name + signing badge. Body: "wants to connect to `host` on port N (proto)", country flag. Controls: scope + lifetime pop-up buttons, **Deny** (left) / **Allow** (right, default button). Footer: "3 more waiting" pager. "Explain" link (S7, optional). |
| Network Monitor | **Monitor window** | Three-pane `NavigationSplitView` style: **source-list sidebar** (All, Apps, Domains, Countries, Favourites) · **content** (map on top, hierarchical connection list below, split adjustable) · **inspector** on the right (toggle ⌥⌘I). Unified toolbar with traffic chart strip, search field (tokens), time-range pop-up, inspector toggle. |
| Connection Log (LS7) | **Log** tab in the Monitor window | Segmented control in the toolbar: Connections / Log. Table with columns, newest at top, live. |
| Rules & Settings window | **Rules window** | Three-pane: sidebar sections **Profiles**, **Rule Groups**, **Subscriptions**, **Blocklists** (each with on/off switches in rows) · rules table · rule inspector. ＋/－ buttons at the bottom of the sidebar and table, as in Finder/Mail. |
| Control Center (menu bar) | **Menu bar popover** | Menu bar extra opening a popover with a widget grid: traffic graph, recently denied (with "Allow for 15 min"), top apps, DNS lookups, mode + profile pickers. "Detach" turns it into a floating window. |
| Preferences | **Settings window** | Standard macOS Settings window (⌘,) with toolbar tabs: General · Alerts · Monitor · DNS · Blocklists · Advanced. Fixed width, height adapts per tab. |

## 2. Requirements

**Native look**
- **R-UI-01** All text SHALL use the macOS system font (SF Pro via the system UI font) at HIG sizes: body 13 pt, secondary 11 pt, table rows 13 pt, window titles 13 pt semibold, large titles only in empty states.
- **R-UI-02** Colours SHALL come from a semantic palette that mirrors macOS system colours (label, secondary label, separator, control accent, window background, selected content), read from the OS at launch and on change, so **the user's accent colour and light/dark mode** are followed.
- **R-UI-03** Windows SHALL use standard macOS title bars with traffic-light buttons and a unified toolbar; sidebars SHALL use the translucent sidebar material (GPUI `WindowBackgroundAppearance::Blurred` or a native vibrancy view behind the sidebar).
- **R-UI-04** WHEN the user turns on Reduce Transparency, the app SHALL use solid backgrounds; WHEN Reduce Motion is on, it SHALL skip animations (map arcs, panel slides).
- **R-UI-05** Icons SHALL be SF Symbols rendered by macOS (`NSImage(systemSymbolName:)` turned into GPUI images) for standard actions (allow = `checkmark.circle`, deny = `xmark.octagon`, rule = `list.bullet.rectangle`, etc.); app icons SHALL come from the app bundle (`NSWorkspace.icon(forFile:)`).
- **R-UI-06** On macOS 26 and later, toolbars, sidebars and the popover SHALL use the Liquid Glass look where GPUI and the system allow it; on macOS 15 they SHALL use the classic vibrancy look. (Investigate in S0-T8; if GPUI can't host native glass, fall back to blur + highlights and record that here.)

**Native behaviour**
- **R-UI-07** The app SHALL have a full standard menu bar (Springtail, File, Edit, View, Window, Help) with standard shortcuts: ⌘, settings, ⌘F search, ⌘N new rule, ⌫ delete, ⌘Z/⇧⌘Z undo/redo, ⌘W close, ⌘1/⌘2 switch Monitor/Rules, ⌥⌘I inspector, ⌥⌘S sidebar.
- **R-UI-08** Tables SHALL support click-to-sort column headers, multiple selection (⌘/⇧-click), right-click context menus (Copy, Reveal in Finder; the rule items are R-UI-17 in 008b) and type-to-select.
- **R-UI-09** Every action SHALL be reachable with the keyboard; focus rings SHALL be visible; Tab moves between panes.
- **R-UI-11** Window size and position, sidebar selection, sort order, and which panels are shown (inspector, history, map) SHALL be restored on relaunch; so SHALL split positions and column widths wherever the user can change them.
- **R-UI-14** Empty states SHALL explain what's missing and offer the next step (e.g. "No rules yet. Connections you allow or deny will create rules here.").

**Accessibility**
- **R-UI-15** Every control SHALL have an accessibility label readable by VoiceOver. (Risk: GPUI's macOS accessibility support is limited. S0-T9 checks what works; if needed, add an accessibility bridge or limit the claim to keyboard access and contrast.)
- **R-UI-16** Text and icon contrast SHALL meet WCAG AA (4.5:1 body text) in light and dark modes, and the UI SHALL respect Increase Contrast.

## 3. Design tokens (`springtail-ui/src/theme/`)
- `Spacing`: 4 / 8 / 12 / 16 / 20 pt (HIG standard margins 20 pt in windows, 8 pt between related controls).
- `Radius`: controls 6 pt, panels 10 pt, popover 12 pt (larger on macOS 26 to match glass shapes).
- `RowHeight`: table 24 pt (default), 28 pt (large), sidebar 28 pt.
- `Palette`: semantic names only (`label`, `secondaryLabel`, `accent`, `separator`, `allow` = system green, `deny` = system red, `ask` = system orange). No hard-coded hex in views.
- `Typography`: `body`, `callout`, `caption`, `headline`, `title`, mapped to system sizes.
- Sniffnet's custom-theme feature is dropped from v1; the app follows the system theme.

## 4. Design process
1. For each screen, sketch the layout (in the spec or a Figma/Excalidraw file) next to the matching Little Snitch 7 screen and the HIG pattern it uses, before code.
2. Build with tokens only.
3. Review each UI PR against the **HIG checklist** below and attach light + dark screenshots.

**HIG checklist (per UI PR)**
- [ ] Uses system font, semantic colours, tokens only
- [ ] Light, dark, Increase Contrast, Reduce Transparency checked
- [ ] Keyboard: all actions reachable, shortcuts listed in menus
- [ ] Context menus and sorting work in tables
- [ ] Destructive actions confirm with a sheet
- [ ] Empty, loading and error states designed
- [ ] VoiceOver labels on new controls
- [ ] Sizes restored on relaunch

## 5. Test plan
| Req | Test |
|---|---|
| R-UI-01, 02 | `r_ui_02_palette_follows_system` with a fake `SystemAppearance` (accent + dark/light); `r_ui_01_views_use_typography_tokens` (lint test that scans `views/` for raw font sizes or hex colours) |
| R-UI-03, 05, 06 | Manual HIG checklist + screenshots; `r_ui_05_symbol_loader_caches` unit test |
| R-UI-04 | `r_ui_04_reduce_motion_disables_animation`, `r_ui_04_reduce_transparency_solid` with fake accessibility settings |
| R-UI-07 | `#[gpui::test] r_ui_07_shortcuts_dispatch_actions` (simulated keystrokes) |
| R-UI-08 | `r_ui_08_sort_and_multiselect` (view model) + gpui context-menu test |
| R-UI-09 | `r_ui_09_tab_cycles_panes` gpui test |
| R-UI-11 | `r_ui_11_layout_state_roundtrip` (serde of saved layout) |
| R-UI-14 | `insta` snapshot of empty-state strings `r_ui_14_empty_states` |
| R-UI-15 | Manual VoiceOver pass per milestone; `r_ui_15_controls_have_labels` once the GPUI a11y API is confirmed |
| R-UI-16 | `r_ui_16_palette_contrast_aa` computes contrast ratios of token pairs |

## 6. Tasks
- S0-T8 Spike: GPUI blur/vibrancy and Liquid Glass options on macOS 15 and 26 (R-UI-03, 06); write findings here
- S0-T9 Spike: GPUI accessibility on macOS (R-UI-15); write findings here
- S0-T10 Theme tokens + `SystemAppearance` reader (R-UI-01, 02, 04, 16)
- S0-T11 SF Symbols + app icon loader (R-UI-05)
- S0-T12 App menu bar + shortcut map (R-UI-07)
- S2-T8 Table behaviours: sort, multi-select, context menus, type-to-select (R-UI-08, 09)
- S2-T9 Layout persistence (R-UI-11)
- S5-T11 Empty states (R-UI-14); confirmation sheets moved to 008b

## 7. Spike findings (S0-T8, S0-T9, 10 Dec 2026)

Checked against the pinned GPUI (`gpui-pre` 0.3.16, snapshot of zed@344bcda) on macOS 26.

**Glass and vibrancy (S0-T8, R-UI-03, R-UI-06)**
- `WindowBackgroundAppearance::Blurred` puts an `NSVisualEffectView` (material `UnderWindowBackground`, blending `BehindWindow`) behind the whole GPUI layer. That gives the classic macOS 15 vibrancy for a whole window, which is what the popover and sidebar-only windows need.
- GPUI has no built-in Liquid Glass. But it can now composite a real AppKit view inside a GPUI window (`gpui::NativeView`, see GPUI's `native_view` example). So on macOS 26 we can host an `NSGlassEffectView` behind the sidebar and toolbar regions, and draw GPUI content over it.
- Plan: macOS 15 → `Blurred` window background, with the sidebar painted at `sidebar_background` and partial alpha. macOS 26 → `NativeView` hosting `NSGlassEffectView` for sidebar/toolbar/popover. With Reduce Transparency, both paths draw the opaque token colours (`Theme::translucent_materials`, tested by `r_ui_04_reduce_transparency_solid`).
- Not done in S0: the `NativeView` glass host itself. It is tracked as part of S2-T2 (window layout), where the sidebar exists.
- Built (10 Dec 2026, `material.rs`): the monitor's sidebar hosts an `NSVisualEffectView` (material `Sidebar`, blending `BehindWindow`) through `NativeView`. Where `NSGlassEffectView` exists (macOS 26+) an inset, rounded glass panel sits on top of it. Reduce Transparency paints `sidebar_background` instead. The window itself stays opaque: `NativeView` shows through only where its element is painted. The toolbar strip has the `Titlebar` material. On macOS 26 its toggle buttons sit in a glass capsule; on macOS 15 they have none. The Control Center (popover or detached) has the `Popover` material, with full-size glass over it on macOS 26, and its widget cards let some of the material through. `material::backdrop_for` lists each surface's choice. One catch: glass hosted directly as a `NativeView` root was composited over the GPUI content painted on it, so glass is always wrapped in a plain `NSView`.

**Accessibility (S0-T9, R-UI-15)**
- GPUI now integrates AccessKit. Any element with an `id` and a `role` (`div().id(..).role(Role::Button)`) is exposed to VoiceOver, and stable IDs keep VoiceOver from re-announcing unchanged nodes. `text!` derives IDs from the source location, so list rows must set `with_id(row_id)`.
- So R-UI-15 stays as written (no fallback needed). Rule for views: every interactive element gets an `id` and a `role`; list rows use their stable row ID. `r_ui_15_controls_have_labels` will check this from S2 on.
- Still to confirm by hand with VoiceOver (manual pass per milestone): table navigation and the custom-drawn status item popover.

**Other S0 notes**
- The pinned GPUI is the `gpui-pre` crates (`gpui-pre`, `gpui-pre-platform` with `runtime_shaders`), because `gpui-component` 0.13 depends on exactly that version. `runtime_shaders` means building needs only the Command Line Tools, not full Xcode.
- GPUI has no menu bar status item API, so `MacStatusItem` uses `NSStatusItem` through `objc2` (SF Symbol `network.badge.shield.half.filled`, template image).
