use std::{
    borrow::Cow,
    collections::BTreeMap,
    io::{self, Write},
};

use comfy_table::Table;
use jira_rs::sdk::Error;
use serde_json::{Map, Value};

use crate::output::Output;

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
                write_tabular(writer, self, headers, cells)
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
) -> Result<(), Error> {
    match renderer {
        Renderer::Table => {
            let mut table = Table::new();
            table.set_header(headers);
            for row in rows {
                table.add_row(row);
            }
            writeln!(writer, "{table}")?;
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
    fn applies_escaped_pointers_and_array_indices_in_each_format() {
        let output = Output {
            value: json!({
                "a/b": { "~key": "selected", "other": "omit" },
                "items": [{ "name": "omit" }, { "name": "second", "other": "omit" }],
            }),
            fields: ["/a~1b/~0key", "/items/1/name"].map(str::to_owned).to_vec(),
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
