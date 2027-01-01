# term-rtl

**Arabic is broken in Claude Code on Ghostty. This fixes it on your Mac.**

[العربية](README.ar.md)

**Before**

![Claude Code in Ghostty, with Arabic text backwards and broken apart](docs/before.png)

**With term-rtl**

![The same reply, joined, in order and aligned to the right](docs/after.png)

## Install

Paste this in your terminal:

```sh
curl -fsSL https://raw.githubusercontent.com/MarwanBz/term-rtl/main/install.sh | sh
```

Open a new tab and run `claude` as usual. That's it.

It also fixes Persian, Urdu and Hebrew, and works with OpenCode and Codex. You need a Mac with Apple silicon.

## Remove

```sh
term-rtl uninstall
```

## Where it works

| Terminal | |
| --- | --- |
| Ghostty | Tested |
| Kitty, Alacritty, WezTerm | Should work, not tested yet |
| VS Code, Terminal.app, iTerm2 | Turns itself off, because the text may already be reordered there |

Something looks wrong? [Open an issue](https://github.com/MarwanBz/term-rtl/issues) with a screenshot and the name of your terminal.

---

## Known limits

- Text you select with the terminal itself is copied in screen order, which is reversed.
- A wrapped line of an Arabic paragraph that holds only English stays on the left.
- Clickable links and strikethrough are lost on right-to-left lines.
- Some letters used in Pashto, Kurdish and Sindhi are not joined.
- While an app asks you to approve a command, remember that a line with right-to-left text is shown reordered. Hidden direction characters are ignored, so they cannot disguise it.
- If your terminal reorders the text itself, it will be flipped twice. Turn one of the two off.

## Options

Keep the text on the left: `export TERM_RTL_ALIGN=left`

Wrap another program: `term-rtl install aider`

The installer puts copies of `term-rtl`, named after each program, in `~/.term-rtl/bin`, and adds that folder to your PATH. It makes no network connections once installed and stores nothing you type.

## How it works

The app runs in a pseudo-terminal. Its output goes straight to your terminal, while a shadow copy of the screen keeps track of what is where. After each frame, `term-rtl` finds the rows with right-to-left text, applies the [Unicode Bidirectional Algorithm](https://www.unicode.org/reports/tr9/), picks the joined letter shapes and repaints only those parts.

One deliberate difference from the standard: dates, phone numbers and signs such as `2026-12-15` and `50%` keep the order they were written in.

## Related work

- [rtl-terminal](https://github.com/MohammedSaud404/rtl-terminal), a Claude Code plugin for Windows Terminal and VS Code
- [agent-rtl](https://github.com/mehbylabs/agent-rtl), a similar idea for several agents, written for Node
- [Ghostty #1442](https://github.com/ghostty-org/ghostty/issues/1442), where native support is being planned

## Build it yourself

With [Rust](https://rustup.rs): `cargo install --git https://github.com/MarwanBz/term-rtl && term-rtl install`

## License

[MIT](LICENSE)
