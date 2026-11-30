# `cinch/terminal-ui`

A production-grade, cross-OS, batteries-included terminal UI platform for **Cinch** unifying the **Charm** ecosystem (`lipgloss`, `bubbletea`, `bubbles`, `bubblezone`, `huh`, `glamour`, `harmonica`, `log`, `termenv`, `x/ansi`, `teatest`) and **Ratatui** (`Layout`, `Buffer` cell diffing, `Block`, `Paragraph`, `Tabs`, `Sparkline`, `BarChart`, `Gauge`, `Scrollbar`, Braille `Canvas`, `Modal`, Pixel Graphics) behind one consistent API.

## Cross-OS & Cross-Terminal Support

`cinch/terminal-ui` ships native, zero-runtime-C-wrapper backends selected automatically at compile time (`when os ...` / `when arch ...`):

- **Linux (`x86_64`, `aarch64`)**: `termios` raw mode, direct `ioctl(TIOCGWINSZ)` syscalls, multi-thread-safe synchronous signal delivery (`SIGWINCH`, `SIGTERM`, `SIGINT`, `SIGTSTP`, `SIGCONT`) via `pipe2(O_NONBLOCK|O_CLOEXEC)` self-pipe + async-signal-safe handler + dual-fd `poll`, clean job-control suspend/resume (`SIGSTOP`/`SIGCONT`), foreground TTY `fork`+`execvp`+`waitpid`.
- **macOS / Darwin (`arm64`, `x86_64`)**: `libSystem` `termios` raw mode, Apple arm64 ABI-compliant variadic `@ioctl(TIOCGWINSZ = 0x40087468)`, synchronous `kqueue`/`kevent(EVFILT_SIGNAL)` for `SIGWINCH`/`SIGTERM`/`SIGINT`/`SIGTSTP`/`SIGCONT`, clean job-control suspend/resume, foreground TTY `fork`+`execvp`+`waitpid`.
- **Windows (`x86_64`, `aarch64`)**: Win32 Kernel32 Virtual Terminal / ConPTY (`ENABLE_VIRTUAL_TERMINAL_PROCESSING` & `ENABLE_VIRTUAL_TERMINAL_INPUT`), saved/restored UTF-8 console codepages (`SetConsoleCP`/`SetConsoleOutputCP(65001)`), `GetConsoleScreenBufferInfo`, `WaitForSingleObject`, `ReadFile`/`WriteFile`, `GetEnvironmentVariableA`, injection-safe `CreateProcessA` foreground exec (Microsoft `CommandLineToArgvW` quoting, zero `cmd.exe`).
- **Wasm / Portable (`wasm32-unknown-unknown`, headless)**: Zero external OS/libc symbols — all rendering, UAX #29 grapheme widths, layout, widgets, Markdown, Forms, Pixel Graphics (including PNG/JPEG/GIF/animated GIF), Zones, App Kit, and headless `TestProgram` work identically.

## Quick start

Add `cinch/terminal-ui` as a path dependency in your project's `.cinchpkg`:

```json
{
  "schema": 2,
  "name": "acme/my-tui",
  "version": "0.1.0",
  "modules": [{ "name": "Main", "path": "Main.cinch" }],
  "order": ["Main"],
  "dependencies": [
    { "name": "cinch/terminal-ui", "source": "path", "path": "../packages/terminal-ui" }
  ]
}
```

Then install and run:

```sh
cinch pkg install
cinch run ./Main.cinch
```

### Minimal Bubble Tea + Lipgloss app

```cinch
module Main where
  import TerminalUi

  data Msg where
    Inc :: Msg
    Quit :: Msg

  card :: Style
  card = style-new
    |> style-border border-rounded
    |> style-border-fg (color-hex-or "#CBA6F7")
    |> style-padding-xy 2 1

  main :: Unit ->{IO r, Diverge} Int
  main u = with (io = newIO ()) in
    let app = app-new
          (0 :: Nat, cmd-set-title "Counter")
          (\msg n -> case msg of Inc -> (n + 1, cmd-none); Quit -> (n, cmd-quit))
          (\ev -> case ev of
            EventKey ke ->
              if key-event-to-string ke == "q" then Some Quit
              else if key-event-to-string ke == "+" then Some Inc
              else None
            _ -> None)
          (\n -> view-text (style-render card (string-concat "Count: " (nat-to-string n))))
    in
    let _final = run-program app in
    0
```

