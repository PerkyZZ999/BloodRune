//! View batches: decoding, and building Rune elements from them.
//!
//! A batch is a little-endian `u32` item count followed by that many items. A string is a `u32`
//! byte length and that much UTF-8.
//!
//! | Item | `u8` | Fields |
//! |---|---|---|
//! | text | 1 | key (may be empty), content, `u8` style: 0 title, 1 body, 2 muted |
//! | button | 2 | key, label |
//! | row | 3 | none; holds the items up to its end |
//! | column | 4 | none; holds the items up to its end |
//! | end | 5 | none |
//! | field | 6 | key, label, value |
//! | list | 7 | key, label, `u32` total rows, `f32` row height, `u32` first row held; holds rows up to its end |
//! | list row | 8 | key, label, `u8` selected |
//! | progress | 9 | key, label, `f32` from 0 to 1 |
//! | theme | 10 | `u8`: 0 system, 1 light, 2 dark |
//!
//! Top-level items form a column. Buttons and list rows, fields, and lists are each numbered from
//! zero in batch order. An event reports that number.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rune::tok::{self, radius, type_};
use rune::{Cx, El, Runtime, ScrollPos, ScrollSpec, TextEdit, Tx};
use rune::{col, edit_access_opt, el, row, text, text_input};

use crate::session::{Input, Signal};

const MAX_ITEMS: u32 = 10_000;
const MAX_TEXT: u32 = 1 << 20;
const MAX_DEPTH: usize = 64;
/// Positions are `f32`, which is exact for whole points up to here.
const MAX_LIST_HEIGHT: f32 = 16_777_216.0;
/// Rows asked for on each side of the visible ones, and how few may be left before asking again.
const OVERSCAN: u32 = 12;
const MARGIN: u32 = 4;

#[derive(Debug, PartialEq)]
pub enum Node {
    Text {
        key: Arc<str>,
        content: String,
        style: u8,
    },
    Button {
        key: Arc<str>,
        label: String,
    },
    Row(Vec<Node>),
    Column(Vec<Node>),
    Field {
        key: Arc<str>,
        label: String,
    },
    List {
        key: Arc<str>,
        label: String,
        count: u32,
        row_height: f32,
        first: u32,
        rows: Vec<Node>,
    },
    ListRow {
        key: Arc<str>,
        label: String,
        selected: bool,
    },
    Progress {
        key: Arc<str>,
        label: String,
        fraction: f32,
    },
}

/// Makes a row, column or list of its items.
type Wrap = Box<dyn FnOnce(Vec<Node>) -> Node>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Press(u32),
    Change(u32),
    Scroll(u32),
}

/// What each interactive item reports, by key.
pub type Actions = HashMap<Arc<str>, Action>;

#[derive(Debug, Default, PartialEq)]
pub struct View {
    pub nodes: Vec<Node>,
    pub actions: Actions,
    /// The caller's value of each field.
    pub values: HashMap<Arc<str>, String>,
    pub theme: u8,
}

/// A text field. Rune owns the text while the user types.
struct Field {
    edit: TextEdit,
    /// Counts the user's edits, so an answer to an older one is recognised.
    edits: u64,
}

/// What the UI thread draws, and where its input goes.
pub struct Ui {
    nodes: Vec<Node>,
    theme: u8,
    fields: HashMap<Arc<str>, Field>,
    pub signal: Arc<Signal>,
}

impl Ui {
    pub fn new(signal: Arc<Signal>) -> Self {
        Self {
            nodes: Vec::new(),
            theme: 0,
            fields: HashMap::new(),
            signal,
        }
    }

