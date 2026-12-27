# Glove UI guide

*Em português: [GUIA.md](GUIA.md)*

Glove UI is the library Glove apps are made with: Wayland windows, controls in the Mac OS X
Tiger look (gel, pinstripes, brushed metal) drawn in code, menus in Glove's global menu bar,
Open/Save sheets, printing, drag and drop, and translations.

## Getting started

The quickest way is to copy the [`modelo/`](../modelo) folder (the app template) and rename it:

```sh
cp -r modelo ~/my-app && cd ~/my-app
cargo run --release
```

Or add the dependency to your own project:

```toml
[dependencies]
glove-ui = { git = "https://github.com/fabioaacarneiro/glove-ui", tag = "v0.2.14" }
```

You need Rust 1.85 or newer and the `xkbcommon` development files (`libxkbcommon-dev` on
Debian/Ubuntu). Apps run on Glove and on other Wayland desktops.

## How it works

The interface is **immediate mode**: the app keeps its state and, every frame, the `ui`
function describes the whole window from it. There are no button objects to create or delete: a
button is a call that draws and returns whether it was clicked.

```rust
use glove_ui::{run, tr, App, Ui, WindowOptions};

struct Hello { clicks: u32 }

impl App for Hello {
    fn ui(&mut self, ui: &mut Ui) {
        ui.heading("Hello, Glove!");
        if ui.button("Click here") {
            self.clicks += 1;
        }
        ui.label(&format!("You clicked {} times.", self.clicks));
    }
}

fn main() {
    let opts = WindowOptions { title: "Hello".into(), app_id: "org.example.Hello".into(), size: (320, 150), fixed: true, min_size: None };
    run(opts, Hello { clicks: 0 }).unwrap();
}
```

A frame is drawn only when something happens (a click, a key, a settings change): idle apps use
no CPU. To animate or refresh by itself (a clock), return an interval from `App::tick`.

## The `App` trait

| Method | What for |
|---|---|
| `ui(&mut self, ui)` | **Required.** Draws the window. |
| `menus(&self) -> Vec<Menu>` | The app's menus in Glove's menu bar. |
| `tick(&self) -> Option<Duration>` | Redraw at this rate even without events. |
| `on_tick(&mut self)` | Called on every `tick`. |
| `close_requested(&mut self) -> bool` | Return `false` to ask before closing (e.g. to save). |
| `config_changed(&mut self)` | The user changed the theme or another Glove preference. |

To close the window from code: `ui.close = true`.

## Layout

- Controls flow **top to bottom**; `ui.space(px)` adds room.
- `ui.horizontal(|ui| { … })` puts them side by side.
- `ui.form_row("Name:", label_width, |ui| { … })`: a right-aligned label with the control next
  to it, like the Preferences panes.
- `ui.area(Rect::new(x, y, w, h), |ui| { … })`: an exact position.
- `ui.available_width()`: the width that's left.
- `ui.tab_box(&mut tab, &["One", "Two"], height, |ui| { … })` and `ui.tabs(…)`: tabs.

## Controls

| Call | What it does |
|---|---|
| `label`, `heading`, `small`, `paragraph` | Text (normal, title, small, wrapped) |
| `button(t) -> bool`, `default_button(t)` | Buttons; the default one pulses blue and answers Enter |
| `checkbox(&mut bool, t)`, `radio_group(&mut usize, &[t])` | Check box and radio buttons |
| `popup(&mut usize, &[String], width)` | Pop-up menu (the list opens in its own surface: it can go past the window edges and scrolls when taller than the screen; `GLOVE_POPUP_IN_WINDOW=1` draws it inside the window) |
| `slider(&mut f32, min, max, width)` | Slider |
| `text_field(&mut String, width)`, `search_field(…)`, `text_area(&mut TextBuffer, r)` | Text fields |
| `list(&mut Option<usize>, &[String], w, h)`, `table(…)` | List and multi-column table |
| `segmented_text(&[t], Some(i))` | Segmented control |
| `progress(Some(0.5), width)`, `spinner(size)` | Progress |
| `icon(…)`, `icon_tile(…)` | Glove-style icons (`glove_ui::paint::icons::Icon`) |
| `alert(kind, title, text, &[buttons]) -> Option<usize>` | Sheet alert; the last button is the default and "Cancel" answers Esc |
| `tab_strip(r, &titles, active) -> Option<TabAction>` | Tab strip with × and +; returns `Select`, `Close` or `New` (height `TAB_STRIP_H`) |

## Classic or modern look

The same app has two looks: the classic one (gel, pinstripes, metal) and the modern one
(flat, rounded, light or dark). By default it follows what the user chose in Preferences ›
Appearance. To fix one, call `set_visual` before `run`:

```rust
glove_ui::set_visual(glove_ui::Visual::Modern); // or Visual::Classic, Visual::System
```

Nothing else changes in the code: the widgets (buttons, tables, scroll bars, text fields,
menus, sidebars) draw themselves in the chosen look. In custom drawing, ask
`ui.theme.modern` / `ui.theme.dark` (or `glove_paint::theme::modern()`), and use
`icons::draw_sidebar` for sidebar icons (outline icons in the modern look).

## Several windows and descriptors

- `ui.open_window(id, options)` opens another window of the same app; `ui.window_id()` says which
  one is being drawn and `App::window_closed(id)` tells when one closes.