## Architecture & Module Map

Import `TerminalUi` for the unified facade, or import any individual submodule directly:

| Layer | Module | Ecosystem Equivalent | Highlights |
| --- | --- | --- | --- |
| Foundation | `TerminalUi.Color` | `termenv` / `lipgloss` | `ColorProfile`, hex `#RGB`/`#RRGGBB`, RGB→256→16 perceptual downsampling, `AdaptiveColor`, `color-sgr-underline` (`58;...`), gradients |
| Foundation | `TerminalUi.Width` | `uniseg` / `wcwidth` | Full UAX #29 extended grapheme cluster stepper (`next-grapheme-span`, `grapheme-take`/`drop`/`sub`/`at`, ZWJ emoji, flags, skin tones, keycaps, VS15/16, Hangul Jamo, CJK) |
| Foundation | `TerminalUi.Border` | `lipgloss` / `ratatui` | 11 border presets (`border-rounded`, `border-normal`, `border-thick`, `border-double`, `border-block`, …) + `BorderSides` |
| Foundation | `TerminalUi.Spring` | `harmonica` | Analytical damped harmonic oscillator (under/critically/overdamped) |
| ANSI & Layout | `TerminalUi.Ansi` | `x/ansi` / `crossterm` | SGR, `UnderlineStyle` (`4:1..5` curly/double/dotted/dashed), cursor/DECSCUSR, alt screen, DEC 2026 sync, mouse/paste/focus/Kitty, OSC 2/8/52 (`osc52-copy`), `tmux`/`screen` DCS passthrough, `bell` |
| ANSI & Layout | `TerminalUi.Layout` | `ratatui::layout` | `Rect`, `Margin`, `Direction`, `Flex`, `Constraint` (`Fixed`, `Min`, `Max`, `Percentage`, `Ratio`, `Fill`), `layout-split` |
| Styling & Grid | `TerminalUi.Style` | `lipgloss` / `ratatui::text` | `Style` box model (including `style-underline-style`, `style-underline-color`, `style-hyperlink`), `style-render`, `style-inherit`, `join-horizontal`/`vertical`, `place`, `Span`/`Line`/`RichText` |
| Styling & Grid | `TerminalUi.Buffer` | `ratatui::buffer` / `ultraviolet` | 3-level radix-16 persistent 2D `Cell`/`Buffer`, grapheme-aware `buf-draw-ansi`, `buf-diff-ansi-caps` (capability-gated DEC 2026 sync, OSC 8 hyperlinks, and curly/colored underlines), `buf-blit`, `buf-to-plain` |
| TTY & Events | `TerminalUi.Event` | `bubbletea` / `crossterm` | Unified `Key`/`Mouse`/`Resize`/`Paste`/`Focus`/`Tick`, `KeyEventKind` (`KeyPress`/`KeyRepeat`/`KeyRelease`), Kitty sub-param & xterm `modifyOtherKeys` (`CSI 27;mod;code~`), stateful streaming `InputParser` (30 ms ESC disambiguation) |
| TTY & Events | `TerminalUi.Terminfo` | `terminfo` / `ncurses` | Pure-Cinch compiled `term(5)` binary parser (legacy 16-bit `0x011A`, extended 32-bit `0x021E`, extended `user_caps`: `Tc`, `RGB`, `setrgbf`, `Ms`, `Smulx`, `Setulc`, `Su`, `Sync`) + Linux/macOS search paths |
| TTY & Events | `TerminalUi.Term` | `crossterm` / `termenv` | Cross-OS backend facade (`Linux`/`Darwin`/`Windows`/`Portable`), `TermCapabilities` (env + compiled `terminfo` + active SSH probing: DA1, DECRQM 2026, Kitty kbd/gfx, OSC 11), `border-for-capabilities`, `tmux`/`screen` passthrough, `TermSignal`, `term-wait-stream`, `term-suspend-self`, foreground exec |
| Hit-Testing | `TerminalUi.Zone` | `bubblezone` | Mouse hit-testing for both Ratatui `Rect` layouts (`zone-register`) and Lipgloss strings (`zone-mark`/`zone-scan`) |
| Graphics | `TerminalUi.Image` | `ratatui-image` / Kitty / Sixel | `PixelImage` RGB24, native PNG/JPEG/GIF + multi-frame `AnimatedImage` (`image-from-gif-all`), smooth 2D `image-scale-bilinear`, Unicode half-blocks (`▀`), chunked SIMD Base64 Kitty Graphics APC, 2,900+ FPS unboxed Floyd–Steinberg dithered RLE Sixel (`image-encode-sixel-dithered`), `image-render-auto-passthrough` |
| Runtime | `TerminalUi.App` | `bubbletea` | Elm Architecture (`App`, `DisplayMode`, `config-hybrid` / `config-clear-on-exit`, atomic inline ↔ framebuffer transitions with mode-scoped mouse tracking & buffered scrollback queue, wrapped-row tracking, `config-auto-capabilities` / `config-from-capabilities`, `CursorSpec` / `view-with-cursor`, `config-kitty-keyboard-events`, `config-probe-capabilities`, `CmdToggleAltScreen`/`CmdPrintLines`/`CmdExec`/`CmdShell`/`CmdReadFile`/`CmdRequest`/`CmdCopyClipboard`/`CmdBell`/`CmdSuspend`, clean `SIGTERM`/`SIGINT`/`SIGTSTP`/`SIGCONT`, `run-program-async` 4-worker STM pool) |
| Testing | `TerminalUi.Test` | `teatest` | Deterministic headless `TestProgram` driver (`test-program-new-with`, keys, typing, clicks, resizes, virtual ticks, `CmdExec`/`CmdShell`/`CmdReadFile`/`CmdRequest` mocking, `test-is-alt-screen`, `test-display-mode`, `test-pending-scroll`, `test-cursor`, `test-clipboard`, `test-bells`, `test-suspends`) |
| Key & Help | `TerminalUi.Key` | `bubbles/key` & `help` | Declarative `KeyBinding`, `key-matches`, short & multi-column `HelpModel` |
| Structured | `TerminalUi.Tree` | `lipgloss/list` & `tree` | Nested bulleted/numbered/Roman/alphabet lists & box-drawing/rounded trees |
| Structured | `TerminalUi.Table` | `lipgloss/table` & `bubbles/table` | Static styled `StaticTable` + interactive scrollable `TableModel` |
| Widgets | `TerminalUi.Spinner` | `bubbles/spinner` | All 12 Charm spinner presets + custom frame sequences |
| Widgets | `TerminalUi.Paginator` | `bubbles/paginator` | Arabic (`1/5`) and Dots (`• ◦ ◦`) paginators with slice bounds |
| Widgets | `TerminalUi.Timer` | `bubbles/stopwatch` & `timer` | Stopwatch & countdown timer with human-readable formatting |
| Widgets | `TerminalUi.Progress` | `bubbles/progress` & `ratatui::Gauge` | Solid, gradient, and Harmonica spring-animated progress + `gauge-draw`/`line-gauge-draw` |
| Widgets | `TerminalUi.Viewport` | `bubbles/viewport` & `Scrollbar` | Scrollable content pane, mouse wheel, percentage, vertical/horizontal scrollbars |
| Widgets | `TerminalUi.TextInput` | `bubbles/textinput` | UAX #29 grapheme-atomic editing, word motion & kill (`Alt+Left/Right/b/f/d/Backspace`), 64-step undo/redo (`Ctrl+Z/Y`), `textinput-cursor-display-col`, password echo, horizontal scroll, suggestions, validation |
| Widgets | `TerminalUi.TextArea` | `bubbles/textarea` | UAX #29 grapheme-atomic multi-line editor, horizontal scroll & visual `textarea-soft-wrap`, word motion, `Shift+Arrow` selection (`textarea-selected-text`), 64-step undo/redo (`Ctrl+Z/Y`), line numbers, `textarea-cursor-display-col` |
| Widgets | `TerminalUi.List` | `bubbles/list` & `ratatui::List` | Paginated selectable list with live `/` fuzzy search & match highlighting |
| Widgets | `TerminalUi.Canvas` | `ratatui::Canvas` | High-resolution Braille (2×4 sub-pixel) lines, rects, circles, line & scatter charts |
| Widgets | `TerminalUi.Widgets` | `ratatui::widgets` | `Block`, `Paragraph`, `Tabs`, `Sparkline`, `BarChart`, `modal-draw` |
| Widgets | `TerminalUi.FilePicker` | `bubbles/filepicker` | Interactive directory browser backed by `Effect.Fs` (or pure entries) |
| High-Level | `TerminalUi.Markdown` | `glamour` | Themed Markdown renderer (H1–H4, inline styles, reference links, multi-language syntax highlighting, nested blockquotes, ordered/bullet/task lists, GFM tables) |
| High-Level | `TerminalUi.Form` | `huh` | Multi-group interactive validated forms (`Input`, `Text`, `Select`, `MultiSelect`, `Confirm`, `Note`), conditional groups (`form-group-when`), dynamic titles, accessible mode, 4 themes |
| High-Level | `TerminalUi.Log` | `charmbracelet/log` | Leveled styled terminal logger (`Text` & `JSON` formats, badges, timestamps, key-value fields) |
| App Kit | `TerminalUi.Kit` | Modern TUI Kit | `FocusRing` (`Tab`/`Shift+Tab`), `PaletteModel` (`Ctrl+K` fuzzy command palette), `ToastManager` (Harmonica-animated corner notifications), `DiffViewModel` (LCS line diff, unified & side-by-side) |
| Facade | `TerminalUi` | All-in-one | Re-exports every public `TerminalUi.*` module cleanly |

