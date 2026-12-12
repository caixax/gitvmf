//! The generic, lossless KeyValues tree.
//!
//! A [`Document`] is a list of [`Item`]s. An item is either a [`KeyValue`]
//! (`"key" "value"`) or a [`Block`] (`name { ... }`) holding more items.
//! Order and duplicate keys are kept as they appear in the file.
//!
//! Every node remembers how it was formatted (whitespace, comments, quoting)
//! unless the formatting is exactly what Hammer writes, in which case
//! nothing is stored and the writer regenerates it. Nodes created in code
//! have no stored formatting and are written in Hammer style.

use crate::encoding::Encoding;

/// Line ending used for text that the writer generates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Newline {
    /// `\r\n`, what Hammer writes.
    #[default]
    CrLf,
    /// `\n`.
    Lf,
}

impl Newline {
    /// The line ending as text.
    pub fn as_str(self) -> &'static str {
        match self {
            Newline::CrLf => "\r\n",
            Newline::Lf => "\n",
        }
    }
}

/// A KeyValues document, such as a whole VMF file.
#[derive(Debug, Clone, Default)]
pub struct Document {
    /// Top level items in file order.
    pub items: Vec<Item>,
    /// Trivia after the last item, when it is not the canonical newline.
    pub(crate) trailing: Option<String>,
    pub(crate) newline: Newline,
    pub(crate) encoding: Encoding,
}

/// A key-value pair or a block.
#[derive(Debug, Clone)]
pub enum Item {
    /// `"key" "value"`
    KeyValue(KeyValue),
    /// `name { ... }`
    Block(Block),
}

/// A `"key" "value"` pair.
#[derive(Debug, Clone)]
pub struct KeyValue {
    /// The key, without quotes.
    pub key: String,
    /// The value, without quotes.
    pub value: String,
    pub(crate) format: Option<Box<KeyValueFormat>>,
}

/// A named block of items.
#[derive(Debug, Clone)]
pub struct Block {
    /// The block name, such as `solid` or `entity`.
    pub name: String,
    /// The items inside the block, in file order.
    pub items: Vec<Item>,
    pub(crate) format: Option<Box<BlockFormat>>,
}

/// Formatting of a key-value pair that differs from Hammer style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyValueFormat {
    pub(crate) leading: String,
    pub(crate) key_quoted: bool,
    pub(crate) between: String,
    pub(crate) value_quoted: bool,
}

/// Formatting of a block that differs from Hammer style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BlockFormat {
    pub(crate) leading: String,
    pub(crate) name_quoted: bool,
    pub(crate) before_open: String,
    pub(crate) before_close: String,
}

impl Document {
    /// An empty document that will be written with Hammer style formatting.
    pub fn new() -> Self {
        Self::default()
    }

    /// Line ending used for generated text.
    pub fn newline(&self) -> Newline {
        self.newline
    }

    /// Changes the line ending used for generated text. Stored formatting of
    /// parsed nodes is not touched.
    pub fn set_newline(&mut self, newline: Newline) {
        self.newline = newline;
    }

    /// Encoding the document was read with and will be written with.
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// Changes the encoding used when writing.
    pub fn set_encoding(&mut self, encoding: Encoding) {
        self.encoding = encoding;
    }

    /// Top level blocks.
    pub fn blocks(&self) -> impl Iterator<Item = &Block> {
        blocks(&self.items)
    }

    /// Top level blocks, mutable.
    pub fn blocks_mut(&mut self) -> impl Iterator<Item = &mut Block> {
        blocks_mut(&mut self.items)
    }

    /// Top level blocks with the given name, ignoring ASCII case.
    pub fn blocks_named(&self, name: &str) -> impl Iterator<Item = &Block> {
        blocks(&self.items).filter(move |block| block.is_named(name))
    }

    /// The first top level block with the given name, ignoring ASCII case.
    pub fn block(&self, name: &str) -> Option<&Block> {
        self.blocks_named(name).next()
    }

    /// The first top level block with the given name, mutable.
    pub fn block_mut(&mut self, name: &str) -> Option<&mut Block> {
        blocks_mut(&mut self.items).find(|block| block.is_named(name))
    }

