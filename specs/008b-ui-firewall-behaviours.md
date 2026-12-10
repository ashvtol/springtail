# 008b · UI behaviours that need the firewall or the Rules window

Status: Draft · Split from [008-ui-design-system](008-ui-design-system.md) on 10 Dec 2026 · Depends on S4 (alerts, verdicts) and S5 (Rules window) · Size about 1 week

These requirements act on rules, alerts or deny verdicts, which only exist once the filter extension (S4) and the Rules window (S5) are built. They keep their original IDs; R-UI-17 is the rule part of R-UI-08's context menus.

## Requirements
- **R-UI-10** Destructive actions (delete rules, remove profile) SHALL ask for confirmation with a sheet attached to the window, with the destructive button styled red and not default.
- **R-UI-12** Alerts SHALL support keyboard answers: Return = Allow (default), ⌘D or Esc = Deny, ⌘→/⌘← = next/previous waiting alert.
- **R-UI-13** System notifications (deny summaries, blocklist update failures) SHALL use the macOS notification centre (`UNUserNotificationCenter`) and respect Focus modes.
- **R-UI-17** Table context menus SHALL also offer Allow, Deny, Create Rule… and Show in Rules.

## Test plan
| Req | Test |
|---|---|
| R-UI-10 | `r_ui_10_delete_requires_confirmation` |
| R-UI-12 | `r_ui_12_alert_keyboard_answers` (simulated keystrokes) |
| R-UI-13 | `r_ui_13_notifier_trait_called` with fake `Notifier` |
| R-UI-17 | `r_ui_17_context_menu_rule_items` |

## Tasks
S4-T12 alert panel keyboard answers (R-UI-12) · S5-T11 confirmation sheets (R-UI-10) · S6-T9 system notifications (R-UI-13) · rule items in context menus (R-UI-17).
