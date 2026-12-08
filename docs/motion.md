# Motion

How Claude Halo moves. Every animated piece of the island and the launcher bar goes through `ui/motion.js` (`window.HaloMotion`) or the island's spring, so the same interaction always feels the same.

## Principles

- **Every change of state moves**: opening, closing, items appearing, a list being filtered, a choice being confirmed, an error.
- **Short and soft**: 120 to 240 ms, ease-out curves or springs, never linear.
- **Only `transform` and `opacity`**: no layout properties, so transitions stay at the display's frame rate without extra CPU at rest.
- **Interruptible**: a new action starts from the current state; nothing jumps.
- **Frame-rate independent**: the island's springs step in fixed 2 ms increments; Web Animations run on the compositor clock.
- **Hover never moves anything**: hover changes colour only.
- **Reduced motion**: when the OS asks for less motion, movement is replaced by a short fade, and continuous animations (spinners) stop.

## Tokens

| Token | Value | Use |
|---|---|---|
| `quick` | 120 ms | Selection glide, exits, pressed state, colour changes |
| `base` | 180 ms | Overlays appearing, content swaps, staggered rows, check mark |
| `slow` | 240 ms | Window opening, confirmation bounce, counters |
| `ease` | `cubic-bezier(0.2, 0.8, 0.2, 1)` | Everything that enters |
| `exit` | `cubic-bezier(0.4, 0, 1, 1)` | Everything that leaves |
| `spring` | `cubic-bezier(0.34, 1.36, 0.64, 1)` | Small overshoot: confirmation, contraction |
| `stagger` | 14 ms per item, 10 items max | Lists that arrive in cascade |

The island's shape morph uses a physical spring (response 0.46 s growing, 0.36 s shrinking; damping 0.72 to 0.94), with a cross-fade of the content clipped to the shape.

## Cases

| Interaction | Motion |
|---|---|
| Island morph (compact, expanded, question, permission) | Spring on width, height and radius; content cross-fades inside the clip |
| Validating a choice (Allow, Always, an option, Answer), in the island or in a task's permission card in the bar | The chosen button bounces (`spring`, 0.97 → 1), a check mark draws itself, the other choices fade to 35 % in cascade, then the island springs to its next state |
| Refusal or error | Horizontal shake (320 ms, decreasing), sober alert colour, message slides in |
| Bar opening | Fade and scale from 0.97 with a 8 px drop (`slow`, `ease`) |
| Bar closing | Fade and scale to 0.98 (`quick`, `exit`), then the window hides and focus returns |
| Selection moving in a list | The highlight glides from one row to the next (`quick`) |
| Results changing while typing | Rows arrive in cascade (`stagger`) |
| Overlay (actions, model picker, promotion) | Fade and 4 px rise with a slight scale (`base`) |
| Switching between the list and an answer | Content fades and rises 4 px (`base`) |
| Streaming answer | Text appears as it arrives, with a steady cursor |
| Sessions reordering in the expanded island | Each row slides from its old place to its new one (FLIP, `base`); a new row fades in |
| Numbers and gauges | Usage percentages roll to their new value and their bars grow from the old length (`slow`) |
| Copy, success | Small toast slides up, fades after 1.6 s |
| Spinners | Phase locked to a shared clock, so recreated spinners never jump |

## Sounds

Off by default (Settings, Interface sounds). When on, `HaloMotion.sound` plays a very short synthesized tone: two rising notes when a choice is confirmed, two falling notes with a shake. No audio file, nothing at rest.

## Checks

- `tools/capture.mjs . <dir> phase`: no spinner phase jump across 10 s of updates.
- `tools/check-clip.mjs`: no pixel outside the shape during every morph.
- `tools/check-edge.mjs`: no light rim while interacting.
- `tools/capture.mjs . <dir> bar-video`: records the bar interactions for review.