## Examples, Benchmarks & Tests (20 Examples + Benchmarks + 30 Test Suites)

### Non-Interactive CLI & Testing Examples
- [`examples/LipglossGallery.cinch`](examples/LipglossGallery.cinch) — Lipgloss styling gallery: truecolor gradients, ANSI256/ANSI16 downsampling, all border presets, style inheritance, `join-horizontal`/`join-vertical`/`place`, and Ratatui `RichText`
- [`examples/StructuredOutput.cinch`](examples/StructuredOutput.cinch) — Lipgloss nested `TreeNode` (rounded & ASCII), `BulletList` (Roman & alphabet enumerators), and zebra-striped `StaticTable`
- [`examples/StructuredLogger.cinch`](examples/StructuredLogger.cinch) — `charmbracelet/log` leveled logger with colored badges, timestamps, component prefixes, bound key-value fields, level filtering, and JSON output
- [`examples/HeadlessTesting.cinch`](examples/HeadlessTesting.cinch) — Charm `teatest` deterministic zero-TTY test harness driving a Bubble Tea app with synthetic typing, resizes, virtual clock ticks, and rendered snapshot assertions

### Interactive Bubble Tea, Bubbles, BubbleZone, Graphics, Async, Glamour, Harmonica & Huh Apps
- [`examples/QuickStart.cinch`](examples/QuickStart.cinch) — minimal Bubble Tea + Lipgloss counter
- [`examples/Showcase.cinch`](examples/Showcase.cinch) — multi-tab kitchen-sink TUI (Dashboard, Catalog, Docs, Form, Modal)
- [`examples/HybridMode.cinch`](examples/HybridMode.cinch) — seamless hybrid scrolling (`ModeInline` + `CmdPrintln`/`CmdPrintLines` + native scrollback selection) ↔ fullscreen 2D diffed `DiffViewModel` framebuffer (`ModeFramebuffer` + mode-scoped mouse tracking + queued scrollback flush on return)
- [`examples/GraphicsAndZones.cinch`](examples/GraphicsAndZones.cinch) — clickable `Zone` buttons (`zone-mark`/`zone-scan`) + procedural `PixelImage` half-block rendering & Kitty/Sixel protocol telemetry
- [`examples/AsyncCommander.cinch`](examples/AsyncCommander.cinch) — non-blocking `run-program-async` 4-worker STM pool (`CmdShell`, `CmdReadFile`) + foreground TTY `CmdExec` handoff
- [`examples/InlineBuildLog.cinch`](examples/InlineBuildLog.cinch) — production inline-mode (`config-inline`) live spinner & progress bar with permanent scrollback logging via `CmdPrintln`
- [`examples/SpinnersAndTimers.cinch`](examples/SpinnersAndTimers.cinch) — live grid of all 12 Charm spinner presets, solid/gradient/Harmonica-eased progress bars, stopwatch, and countdown timer
- [`examples/SpringPhysics.cinch`](examples/SpringPhysics.cinch) — Charm Harmonica physics playground comparing underdamped, critically damped, and overdamped oscillators live at 60 FPS
- [`examples/MarkdownViewer.cinch`](examples/MarkdownViewer.cinch) — interactive Glamour Markdown documentation pager in a scrollable `Viewport` with live theme switching (`Dark`, `Dracula`, `Pink`, `Light`, `ASCII`) and `HelpModel`
- [`examples/WizardForm.cinch`](examples/WizardForm.cinch) — multi-group Charm Huh project wizard exercising all 6 field types (`Note`, `Input` + validator, `Text`, `Select`, `MultiSelect`, `Confirm`), live theme cycling, and summary card
- [`examples/SplitEditor.cinch`](examples/SplitEditor.cinch) — split-pane Markdown note editor combining `TextInput` (title + autocomplete + validation), `TextArea` (line-numbered editor), and live Glamour `Viewport` preview
- [`examples/FuzzyCatalog.cinch`](examples/FuzzyCatalog.cinch) — searchable module explorer with `ListModel` (`/` live fuzzy filter + match highlighting), `PaginatorModel` (Dots/Arabic toggle), and detail inspector
- [`examples/FileExplorer.cinch`](examples/FileExplorer.cinch) — `Effect.Fs`-backed interactive `FilePickerModel` with hidden-file toggle, extension filtering, size formatting, and entry metadata pane