    /// Appends a top level block.
    pub fn push_block(&mut self, block: Block) {
        self.items.push(Item::Block(block));
    }

    /// Whether both documents hold the same items, ignoring formatting,
    /// line endings and encoding.
    pub fn content_eq(&self, other: &Document) -> bool {
        items_content_eq(&self.items, &other.items)
    }

    /// Drops all stored formatting so the whole document is written in
    /// Hammer style.
    pub fn reset_format(&mut self) {
        self.trailing = None;
        for item in &mut self.items {
            item.reset_format();
        }
    }
}

impl Item {
    /// The block, if this item is one.
    pub fn as_block(&self) -> Option<&Block> {
        match self {
            Item::Block(block) => Some(block),
            Item::KeyValue(_) => None,
        }
    }

    /// The block, if this item is one, mutable.
    pub fn as_block_mut(&mut self) -> Option<&mut Block> {
        match self {
            Item::Block(block) => Some(block),
            Item::KeyValue(_) => None,
        }
    }

    /// The key-value pair, if this item is one.
    pub fn as_key_value(&self) -> Option<&KeyValue> {
        match self {
            Item::KeyValue(key_value) => Some(key_value),
            Item::Block(_) => None,
        }
    }

    /// The key-value pair, if this item is one, mutable.
    pub fn as_key_value_mut(&mut self) -> Option<&mut KeyValue> {
        match self {
            Item::KeyValue(key_value) => Some(key_value),
            Item::Block(_) => None,
        }
    }

    /// Whether both items are equal, ignoring formatting.
    pub fn content_eq(&self, other: &Item) -> bool {
        match (self, other) {
            (Item::KeyValue(a), Item::KeyValue(b)) => a.content_eq(b),
            (Item::Block(a), Item::Block(b)) => a.content_eq(b),
            _ => false,
        }
    }

    /// Drops stored formatting, recursively.
    pub fn reset_format(&mut self) {
        match self {
            Item::KeyValue(key_value) => key_value.format = None,
            Item::Block(block) => block.reset_format(),
        }
    }
}

impl From<KeyValue> for Item {
    fn from(key_value: KeyValue) -> Self {
        Item::KeyValue(key_value)
    }
}

impl From<Block> for Item {
    fn from(block: Block) -> Self {
        Item::Block(block)
    }
}

impl KeyValue {
    /// A new pair, written in Hammer style.
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            format: None,
        }
    }

    /// Whether the key matches, ignoring ASCII case like the engine does.
    pub fn is_key(&self, key: &str) -> bool {
        self.key.eq_ignore_ascii_case(key)
    }

    /// Whether key and value are equal, ignoring formatting.
    pub fn content_eq(&self, other: &KeyValue) -> bool {
        self.key == other.key && self.value == other.value
    }
}

