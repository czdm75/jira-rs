use std::slice;

use serde_json::Value;

pub(crate) struct Output {
    pub(crate) value: Value,
    /// JSON Pointers relative to each row, in display order.
    pub(crate) fields: Vec<String>,
    /// Table column aliases keyed by JSON Pointer.
    pub(crate) table_aliases: &'static [(&'static str, &'static str)],
    /// Fields that should be readable in full in the table.
    pub(crate) table_untruncated_fields: &'static [&'static str],
    /// Top-level key containing rows when a response wraps an array.
    pub(crate) collection: Option<&'static str>,
    /// Preserve response metadata and distinguish explicit nulls in tabular output.
    pub(crate) full: bool,
}

impl Output {
    pub(crate) fn row_value(&self) -> &Value {
        match self.collection {
            Some(key) => &self.value[key],
            None => &self.value,
        }
    }

    pub(crate) fn rows(&self) -> &[Value] {
        let value = self.row_value();
        match value {
            Value::Array(rows) => rows,
            row => slice::from_ref(row),
        }
    }
}
