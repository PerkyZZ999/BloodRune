//! `examples/archive` as a plain Rune program: the same entries, controls and look, written the
//! way Rune suggests, with its own virtual rows. The import only shows its button.

use rune::tok::{self, radius, type_};
use rune::{AppSpec, Cx, El, ScrollSpec, TextEdit, Tx, col, row, text, text_input};

const ENTRIES: u64 = 100_000;
const KINDS: [&str; 8] = [
    "ledger",
    "photo",
    "invoice",
    "letter",
    "map",
    "recording",
    "blueprint",
    "journal",
];

struct Entry {
    name: String,
    size: u64,
}

struct Archive {
    entries: Vec<Entry>,
    shown: Vec<usize>,
    query: TextEdit,
    by_size: bool,
    selected: Option<usize>,
}

impl Archive {
    fn new() -> Self {
        let entry = |id: u64| {
            let shuffled = id * 61_803 % 100_000;
            Entry {
                name: format!("{}-{shuffled:05}", KINDS[(shuffled % 8) as usize]),
                size: id * 7_919 % 1_000_003,
            }
        };
        let mut archive = Self {
            entries: (0..ENTRIES).map(entry).collect(),
            shown: Vec::new(),
            query: TextEdit::default(),
            by_size: false,
            selected: None,
        };
        archive.refresh();
        archive
    }

    fn refresh(&mut self) {
        let (entries, query) = (&self.entries, self.query.text.as_str());
        self.shown = (0..entries.len())
            .filter(|&i| entries[i].name.contains(query))
            .collect();
        if self.by_size {
            self.shown.sort_by_key(|&i| entries[i].size);
        } else {
            self.shown
                .sort_by(|&a, &b| entries[a].name.cmp(&entries[b].name));
        }
    }

    fn sort(&mut self, by_size: bool) {
        self.by_size = by_size;
        self.refresh();
    }
}

fn view(a: &Archive, cx: &mut Cx<Archive>) -> El {
    cx.press_on_return();
    let dark = cx.system_dark();
    let t = tok::theme(dark);
    let button = |key: &'static str, label: &'static str| {
        row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .h(32.0)
            .px(16.0)
            .center()
            .radius(radius::MD)
            .fill(t.control_off)
            .hover(t.hover)
            .press(t.press)
            .child(text(label).font(type_::LABEL).color(t.text))
    };
    let search = text_input(&a.query, type_::BODY)
        .single_line()
        .key("search")
        .label("Search the archive")
        .placeholder("Search the archive", t.text_secondary)
        .color(t.text)
        .caret_color(t.text)
        .selection_color(tok::accent(0, dark).alpha(0.35))
        .w_full()
        .h(32.0)
        .px(12.0)
        .py(8.0)
        .radius(radius::MD)
        .fill(t.control_track)
        .on_edit(|a: &mut Archive| &mut a.query)
        .on_input_change(|a: &mut Archive, _: &mut Tx| a.refresh());
    let buttons = row().items_center().gap(8.0).children([
        button("by-name", "Sort by name").on_press(|a: &mut Archive| a.sort(false)),
        button("by-size", "Sort by size").on_press(|a: &mut Archive| a.sort(true)),
        button("import", "Import").on_press(|_: &mut Archive| {}),
    ]);
    let count = format!("{} of {ENTRIES} entries", a.shown.len());
    let rows = col().key("rows").w_full().virtual_rows(
        a.shown.len(),
        28.0,
        |a: &Archive, i| a.shown[i].to_string().into(),
        move |a: &Archive, i| {
            let id = a.shown[i];
            let (entry, t) = (&a.entries[id], tok::theme(dark));
            let label = format!("{}, {} bytes", entry.name, entry.size);
            let selected = a.selected == Some(id);
            let accent = tok::accent(0, dark).alpha(0.35);
            row()
                .role("option")
                .label(label.as_str())
                .a11y_selected(selected)
                .focusable(true)
                .w_full()
                .h(28.0)
                .px(12.0)
                .items_center()
                .radius(radius::SM)
                .fill(if selected { accent } else { t.bg })
                .hover(t.hover)
                .press(t.press)
                .on_press(move |a: &mut Archive| a.selected = Some(id))
                .child(text(label).font(type_::LABEL).color(t.text))
        },
    );
    let list = col()
        .key("entries")
        .role("listbox")
        .label("Entries")
        .focus_group()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(rows);
    let chosen = a.selected.map_or("Nothing selected".into(), |id| {
        format!("Selected {}", a.entries[id].name)
    });
    col()
        .w_full()
        .h_full()
        .center()
        .gap(16.0)
        .padding(16.0)
        .fill(t.bg)
        .child(search)
        .child(buttons)
        .child(text(count).font(type_::BODY).color(t.text_secondary))
        .child(list)
        .child(text(chosen).font(type_::BODY).color(t.text))
}

fn main() {
    // The bridge does the same, so both measure a full teardown.
    rune::orderly_exit();
    let size = (560.0, 640.0);
    rune::run(AppSpec {
        min_size: Some(size),
        ..AppSpec::new("BloodRune archive", size, Archive::new, view)
    });
}
