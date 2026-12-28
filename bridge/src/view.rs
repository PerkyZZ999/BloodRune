//! View batches: decoding, and building Rune elements from them.
//!
//! A batch is a little-endian `u32` node count followed by that many nodes, laid out in a column:
//!
//! | Field | Type |
//! |---|---|
//! | kind | `u8`, 1 = text |
//! | length | `u32` |
//! | text | `length` bytes of UTF-8 |

use rune::tok::{self, type_};
use rune::{Cx, El, col, text};

const MAX_NODES: u32 = 10_000;
const MAX_TEXT: u32 = 1 << 20;
const KIND_TEXT: u8 = 1;

#[derive(Debug, PartialEq)]
pub enum Node {
    Text(String),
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
}

pub fn decode(batch: &[u8]) -> Result<Vec<Node>, String> {
    let mut reader = Reader(batch);
    let count = reader.u32()?;
    if count > MAX_NODES {
        return Err(format!("view has {count} nodes; the limit is {MAX_NODES}"));
    }
    let mut nodes = Vec::new();
    for index in 0..count {
        let kind = reader.u8()?;
        if kind != KIND_TEXT {
            return Err(format!("node {index} has unknown kind {kind}"));
        }
        let len = reader.u32()?;
        if len > MAX_TEXT {
            return Err(format!(
                "node {index} has {len} bytes of text; the limit is {MAX_TEXT}"
            ));
        }
        let text = std::str::from_utf8(reader.take(len as usize)?)
            .map_err(|e| format!("node {index} is not UTF-8: {e}"))?;
        nodes.push(Node::Text(text.to_owned()));
    }
    if !reader.0.is_empty() {
        return Err(format!("view batch has {} trailing bytes", reader.0.len()));
    }
    Ok(nodes)
}

// Rune passes the state type itself, so this cannot take a slice.
#[allow(clippy::ptr_arg)]
pub fn build(nodes: &Vec<Node>, cx: &mut Cx<Vec<Node>>) -> El {
    let theme = tok::theme(cx.system_dark());
    let column = col().w_full().h_full().center().gap(16.0).fill(theme.bg);
    nodes.iter().fold(column, |column, node| match node {
        Node::Text(content) => {
            column.child(text(content.as_str()).font(type_::TITLE).color(theme.text))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn encode(texts: &[&str]) -> Vec<u8> {
        let mut out = (texts.len() as u32).to_le_bytes().to_vec();
        for text in texts {
            out.push(KIND_TEXT);
            out.extend((text.len() as u32).to_le_bytes());
            out.extend(text.as_bytes());
        }
        out
    }

    #[test]
    fn text_round_trips_including_nul_and_non_ascii() {
        let nodes = decode(&encode(&["a\0b", "", "héllo ᚱ"])).unwrap();
        assert_eq!(nodes, ["a\0b", "", "héllo ᚱ"].map(|t| Node::Text(t.into())));
        assert_eq!(decode(&encode(&[])).unwrap(), []);
    }

    #[test]
    fn every_truncation_is_an_error() {
        let batch = encode(&["one", "two"]);
        for end in 0..batch.len() {
            assert!(
                decode(&batch[..end]).is_err(),
                "prefix of {end} bytes decoded"
            );
        }
    }

    #[test]
    fn malformed_batches_are_errors() {
        let error = |batch: &[u8]| decode(batch).unwrap_err();
        assert!(error(&[1, 0, 0, 0, 9, 0, 0, 0, 0]).contains("unknown kind 9"));
        assert!(error(&[1, 0, 0, 0, 1, 1, 0, 0, 0, 0xff]).contains("not UTF-8"));
        assert!(error(&u32::MAX.to_le_bytes()).contains("the limit is"));
        assert!(error(&[1, 0, 0, 0, 1, 255, 255, 255, 255]).contains("the limit is"));
        let mut trailing = encode(&["x"]);
        trailing.push(0);
        assert!(error(&trailing).contains("1 trailing"));
    }

    #[test]
    fn labels_reach_the_accessibility_tree() {
        let nodes = decode(&encode(&["Hello from Blood"])).unwrap();
        let env = Env {
            system_dark: true,
            scale: 1.0,
        };
        let mut runtime = Runtime::new(nodes, build, (320.0, 200.0), env);
        runtime.frame(0.0);
        let tree = runtime.accessibility_json().to_string();
        assert!(tree.contains("Hello from Blood"), "{tree}");
    }
}