    /// Shows `view` and returns whether anything changed. `seen` is the newest edit of each field
    /// the caller had read when it made the view. A field the user has edited since keeps its text.
    pub fn show(&mut self, view: View, seen: &HashMap<Arc<str>, u64>) -> bool {
        let mut changed = self.nodes != view.nodes || self.theme != view.theme;
        self.fields.retain(|key, _| view.values.contains_key(key));
        for (key, value) in view.values {
            let field = self
                .fields
                .entry(Arc::clone(&key))
                .or_insert_with(|| Field {
                    edit: TextEdit::new(""),
                    edits: 0,
                });
            let read = seen.get(&key).copied().unwrap_or(0);
            if read >= field.edits && field.edit.text != value {
                field.edit.replace_text(value);
                changed = true;
            }
        }
        self.nodes = view.nodes;
        self.theme = view.theme;
        changed
    }

    fn edited(&mut self, key: &Arc<str>) {
        if let Some(field) = self.fields.get_mut(key) {
            field.edits += 1;
            self.signal.push(Input::Change {
                key: Arc::clone(key),
                text: field.edit.text.clone(),
                edit: field.edits,
            });
        }
    }
}

/// Reads fixed-width fields without trusting any length in the input.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let (head, tail) = self
            .0
            .split_at_checked(count)
            .ok_or("view batch is truncated")?;
        self.0 = tail;
        Ok(head)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, String> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.u32()?))
    }

    fn str(&mut self) -> Result<&'a str, String> {
        let len = self.u32()?;
        if len > MAX_TEXT {
            return Err(format!("text of {len} bytes; the limit is {MAX_TEXT}"));
        }
        std::str::from_utf8(self.take(len as usize)?).map_err(|e| format!("text is not UTF-8: {e}"))
    }
}

pub fn decode(batch: &[u8]) -> Result<View, String> {
    let mut reader = Reader(batch);
    let count = reader.u32()?;
    if count > MAX_ITEMS {
        return Err(format!("view has {count} items; the limit is {MAX_ITEMS}"));
    }
    let mut keys = HashSet::new();
    let mut view = View::default();
    let [mut presses, mut changes, mut lists] = [0; 3];
    // Rows, columns and lists still open, outermost first, each with the items around it.
    let mut open: Vec<(Wrap, bool, Vec<Node>)> = Vec::new();
    let mut nodes = Vec::new();
    for index in 0..count {
        let at = |e: String| format!("item {index}: {e}");
        let mut key = |reader: &mut Reader| {
            let key: Arc<str> = reader.str()?.into();
            if !key.is_empty() && !keys.insert(Arc::clone(&key)) {
                return Err(format!("the key '{key}' is used twice"));
            }
            Ok(key)
        };
        // Everything a user can act on, or a screen reader announces as a control.
        let mut named = |reader: &mut Reader, what: &str| {
            let key = key(reader)?;
            let label = reader.str()?.to_owned();
            if key.is_empty() || label.trim().is_empty() {
                return Err(format!("a {what} needs a key and a label"));
            }
            Ok((key, label))
        };
        let mut act = |key: &Arc<str>, action: fn(u32) -> Action, next: &mut u32| {
            view.actions.insert(Arc::clone(key), action(*next));
            *next += 1;
        };
        let kind = reader.u8()?;
        let in_list = open.last().is_some_and(|(_, list, _)| *list);
        if in_list != (kind == 8) && kind != 5 {
            return Err(at("a list holds list rows, and nothing else does".into()));
        }
        match kind {
            1 => nodes.push(Node::Text {
                key: key(&mut reader).map_err(at)?,
                content: reader.str().map_err(at)?.to_owned(),
                style: match reader.u8()? {
                    style @ 0..=2 => style,
                    style => return Err(at(format!("unknown text style {style}"))),
                },
            }),
            2 => {
                let (key, label) = named(&mut reader, "button").map_err(at)?;
                act(&key, Action::Press, &mut presses);
                nodes.push(Node::Button { key, label });
            }
            3 | 4 | 7 => {
                if open.len() == MAX_DEPTH {
                    return Err(at(format!("nested deeper than {MAX_DEPTH} levels")));
                }
                let wrap: Wrap = match kind {
                    3 => Box::new(Node::Row),
                    4 => Box::new(Node::Column),
                    _ => {
                        let (key, label) = named(&mut reader, "list").map_err(at)?;
                        let (count, row_height) = (reader.u32()?, reader.f32()?);
                        let first = reader.u32()?;
                        if !(8.0..=1000.0).contains(&row_height) {
                            return Err(at(format!("invalid row height {row_height}")));
                        }
                        if count as f32 * row_height > MAX_LIST_HEIGHT {
                            return Err(at(format!("a list of {count} rows is too tall")));
                        }
                        act(&key, Action::Scroll, &mut lists);
                        Box::new(move |rows| Node::List {
                            key,
                            label,
                            count,
                            row_height,
                            first,
                            rows,
                        })
                    }
                };
                open.push((wrap, kind == 7, std::mem::take(&mut nodes)));
            }
            5 => {
                let (wrap, _, outer) = open.pop().ok_or_else(|| at("nothing to end".into()))?;
                let node = wrap(std::mem::replace(&mut nodes, outer));
                if let Node::List {
                    count, first, rows, ..
                } = &node
                    && u64::from(*first) + rows.len() as u64 > u64::from(*count)
                {
                    return Err(at("the list holds rows past its end".into()));
                }
                nodes.push(node);
            }
            6 => {
                let (key, label) = named(&mut reader, "field").map_err(at)?;
                let value = reader.str().map_err(at)?.to_owned();
                act(&key, Action::Change, &mut changes);
                view.values.insert(Arc::clone(&key), value);
                nodes.push(Node::Field { key, label });
            }
            8 => {
                let (key, label) = named(&mut reader, "list row").map_err(at)?;
                let selected = reader.u8()? != 0;
                act(&key, Action::Press, &mut presses);
                nodes.push(Node::ListRow {
                    key,
                    label,
                    selected,
                });
            }
            9 => {
                let (key, label) = named(&mut reader, "progress bar").map_err(at)?;
                let fraction = reader.f32()?;
                if !(0.0..=1.0).contains(&fraction) {
                    return Err(at(format!("progress {fraction} is not between 0 and 1")));
                }
                nodes.push(Node::Progress {
                    key,
                    label,
                    fraction,
                });
            }
            10 => match reader.u8()? {
                theme @ 0..=2 => view.theme = theme,
                theme => return Err(at(format!("unknown theme {theme}"))),
            },
            kind => return Err(at(format!("unknown kind {kind}"))),
        }
    }
    if !open.is_empty() {
        return Err(format!("{} rows, columns or lists not ended", open.len()));
    }
    if !reader.0.is_empty() {
        return Err(format!("view batch has {} trailing bytes", reader.0.len()));
    }
    view.nodes = nodes;
    Ok(view)
}