- `ui.redraw_all_windows()` redraws the other windows after this frame (e.g. a preview that follows
  the main window's selection).
- `App::watch_fd` watches a descriptor from the start; `ui.watch_fd(fd)` adds more later (e.g. the
  shell of a new tab). When one has data, the kit calls `App::fd_ready_on(fd)`.

## Menus in Glove's menu bar

```rust
fn menus(&self) -> Vec<Menu> {
    vec![Menu::new("File", vec![
        MenuItem::new("new", "New", "Ctrl+N"),
        MenuItem::Separator,
        MenuItem::new("delete", "Delete", "Delete").enabled(self.something_selected),
    ])]
}

fn ui(&mut self, ui: &mut Ui) {
    for action in ui.menu_actions().to_vec() {
        match action.as_str() { "new" => { /* … */ } _ => {} }
    }
    // …
}
```

An item's shortcut does the same as choosing it. Menus show up when the app is opened by Glove
(the Dock, Quick Search, the Terminal…), which connects the app to the bar; outside Glove the
shortcuts still work.

## Alerts

`ui.alert(kind, title, text, &buttons)` returns the chosen button (the last one is the default, the
blue one). In Glove, the alert opens in its **own window** attached to the app's window (never
inside it), and the app's window stays still until the answer; the app's code is the same. Outside
Glove (or with `GLOVE_ALERT_SHEET=1`), it is a sheet inside the window.

## Floating context menus

On a right click, ask Glove for the menu: it draws it above everything (not clipped to the
window), submenus open beside their item, and the choice arrives in `menu_actions()`, like the
menu bar's. Outside Glove, `context_menu` returns false and the app draws the menu in its window.

```rust
if ui.right_clicked(area) {
    let items = vec![MenuItem::new("copy", tr!("Copiar"), ""), MenuItem::Separator,
        MenuItem::submenu(tr!("Rótulo"), vec![MenuItem::new("red", tr!("Vermelho"), "").swatch((252, 86, 76))])];
    ui.context_menu(ui.pointer(), &items);
}
```

## Open, save, print

`FileBrowser` shows Glove's Open/Save sheet (`ui.file_sheet(&mut fb)` returns the choice).
Printing (CUPS, Save PDF, Preview) is in the `print` module.

## Translations

Write texts in your source language inside `tr!` (`tr!("Open")`, `tr!("{} items", n)`) and put
translations in `locales/<language>.po`, in gettext format:

```po
msgid "Abrir"
msgstr "Open"
```

Point the `GLOVE_LOCALES` variable at that folder at build time (the template already does it
in `.cargo/config.toml`). The language follows the system `LANG`; `GLOVE_LANG=en` forces one.
Glove UI's own texts (Open, Save, Cancel…) come translated.

Glove's apps are written in Portuguese and ship `en.po`; an app written in English can ship a
`pt.po` the same way.

## Screens in XML (Glove Forms)

A screen can come from a `.gform` file instead of being written in Rust. Code talks to it by ids,
the immediate-mode way. The tags and attributes are in Portuguese, like the rest of Glove:

```xml
<tela titulo="Sign up">
  <grade colunas="2" largura-rotulo="90">
    <rotulo texto="Name:"/> <campo id="nome" largura="240"/>
    <rotulo texto="Plan:"/> <menu id="plano" itens="Free|Pro"/>
  </grade>
  <caixa id="avisos" texto="Get notices" marcado="sim"/>
  <botao id="salvar" texto="Save" padrao="sim"/>
</tela>
```

```rust
let mut form = glove_ui::form::Form::load("signup.gform")?; // once
// every frame, in the App's `ui`:
form.show(ui);
if form.clicked("salvar") {
    save(form.text("nome"), form.selected("plano"), form.checked("avisos"));
}
form.set("plano", "ativo", "nao");
```

- **Containers:** `coluna` (column), `linha` (row), `grade` (grid: `colunas`, `largura-rotulo`),
  `painel` (panel: `titulo`), `rolagem` (scroll: `altura`) and `abas` with `aba` (tabs: `titulo`).
- **Components:** `rotulo` (label), `titulo` (heading), `pequeno` (small), `paragrafo`, `botao`
  (button; `padrao` = default), `campo` (text field), `senha` (password), `busca` (search),
  `texto` (text area), `caixa` (checkbox; `marcado`), `opcoes` (radio) and `menu` (popup) with
  `itens="a|b"` and `selecionado`, `deslizante` (slider: `min`, `max`, `valor`), `lista`,
  `progresso`, `separador` and `espaco` (space).
- **On all:** `id`, `visivel` (visible), `ativo` (enabled), `dica` (tooltip), `largura` (width, in
  points or `*` to fill) and `altura` (height).
- **Colors:** `cor="tema.acento"` (or `tema.texto`, `tema.texto-apagado`, `#rrggbb`). Without
  style, everything follows the user's theme.
- **Errors:** an unknown tag or attribute gives a `FormError` with the line and column.
- **Try it:** `cargo run --release -p glove-ui --example gforms -- crates/ui/examples/forms/cadastro.gform`.

## Custom drawing

`ui.c` is the window canvas (`glove_ui::paint`): rounded rectangles, gradients, gel, metal,
shadows and text (`ui.fonts`). Theme colors are in `ui.theme`.

## Examples

```sh
cargo run --release -p glove-ui --example ola         # the minimum ("hello")
cargo run --release -p glove-ui --example formulario  # fields, options, alert ("form")
cargo run --release -p glove-ui --example lista       # list with search and menus ("list")
```

The 32 apps of [Glove](https://github.com/fabioaacarneiro/glove) (the `crates/` folder) are
bigger examples: Files, Preferences, Text Editor, Terminal, Mail…
