use std::{
    borrow::Cow,
    collections::BTreeMap,
    io::{self, Write},
};

use comfy_table::{Table, TableComponent, presets::NOTHING};
use jira_rs::sdk::Error;
use serde_json::{Map, Value};
use unicode_segmentation::UnicodeSegmentation;

use crate::output::Output;

const TABLE_CELL_CHARACTERS: usize = 60;

#[derive(Clone, Copy)]
pub(crate) enum Renderer {
    Json,
    Table,
    Csv,
}

impl Renderer {
    pub(crate) fn print(self, output: &Output) -> Result<(), Error> {
        self.render(&mut io::stdout().lock(), output)
    }

    pub(crate) fn render(self, writer: &mut impl Write, output: &Output) -> Result<(), Error> {
        match self {
            Self::Json => {
                let value = match output.row_value() {
                    Value::Array(rows) => Value::Array(
                        rows.iter()
                            .map(|row| project(row, &output.fields))
                            .collect(),
                    ),
                    row => project(row, &output.fields),
                };
                if let Some(key) = output.collection {
                    let mut response: Map<_, _> = response_metadata(output)
                        .map(|(key, value)| (key.clone(), value.clone()))
                        .collect();
                    response.insert(key.into(), value);
                    write_json(writer, &Value::Object(response))
                } else {
                    write_json(writer, &value)
                }
            }
            Self::Table | Self::Csv => {
                let mut headers: Vec<_> = output
                    .fields
                    .iter()
                    .map(|pointer| {
                        if matches!(self, Self::Table)
                            && let Some((_, alias)) = output
                                .table_aliases
                                .iter()
                                .find(|(field, _)| field == pointer)
                        {
                            return (*alias).to_owned();
                        }
                        pointer
                            .split('/')
                            .skip(1)
                            .map(decode_token)
                            .collect::<Vec<_>>()
                            .join(".")
                    })
                    .collect();
                let metadata: BTreeMap<_, _> = response_metadata(output).collect();
                let metadata = if metadata.is_empty() {
                    None
                } else {
                    headers.push("response metadata".into());
                    Some(serde_json::to_string(&metadata)?)
                };

                let rows = output.rows();
                let rows = rows
                    .iter()
                    .chain((rows.is_empty() && metadata.is_some()).then_some(&Value::Null));
                let cells = rows.map(|row| {
                    output
                        .fields
                        .iter()
                        .map(move |pointer| cell_text(row.pointer(pointer), output.full))
                        .chain(metadata.iter().map(|text| Cow::Borrowed(text.as_str())))
                });
                write_tabular(writer, self, headers, cells, output)
            }
        }
    }
}

fn response_metadata(output: &Output) -> impl Iterator<Item = (&String, &Value)> {
    let collection = output.collection.filter(|_| output.full);
    output
        .value
        .as_object()
        .into_iter()
        .flatten()
        .filter(move |(field, _)| collection.is_some_and(|key| field.as_str() != key))
}

fn project(source: &Value, fields: &[String]) -> Value {
    let mut selected = empty_projection(source);
    for pointer in fields {
        select(&mut selected, source, pointer);
    }
    selected
}

fn empty_projection(source: &Value) -> Value {
    match source {
        Value::Object(_) => Value::Object(Map::new()),
        Value::Array(_) => Value::Array(Vec::new()),
        _ => Value::Null,
    }
}

fn select(target: &mut Value, source: &Value, pointer: &str) {
    if pointer.is_empty() || source.is_null() {
        *target = source.clone();
        return;
    }
    let Some(path) = pointer.strip_prefix('/') else {
        return;
    };
    let end = path.find('/').map_or(pointer.len(), |index| index + 1);
    let (head, rest) = pointer.split_at(end);
    let Some(child) = source.pointer(head) else {
        return;
    };

    match target {
        Value::Object(object) => {
            let value = object
                .entry(decode_token(&head[1..]))
                .or_insert_with(|| empty_projection(child));
            select(value, child, rest);
        }
        Value::Array(items) => {
            // The lookup above has already validated the array index.
            let index = head[1..].parse::<usize>().unwrap();
            if items.len() <= index {
                items.resize(index + 1, Value::Null);
            }
            if items[index].is_null() {
                items[index] = empty_projection(child);
            }
            select(&mut items[index], child, rest);
        }
        _ => {}
    }
}

fn decode_token(token: &str) -> String {
    token.replace("~1", "/").replace("~0", "~")
}

fn cell_text(value: Option<&Value>, full: bool) -> Cow<'_, str> {
    match value {
        None => Cow::Borrowed(""),
        Some(Value::Null) => Cow::Borrowed(if full { "null" } else { "" }),
        Some(Value::String(text)) => Cow::Borrowed(text),
        Some(value) => Cow::Owned(value.to_string()),
    }
}