pub fn build(ui: &Ui, cx: &mut Cx<Ui>) -> El {
    // Rune's default is the macOS one, where only Space presses a focused button.
    cx.press_on_return();
    let dark = match ui.theme {
        1 => false,
        2 => true,
        _ => cx.system_dark(),
    };
    let look = Look {
        ui,
        dark,
        theme: tok::theme(dark),
    };
    let page = col().w_full().h_full().center().gap(16.0).padding(16.0);
    page.fill(look.theme.bg).children(look.all(&ui.nodes))
}

struct Look<'a> {
    ui: &'a Ui,
    dark: bool,
    theme: tok::Theme,
}

impl Look<'_> {
    fn all(&self, nodes: &[Node]) -> Vec<El> {
        nodes.iter().map(|node| self.element(node)).collect()
    }

    fn element(&self, node: &Node) -> El {
        let theme = &self.theme;
        let small = |label: &str| text(label).font(type_::LABEL).color(theme.text);
        match node {
            Node::Text {
                key,
                content,
                style,
            } => {
                let (font, color) = match style {
                    0 => (type_::TITLE, theme.text),
                    1 => (type_::BODY, theme.text),
                    _ => (type_::BODY, theme.text_secondary),
                };
                let label = text(content.as_str()).font(font).color(color);
                if key.is_empty() {
                    label
                } else {
                    label.key(&**key)
                }
            }
            Node::Button { key, label } => pressable(row(), key, label)
                .role("button")
                .h(32.0)
                .px(16.0)
                .center()
                .radius(radius::MD)
                .fill(theme.control_off)
                .hover(theme.hover)
                .press(theme.press)
                .child(small(label)),
            Node::Row(nodes) => row().items_center().gap(8.0).children(self.all(nodes)),
            Node::Column(nodes) => col().items_center().gap(8.0).children(self.all(nodes)),
            Node::Field { key, label } => self.field(key, label),
            Node::List {
                key,
                label,
                count,
                row_height,
                first,
                rows,
            } => {
                let held = *first..*first + rows.len() as u32;
                let rows = rows.iter().zip(*first..).map(|(node, index)| {
                    let top = index as f32 * row_height;
                    let row = self.element(node).h(*row_height).absolute(0.0, top);
                    row.w_full()
                });
                let content = el().w_full().h(*count as f32 * row_height).children(rows);
                let (list, count, height) = (Arc::clone(key), *count, *row_height);
                col()
                    .key(&**key)
                    .role("listbox")
                    .label(label.as_str())
                    .focus_group()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .on_scroll_offset_state(move |ui: &mut Ui, at: ScrollPos, tx: &mut Tx| {
                        if let Some((first, count)) = wanted(&at, height, count, &held) {
                            let key = Arc::clone(&list);
                            ui.signal.push(Input::Scroll { key, first, count });
                        }
                        tx.live_only();
                    })
                    .child(content)
            }
            Node::ListRow {
                key,
                label,
                selected,
            } => {
                let fill = if *selected {
                    tok::accent(0, self.dark).alpha(0.35)
                } else {
                    theme.bg
                };
                pressable(row(), key, label)
                    .role("option")
                    .a11y_selected(*selected)
                    .px(12.0)
                    .items_center()
                    .radius(radius::SM)
                    .fill(fill)
                    .hover(theme.hover)
                    .press(theme.press)
                    .child(small(label))
            }
            Node::Progress {
                key,
                label,
                fraction,
            } => {
                let bar = el().h_full().w_frac(*fraction).radius(3.0);
                el().key(&**key)
                    .role("progressbar")
                    .label(label.as_str())
                    .range_value(f64::from(*fraction), 0.0, 1.0)
                    .w(240.0)
                    .h(6.0)
                    .radius(3.0)
                    .fill(theme.control_track)
                    .child(bar.fill(tok::accent(0, self.dark)))
            }
        }
    }

    fn field(&self, key: &Arc<str>, label: &str) -> El {
        let theme = &self.theme;
        let empty = TextEdit::default();
        let edit = self.ui.fields.get(key).map_or(&empty, |field| &field.edit);
        let (edited, changed) = (Arc::clone(key), Arc::clone(key));
        text_input(edit, type_::BODY)
            .single_line()
            .key(&**key)
            .label(label)
            .placeholder(label, theme.text_secondary)
            .color(theme.text)
            .caret_color(theme.text)
            .selection_color(tok::accent(0, self.dark).alpha(0.35))
            .w_full()
            .h(32.0)
            .px(12.0)
            .py(8.0)
            .radius(radius::MD)
            .fill(theme.control_track)
            .on_edit_opt(edit_access_opt(move |ui: &mut Ui| {
                ui.fields.get_mut(&edited).map(|field| &mut field.edit)
            }))
            .on_input_change(move |ui: &mut Ui, _: &mut Tx| ui.edited(&changed))
    }
}

