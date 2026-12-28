//! View batches: decoding, and building Rune elements from them.
//!
//! A batch is a little-endian `u32` item count followed by that many items. A string is a `u32`
//! byte length and that much UTF-8.
//!
//! | Item | `u8` | Fields |
//! |---|---|---|
//! | text | 1 | key (may be empty), content |
//! | button | 2 | key, label |
//! | row | 3 | none; holds the items up to its end |
//! | column | 4 | none; holds the items up to its end |
//! | end | 5 | none |
//!
//! Top-level items form a column. Buttons are numbered from zero in batch order, and that number
//! is the action a press reports.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rune::tok::{self, radius, type_};
use rune::{Cx, El, Runtime, Tx, col, row, text};

use crate::session::Signal;

const MAX_ITEMS: u32 = 10_000;
const MAX_TEXT: u32 = 1 << 20;
const MAX_DEPTH: usize = 64;

#[derive(Debug, PartialEq)]
pub enum Node {
    Text { key: Arc<str>, content: String },
    Button { key: Arc<str>, label: String },
    Row(Vec<Node>),
    Column(Vec<Node>),
}

/// Makes a row or column of its items.
type Wrap = fn(Vec<Node>) -> Node;

/// The action number of every button, by key.
pub type Actions = HashMap<Arc<str>, u32>;

#[derive(Debug, Default, PartialEq)]
pub struct View {
    pub nodes: Vec<Node>,
    pub actions: Actions,
}

/// What the UI thread draws, and where its presses go.
pub struct Ui {
    pub nodes: Vec<Node>,
    pub signal: Arc<Signal>,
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
    let mut actions = Actions::new();
    // Rows and columns still open, outermost first, each with the list it will be added to.
    let mut open: Vec<(Wrap, Vec<Node>)> = Vec::new();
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
        match reader.u8()? {
            1 => nodes.push(Node::Text {
                key: key(&mut reader).map_err(at)?,
                content: reader.str().map_err(at)?.to_owned(),
            }),
            2 => {
                let key = key(&mut reader).map_err(at)?;
                let label = reader.str().map_err(at)?.to_owned();
                if key.is_empty() || label.trim().is_empty() {
                    return Err(at("a button needs a key and a label".into()));
                }
                actions.insert(Arc::clone(&key), actions.len() as u32);
                nodes.push(Node::Button { key, label });
            }
            kind @ (3 | 4) => {
                if open.len() == MAX_DEPTH {
                    return Err(at(format!("nested deeper than {MAX_DEPTH} levels")));
                }
                let wrap: Wrap = if kind == 3 { Node::Row } else { Node::Column };
                open.push((wrap, std::mem::take(&mut nodes)));
            }
            5 => {
                let (wrap, outer) = open.pop().ok_or_else(|| at("nothing to end".into()))?;
                let inner = std::mem::replace(&mut nodes, outer);
                nodes.push(wrap(inner));
            }
            kind => return Err(at(format!("unknown kind {kind}"))),
        }
    }
    if !open.is_empty() {
        return Err(format!("{} rows or columns are not ended", open.len()));
    }
    if !reader.0.is_empty() {
        return Err(format!("view batch has {} trailing bytes", reader.0.len()));
    }
    Ok(View { nodes, actions })
}

pub fn build(ui: &Ui, cx: &mut Cx<Ui>) -> El {
    // Rune's default is the macOS one, where only Space presses a focused button.
    cx.press_on_return();
    let theme = tok::theme(cx.system_dark());
    let page = col().w_full().h_full().center().gap(16.0).fill(theme.bg);
    page.children(ui.nodes.iter().map(|node| element(node, &theme)))
}

fn element(node: &Node, theme: &tok::Theme) -> El {
    let children =
        |nodes: &[Node]| -> Vec<El> { nodes.iter().map(|n| element(n, theme)).collect() };
    match node {
        Node::Text { key, content } => {
            let label = text(content.as_str()).font(type_::TITLE).color(theme.text);
            if key.is_empty() {
                label
            } else {
                label.key(&**key)
            }
        }
        Node::Button { key, label } => {
            let pressed = Arc::clone(key);
            row()
                .key(&**key)
                .role("button")
                .label(label.as_str())
                .focusable(true)
                .h(32.0)
                .px(16.0)
                .center()
                .radius(radius::MD)
                .fill(theme.control_off)
                .hover(theme.hover)
                .press(theme.press)
                .on_press(move |ui: &mut Ui, tx: &mut Tx| {
                    ui.signal.press(Arc::clone(&pressed));
                    // Nothing on screen changes until Blood submits the next view.
                    tx.live_only();
                })
                .child(text(label.as_str()).font(type_::LABEL).color(theme.text))
        }
        Node::Row(nodes) => row().items_center().gap(8.0).children(children(nodes)),
        Node::Column(nodes) => col().items_center().gap(8.0).children(children(nodes)),
    }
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
            self.item(1, &["", content])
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
        pub fn bytes(&self) -> Vec<u8> {
            [&self.0.to_le_bytes()[..], &self.1].concat()
        }
    }

    fn error(batch: &Batch) -> String {
        decode(&batch.bytes()).unwrap_err()
    }

    fn runtime(batch: &Batch) -> Runtime<Ui> {
        let ui = Ui {
            nodes: decode(&batch.bytes()).unwrap().nodes,
            signal: Arc::default(),
        };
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
            assert_eq!(view.nodes, [Node::Text { key, content }]);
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
        assert_eq!((view.actions["add"], view.actions["reset"]), (0, 1));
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
        assert!(raw(&[1, 0, 0, 0, 9]).contains("unknown kind 9"));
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
            runtime.state.nodes = view.nodes;
            runtime.update_if(|_, _| true);
            runtime.frame(1.0 / 60.0);
        }
        runtime.click("add");
        assert_eq!(runtime.state.signal.take_presses(), ["add".into()]);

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
        assert_eq!(runtime.state.signal.take_presses(), []);
        for activation in [Key::Enter, Key::Text(" ".into())] {
            runtime.key(key(activation));
            runtime.frame(1.0 / 60.0);
            assert_eq!(runtime.state.signal.take_presses(), ["add".into()]);
        }
    }
}