fn table_cell(text: Cow<'_, str>, truncate: bool) -> Cow<'_, str> {
    let whitespace = ['\r', '\n', '\t', '\u{2028}', '\u{2029}'];
    let text = if text.contains(whitespace) {
        Cow::Owned(text.replace("\r\n", " ").replace(whitespace, " "))
    } else {
        text
    };
    if !truncate {
        return text;
    }
    match text.grapheme_indices(true).nth(TABLE_CELL_CHARACTERS) {
        Some((end, _)) => Cow::Owned(format!("{}…", &text[..end])),
        None => text,
    }
}

fn write_json(writer: &mut impl Write, value: &Value) -> Result<(), Error> {
    serde_json::to_writer_pretty(&mut *writer, value)?;
    writeln!(writer)?;
    writer.flush()?;
    Ok(())
}

fn write_tabular<'a>(
    writer: &mut impl Write,
    renderer: Renderer,
    headers: Vec<String>,
    rows: impl Iterator<Item = impl Iterator<Item = Cow<'a, str>>>,
    output: &Output,
) -> Result<(), Error> {
    match renderer {
        Renderer::Table => {
            let mut table = Table::new();
            table
                .load_preset(NOTHING)
                .set_style(TableComponent::HeaderLines, '-')
                .set_style(TableComponent::VerticalLines, ' ')
                .set_header(
                    headers
                        .into_iter()
                        .map(|text| table_cell(Cow::Owned(text), true)),
                );
            for column in table.column_iter_mut() {
                column.set_padding((0, 0));
            }
            for row in rows {
                table.add_row(row.enumerate().map(|(index, text)| {
                    let truncate = output.fields.get(index).is_none_or(|field| {
                        !output.table_untruncated_fields.contains(&field.as_str())
                    });
                    table_cell(text, truncate)
                }));
            }
            writeln!(writer, "{}", table.trim_fmt())?;
            writer.flush()?;
        }
        Renderer::Csv => {
            let mut csv = csv::Writer::from_writer(writer);
            csv.write_record(headers)?;
            for row in rows {
                csv.write_record(row.map(Cow::into_owned))?;
            }
            csv.flush()?;
        }
        Renderer::Json => unreachable!(),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn table_truncates_long_text_without_wrapping_or_splitting_characters() {
        let prefix = format!("{}\r\n{}", "界".repeat(30), "👩‍💻".repeat(29));
        let text = format!("{prefix}tail");
        let output = Output {
            value: json!([{ "details": &text }, { "details": &prefix }]),
            fields: vec!["/details".into()],
            table_aliases: &[("/details", "Details")],
            table_untruncated_fields: &[],
            collection: None,
            full: false,
        };

        let mut bytes = Vec::new();
        Renderer::Table.render(&mut bytes, &output).unwrap();
        let table = String::from_utf8(bytes).unwrap();
        let lines: Vec<_> = table.lines().collect();
        let single_line = prefix.replace("\r\n", " ");
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], "Details");
        assert!(lines[1].starts_with('-') && lines[1].chars().all(|c| c == '-'));
        assert_eq!(lines[2], format!("{single_line}…"));
        assert_eq!(lines[3], single_line);

        let mut csv = Vec::new();
        Renderer::Csv.render(&mut csv, &output).unwrap();
        assert_eq!(
            String::from_utf8(csv).unwrap(),
            format!("details\n\"{text}\"\n\"{prefix}\"\n")
        );
    }

    #[test]
    fn applies_escaped_pointers_and_array_indices_in_each_format() {
        let output = Output {
            value: json!({
                "a/b": { "~key": "selected", "other": "omit" },
                "items": [{ "name": "omit" }, { "name": "second", "other": "omit" }],
            }),
            fields: ["/a~1b/~0key", "/items/1/name"].map(str::to_owned).to_vec(),
            table_aliases: &[],
            table_untruncated_fields: &[],
            collection: None,
            full: false,
        };
        let mut bytes = Vec::new();
        Renderer::Json.render(&mut bytes, &output).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap(),
            json!({"a/b": {"~key": "selected"}, "items": [null, {"name": "second"}]})
        );

        bytes.clear();
        Renderer::Csv.render(&mut bytes, &output).unwrap();
        assert_eq!(bytes, b"a/b.~key,items.1.name\nselected,second\n");

        bytes.clear();
        Renderer::Table.render(&mut bytes, &output).unwrap();
        let table = String::from_utf8(bytes).unwrap();
        assert!(table.contains("a/b.~key"));
        assert!(table.contains("second"));
        assert!(!table.contains("omit"));
    }
}