/// Makes `element` focusable and report presses under `key`.
fn pressable(element: El, key: &Arc<str>, label: &str) -> El {
    let pressed = Arc::clone(key);
    let element = element.key(&**key).label(label).focusable(true);
    element.on_press(move |ui: &mut Ui, tx: &mut Tx| {
        ui.signal.push(Input::Press(Arc::clone(&pressed)));
        // Nothing on screen changes until Blood submits the next view.
        tx.live_only();
    })
}

/// The rows to ask the caller for, or `None` while the ones it sent still cover the viewport.
fn wanted(
    at: &ScrollPos,
    row_height: f32,
    count: u32,
    held: &std::ops::Range<u32>,
) -> Option<(u32, u32)> {
    let top = (at.offset[1].max(0.0) / row_height) as u32;
    let bottom = ((at.offset[1] + at.viewport[1]).max(0.0) / row_height).ceil() as u32;
    let around = |extra: u32| {
        let end = bottom.saturating_add(extra).min(count);
        top.saturating_sub(extra).min(end)..end
    };
    let near = around(MARGIN);
    if near.is_empty() || (held.start <= near.start && near.end <= held.end) {
        return None;
    }
    let range = around(OVERSCAN);
    Some((range.start, range.end - range.start))
}

/// Accessibility problems on screen, one per line, such as a control without a name.
pub fn audit<S: 'static>(runtime: &Runtime<S>) -> String {
    let issues = runtime.a11y_audit();
    let line = |issue: &rune::A11yIssue| {
        let key = issue.key.as_deref().unwrap_or("no key");
        format!("{} ({key}): {}\n", issue.role, issue.detail)
    };
    issues.iter().map(line).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use rune::{Env, Key, KeyEvent, Mods};

    /// Builds batches the way the Blood package does.
    #[derive(Default)]
    pub struct Batch(u32, Vec<u8>);

    impl Batch {
        fn item(mut self, kind: u8, fields: &[&str]) -> Self {
            self.0 += 1;
            self.1.push(kind);
            for field in fields {
                self.1.extend((field.len() as u32).to_le_bytes());
                self.1.extend(field.as_bytes());
            }
            self
        }
        pub fn text(self, content: &str) -> Self {
            self.item(1, &["", content]).raw(&[0])
        }
        pub fn button(self, key: &str, label: &str) -> Self {
            self.item(2, &[key, label])
        }
        fn row(self) -> Self {
            self.item(3, &[])
        }
        fn end(self) -> Self {
            self.item(5, &[])
        }
        fn raw(mut self, bytes: &[u8]) -> Self {
            self.1.extend(bytes);
            self
        }
        fn field(self, key: &str, value: &str) -> Self {
            self.item(6, &[key, "Label", value])
        }
        fn list(self, count: u32, first: u32, rows: std::ops::Range<u32>) -> Self {
            let head = [count, 20f32.to_bits(), first].map(u32::to_le_bytes);
            let list = self.item(7, &["list", "Entries"]).raw(&head.concat());
            let row = |b: Self, i| b.item(8, &[&format!("row-{i}"), &format!("Row {i}")]);
            rows.fold(list, |b, i| row(b, i).raw(&[0])).end()
        }
        pub fn bytes(&self) -> Vec<u8> {
            [&self.0.to_le_bytes()[..], &self.1].concat()
        }
    }

    fn error(batch: &Batch) -> String {
        decode(&batch.bytes()).unwrap_err()
    }

    fn runtime(batch: &Batch) -> Runtime<Ui> {
        let mut ui = Ui::new(Arc::default());
        ui.show(decode(&batch.bytes()).unwrap(), &HashMap::new());
        let env = Env {
            system_dark: true,
            scale: 1.0,
        };
        let mut runtime = Runtime::new(ui, build, (320.0, 200.0), env);
        runtime.frame(0.0);
        runtime
    }

    fn counter() -> Batch {
        let row = Batch::default().text("Count: 0").row();
        row.button("add", "Add one").button("reset", "Reset").end()
    }

    #[test]
    fn text_round_trips_including_nul_and_non_ascii() {
        for content in ["a\0b", "", "héllo ᚱ"] {
            let view = decode(&Batch::default().text(content).bytes()).unwrap();
            let key = "".into();
            let content = content.into();
            let style = 0;
            assert_eq!(
                view.nodes,
                [Node::Text {
                    key,
                    content,
                    style
                }]
            );
        }
        assert_eq!(decode(&Batch::default().bytes()).unwrap(), View::default());
    }

    #[test]
    fn rows_nest_and_buttons_are_numbered_in_order() {
        let view = decode(&counter().bytes()).unwrap();
        let [Node::Text { .. }, Node::Row(buttons)] = &view.nodes[..] else {
            panic!("{view:?}");
        };
        assert_eq!(buttons.len(), 2);
        assert_eq!(
            (view.actions["add"], view.actions["reset"]),
            (Action::Press(0), Action::Press(1))
        );
    }

    #[test]
    fn every_truncation_is_an_error() {
        let batch = counter().bytes();
        for end in 0..batch.len() {
            assert!(decode(&batch[..end]).is_err(), "prefix of {end} decoded");
        }
    }

    #[test]
    fn malformed_batches_are_errors() {
        let raw = |batch: &[u8]| decode(batch).unwrap_err();
        assert!(raw(&[1, 0, 0, 0, 99]).contains("unknown kind 99"));
        assert!(raw(&[1, 0, 0, 0, 1, 1, 0, 0, 0, 0xff]).contains("not UTF-8"));
        assert!(raw(&u32::MAX.to_le_bytes()).contains("the limit is"));
        assert!(raw(&[1, 0, 0, 0, 1, 255, 255, 255, 255]).contains("the limit is"));
        let mut trailing = counter().bytes();
        trailing.push(0);
        assert!(raw(&trailing).contains("1 trailing"));

        assert!(error(&Batch::default().end()).contains("nothing to end"));
        assert!(error(&Batch::default().row()).contains("not ended"));
        let deep = (0..=MAX_DEPTH).fold(Batch::default(), |b, _| b.row());
        assert!(error(&deep).contains("nested deeper"));
        assert!(error(&counter().button("add", "Again")).contains("'add' is used twice"));
        assert!(error(&Batch::default().button("", "x")).contains("needs a key"));
        assert!(error(&Batch::default().button("x", " ")).contains("needs a key and a label"));
    }

    #[test]
    fn malformed_controls_are_errors() {
        let empty = Batch::default;
        let list = |first, rows| error(&empty().list(10, first, rows));
        assert!(list(8, 0..3).contains("past its end"));
        assert!(error(&empty().list(4_000_000, 0, 0..0)).contains("too tall"));
        let bar = |f: f32| empty().item(9, &["p", "P"]).raw(&f.to_le_bytes());
        for bad in [-0.1, 1.1, f32::NAN] {
            assert!(error(&bar(bad)).contains("not between"));
        }
        assert!(decode(&bar(0.5).bytes()).is_ok());
        assert!(error(&empty().item(8, &["r", "R"]).raw(&[0])).contains("a list holds"));
        assert!(error(&empty().item(10, &[]).raw(&[3])).contains("unknown theme 3"));
        assert!(error(&empty().item(1, &["", "x"]).raw(&[3])).contains("text style 3"));
        assert!(error(&empty().item(6, &["f", "", "v"])).contains("a field needs"));
    }

    #[test]
    fn a_list_asks_for_rows_only_when_the_visible_ones_run_out() {
        let at = |offset, held| {
            let mut pos = ScrollPos::default();
            pos.offset[1] = offset;
            pos.viewport[1] = 200.0;
            wanted(&pos, 20.0, 1000, &held)
        };
        assert_eq!(at(0.0, 0..0), Some((0, 22)));
        assert_eq!(at(0.0, 0..22), None);
        assert_eq!(at(100.0, 0..22), None);
        assert_eq!(at(200.0, 0..22), Some((0, 32)));
        assert_eq!(at(19_800.0, 900..1000), None);
        assert_eq!(at(19_800.0, 0..22), Some((978, 22)));
        // Asking always yields enough to stop asking.
        for offset in 0..990 {
            let offset = offset as f32 * 20.0;
            let (first, count) = at(offset, 0..0).unwrap();
            assert_eq!(at(offset, first..first + count), None);
        }
    }

    #[test]
    fn a_long_list_mounts_only_the_rows_it_was_given() {
        let mut runtime = runtime(&Batch::default().list(100_000, 0, 0..30));
        let asked = runtime.state.signal.take();
        assert_eq!(asked, [], "30 rows cover a 200 point window");
        runtime.wheel(100.0, 100.0, -50_000.0);
        for _ in 0..240 {
            runtime.frame(1.0 / 60.0);
        }
        let asked = runtime.state.signal.take();
        assert_eq!(
            asked.len(),
            1,
            "requests for one list are merged: {asked:?}"
        );
        let tree = runtime.accessibility_json().to_string();
        assert!(!tree.contains("Row 30"), "{tree}");
    }

    #[test]
    fn a_late_answer_does_not_undo_newer_typing() {
        let mut ui = Ui::new(Arc::default());
        let view = |value| decode(&Batch::default().field("q", value).bytes()).unwrap();
        let q: Arc<str> = "q".into();
        let type_text = |ui: &mut Ui, text: &str| {
            ui.fields.get_mut(&q).unwrap().edit.insert_user(text);
            ui.edited(&q);
        };
        let text = |ui: &Ui| ui.fields["q"].edit.text.clone();
        ui.show(view("a"), &HashMap::new());
        assert_eq!(text(&ui), "a");
        type_text(&mut ui, "b");
        type_text(&mut ui, "c");
        // The caller has read the first edit only, and answers it.
        ui.show(view("AB"), &HashMap::from([("q".into(), 1)]));
        assert_eq!(text(&ui), "abc");
        // It has read both, so its value counts again.
        ui.show(view("ABC"), &HashMap::from([("q".into(), 2)]));
        assert_eq!(text(&ui), "ABC");
        let newest = Input::Change {
            key: "q".into(),
            text: "abc".into(),
            edit: 2,
        };
        assert_eq!(ui.signal.take(), [newest], "unread edits are merged");
    }

    #[test]
    fn labels_and_buttons_reach_the_accessibility_tree() {
        let tree = runtime(&counter()).accessibility_json().to_string();
        for part in ["Count: 0", "Add one", "button"] {
            assert!(tree.contains(part), "no {part} in {tree}");
        }
    }

    /// R-011 and W-022: the check has to notice a control nobody named.
    #[test]
    fn the_audit_passes_the_counter_and_fails_an_unnamed_control() {
        assert_eq!(audit(&runtime(&counter())), "");
        let env = Env {
            system_dark: true,
            scale: 1.0,
        };
        let unnamed = |_: &(), _: &mut Cx<()>| {
            let button = row().key("mystery").size(40.0, 40.0);
            col().child(button.focusable(true).on_press(|_: &mut ()| {}))
        };
        let mut runtime = Runtime::new((), unnamed, (320.0, 200.0), env);
        runtime.frame(0.0);
        let problems = audit(&runtime);
        assert!(problems.contains("button (mystery)"), "{problems:?}");
    }

    /// R-003 and W-006: rendering again must not stack another handler on the same button.
    #[test]
    fn a_click_and_each_activation_key_press_once_after_many_renders() {
        let mut runtime = runtime(&counter());
        for count in 0..20 {
            let batch = Batch::default().text(&format!("Count: {count}"));
            let view = decode(&batch.button("add", "Add one").bytes()).unwrap();
            runtime.state.show(view, &HashMap::new());
            runtime.update_if(|_, _| true);
            runtime.frame(1.0 / 60.0);
        }
        runtime.click("add");
        assert_eq!(runtime.state.signal.take(), [Input::Press("add".into())]);

        let key = |key| KeyEvent {
            key,
            mods: Mods::default(),
        };
        runtime.update_if(|_, tx| {
            tx.blur();
            false
        });
        runtime.frame(1.0 / 60.0);
        runtime.key(key(Key::Tab));
        runtime.frame(1.0 / 60.0);
        assert_eq!(runtime.state.signal.take(), []);
        for activation in [Key::Enter, Key::Text(" ".into())] {
            runtime.key(key(activation));
            runtime.frame(1.0 / 60.0);
            assert_eq!(runtime.state.signal.take(), [Input::Press("add".into())]);
        }
    }
}