impl Block {
    /// A new empty block, written in Hammer style.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            items: Vec::new(),
            format: None,
        }
    }

    /// Whether the block name matches, ignoring ASCII case.
    pub fn is_named(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    /// The value of the first pair with the given key, ignoring ASCII case.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.get_all(key).next()
    }

    /// The values of every pair with the given key, in order.
    pub fn get_all(&self, key: &str) -> impl Iterator<Item = &str> {
        self.key_values()
            .filter(move |key_value| key_value.is_key(key))
            .map(|key_value| key_value.value.as_str())
    }

    /// Sets the value of the first pair with the given key, keeping its
    /// position and formatting, or appends a new pair if there is none.
    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        let value = value.into();
        let existing = self.items.iter().position(|item| {
            item.as_key_value()
                .is_some_and(|key_value| key_value.is_key(key))
        });
        match existing.and_then(|index| self.items[index].as_key_value_mut()) {
            Some(key_value) => key_value.value = value,
            None => self.push_key_value(key, value),
        }
    }

    /// Appends a pair, even if the key already exists.
    pub fn push_key_value(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.items.push(Item::KeyValue(KeyValue::new(key, value)));
    }

    /// Appends a child block.
    pub fn push_block(&mut self, block: Block) {
        self.items.push(Item::Block(block));
    }

    /// Removes every pair with the given key and returns how many were
    /// removed.
    pub fn remove_key(&mut self, key: &str) -> usize {
        let before = self.items.len();
        self.items.retain(|item| match item {
            Item::KeyValue(key_value) => !key_value.is_key(key),
            Item::Block(_) => true,
        });
        before - self.items.len()
    }

    /// The pairs directly inside this block.
    pub fn key_values(&self) -> impl Iterator<Item = &KeyValue> {
        self.items.iter().filter_map(Item::as_key_value)
    }

    /// The pairs directly inside this block, mutable.
    pub fn key_values_mut(&mut self) -> impl Iterator<Item = &mut KeyValue> {
        self.items.iter_mut().filter_map(Item::as_key_value_mut)
    }

    /// The blocks directly inside this block.
    pub fn blocks(&self) -> impl Iterator<Item = &Block> {
        blocks(&self.items)
    }

    /// The blocks directly inside this block, mutable.
    pub fn blocks_mut(&mut self) -> impl Iterator<Item = &mut Block> {
        blocks_mut(&mut self.items)
    }

    /// Child blocks with the given name, ignoring ASCII case.
    pub fn blocks_named(&self, name: &str) -> impl Iterator<Item = &Block> {
        blocks(&self.items).filter(move |block| block.is_named(name))
    }

    /// The first child block with the given name, ignoring ASCII case.
    pub fn block(&self, name: &str) -> Option<&Block> {
        self.blocks_named(name).next()
    }

    /// The first child block with the given name, mutable.
    pub fn block_mut(&mut self, name: &str) -> Option<&mut Block> {
        blocks_mut(&mut self.items).find(|block| block.is_named(name))
    }

    /// Whether both blocks are equal, ignoring formatting.
    pub fn content_eq(&self, other: &Block) -> bool {
        self.name == other.name && items_content_eq(&self.items, &other.items)
    }

    /// Drops stored formatting, recursively.
    pub fn reset_format(&mut self) {
        self.format = None;
        for item in &mut self.items {
            item.reset_format();
        }
    }
}

fn blocks(items: &[Item]) -> impl Iterator<Item = &Block> {
    items.iter().filter_map(Item::as_block)
}

fn blocks_mut(items: &mut [Item]) -> impl Iterator<Item = &mut Block> {
    items.iter_mut().filter_map(Item::as_block_mut)
}

fn items_content_eq(a: &[Item], b: &[Item]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.content_eq(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Block {
        let mut block = Block::new("entity");
        block.push_key_value("id", "5");
        block.push_key_value("classname", "logic_relay");
        block.push_key_value("OnTrigger", "a");
        block.push_key_value("ontrigger", "b");
        block.push_block(Block::new("editor"));
        block
    }

    #[test]
    fn lookups_ignore_ascii_case_and_keep_duplicates() {
        let block = sample();
        assert_eq!(block.get("ClassName"), Some("logic_relay"));
        assert_eq!(block.get_all("ONTRIGGER").collect::<Vec<_>>(), ["a", "b"]);
        assert!(block.block("Editor").is_some());
        assert!(block.get("missing").is_none());
    }

    #[test]
    fn set_replaces_the_first_match_or_appends() {
        let mut block = sample();
        block.set("ontrigger", "c");
        assert_eq!(block.get_all("ontrigger").collect::<Vec<_>>(), ["c", "b"]);
        block.set("targetname", "relay");
        assert_eq!(block.get("targetname"), Some("relay"));
        assert!(matches!(block.items.last(), Some(Item::KeyValue(_))));
    }

    #[test]
    fn remove_key_removes_all_matches() {
        let mut block = sample();
        assert_eq!(block.remove_key("OnTrigger"), 2);
        assert_eq!(block.items.len(), 3);
    }

    #[test]
    fn content_eq_ignores_formatting_only() {
        let a = sample();
        let mut b = sample();
        b.format = Some(Box::new(BlockFormat {
            leading: "\n".into(),
            name_quoted: true,
            before_open: " ".into(),
            before_close: " ".into(),
        }));
        assert!(a.content_eq(&b));
        b.set("classname", "logic_auto");
        assert!(!a.content_eq(&b));
    }
}
