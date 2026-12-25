# rtlwrap

Readable Arabic, Persian, Urdu and Hebrew in terminal apps such as Claude Code, OpenCode and Codex.

[العربية](README.ar.md)

Many terminals draw right-to-left text backwards, with the letters apart. `rtlwrap` sits between the app and your terminal and fixes the text on its way to the screen:

- words in the right order, also when mixed with English, file names and numbers
- Arabic letters joined, with لا as one shape
- lines aligned to the right, bullets included
- the cursor where the next letter goes, also in the input box

Everything else passes through untouched. With no right-to-left text on screen, the output is byte for byte what the app sent.

## Install

You need [Rust](https://rustup.rs) for now.

```sh
cargo install --git https://github.com/MarwanBz/rtlwrap
rtlwrap install
```

Open a new tab and run `claude`, `opencode`, `codex` or `gemini` as usual.

To wrap other programs too:

```sh
rtlwrap install aider
```

`rtlwrap install` puts copies of itself, named after each program, in `~/.rtlwrap/bin`, and adds that folder to your PATH in your shell's startup file. `rtlwrap uninstall` removes both.

To try it without installing anything:

```sh
rtlwrap claude
```

## Where it works

| Terminal | |
| --- | --- |
| Ghostty 1.4 on macOS | Tested, also inside herdr |
| Kitty, Alacritty, WezTerm on macOS | Should work, not tested yet |
| VS Code, Terminal.app, iTerm2 | Turns itself off, because they or the app may already reorder the text |
| Linux, Windows | Not supported yet |

Tested with Claude Code, OpenCode and Codex. Reports about other setups are welcome.

## Known limits

- Text you select with the terminal itself is copied in screen order, which is reversed.
- A wrapped line of an Arabic paragraph that holds only English stays on the left.
- Clickable links and strikethrough are lost on right-to-left lines.
- Some letters used in Pashto, Kurdish and Sindhi are not joined.
- While an app asks you to approve a command, remember that a line with right-to-left text is shown reordered. Hidden direction characters are ignored, so they cannot disguise it.
- If your terminal reorders the text itself, it will be flipped twice. Turn one of the two off.

## Options

| Variable | |
| --- | --- |
| `RTLWRAP_ALIGN=left` | Keep right-to-left lines on the left |

To skip `rtlwrap` once, run the program by its full path.

## How it works

The app runs in a pseudo-terminal. Its output goes straight to your terminal, while a shadow copy of the screen keeps track of what is where. After each frame, `rtlwrap` finds the rows with right-to-left text, applies the [Unicode Bidirectional Algorithm](https://www.unicode.org/reports/tr9/), picks the joined letter shapes and repaints only those parts.

One deliberate difference from the standard: dates, phone numbers and signs such as `2026-12-15` and `50%` keep the order they were written in.

## Related work

- [rtl-terminal](https://github.com/MohammedSaud404/rtl-terminal), a Claude Code plugin for Windows Terminal and VS Code
- [agent-rtl](https://github.com/mehbylabs/agent-rtl), a similar idea for several agents, written for Node
- [Ghostty #1442](https://github.com/ghostty-org/ghostty/issues/1442), where native support is being planned

## License

[MIT](LICENSE)
