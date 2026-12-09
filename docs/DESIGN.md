# Design

Colors and fonts follow the HumbleBee AI website (humblebee.ai CSS, read Dec 2026). Dark theme only. Layout, spacing, hierarchy and accessibility follow the `apple-design` skill (Apple HIG, cross-platform notes for desktop and web).

| Token | Value | Use |
|---|---|---|
| bg | `#111111` | page / window background |
| bg-deep | `#0c0c0c` | sidebar, header |
| card | `#171717` | cards, panels |
| card-hover | `#1d1d1d` | hovered card |
| fg | `#f1f1f1` | main text |
| muted | `#a1a1a1` | secondary text |
| border | `#ffffff21` | borders |
| border-strong | `#ffffff33` | focused borders |
| primary | `#ffb902` | honey yellow: main buttons, running timer, links |
| primary-hover | `#ffc633` | hovered primary |
| primary-fg | `#111111` | text on primary |
| yellow-600 | `#cd8900` | pressed primary, chart accent |

- Fonts: Manrope for text, IBM Plex Mono for numbers and the timer (both OFL, bundle them; no CDN on the tailnet).
- Radius: 4px small, 6px inputs, 8px buttons, 12px cards.
- Web components: shadcn preset `b6XtzPPlzN` (Mira, Base UI, Phosphor icons) with its colors and fonts replaced by the tokens above (Q136).
- Dashboard: CSS variables with these names in one stylesheet. Desktop (egui): one `theme.rs` that sets `egui::Visuals` from the same values.