### Interactive Ratatui Canvas & Buffer Dashboard Apps
- [`examples/SystemMonitor.cinch`](examples/SystemMonitor.cinch) — `htop`/`btop`-style live telemetry dashboard built on `ViewCanvas` + constraint `Layout`, `Gauge`/`LineGauge`, `Sparkline`, `BarChart`, `BrailleCanvas`, and process `TableModel`
- [`examples/BrailleArt.cinch`](examples/BrailleArt.cinch) — 4 animated 2×4 Braille sub-pixel vector scenes (multi-series wave plots, geometric mandala, scatter plot, radar sweep)
- [`examples/InteractiveTable.cinch`](examples/InteractiveTable.cinch) — cluster deployments `TableModel` with status filter `TabsModel` and `modal-draw` detail inspector overlay

### Benchmarks & Test Suite
- [`bench/Main.cinch`](bench/Main.cinch) — monotonic-clock throughput benchmarks for 200×60 sparse diffing, 200×60 full redraw, ANSI+UTF-8 blitting, streaming `InputParser`, bilinear scaling + half-blocks, and Floyd–Steinberg dithered Sixel
- [`tests/Main.cinch`](tests/Main.cinch) — `Effect.Test` suite exercising Prelude `(|>)` and all 38 modules (30 suites, 251 assertions)
