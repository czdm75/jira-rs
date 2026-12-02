use std::collections::BTreeSet;

use jira_rs::{
    api::types::{IssueBean, Project, Transitions, User},
    sdk::Error,
};
use serde_json::{Value, to_value};

use crate::{output::Output, renderer::Renderer};

const USER_FIELDS: &[&str] = &["/accountId", "/displayName", "/emailAddress", "/active"];
const PROJECT_FIELDS: &[&str] = &["/id", "/key", "/name", "/projectTypeKey"];
const TRANSITION_FIELDS: &[&str] = &["/id", "/name", "/to/name"];
const CHECKED_TRANSITION_FIELDS: &[&str] = &[
    "/issue",
    "/to",
    "/result",
    "/transition/id",
    "/transition/name",
    "/transition/global",
];
const TRANSITION_REQUEST_FIELDS: &[&str] = &[
    "/request/method",
    "/request/url",
    "/request/headers",
    "/request/body",
];
const BOARD_FIELDS: &[&str] = &["/id", "/name", "/type", "/location/projectKey"];
const EPIC_FIELDS: &[&str] = &["/id", "/key", "/name", "/summary", "/done"];
const SPRINT_FIELDS: &[&str] = &["/id", "/name", "/state", "/startDate", "/endDate", "/goal"];
const ISSUE_FIELDS: &[&str] = &[
    "/id",
    "/key",
    "/fields/summary",
    "/fields/status/name",
    "/fields/assignee/displayName",
    "/fields/issuetype/name",
    "/fields/priority/name",
];

pub(super) enum Records {
    User(User),
    Project(Box<Project>),
    Projects(Vec<Project>),
    Issue(IssueBean),
    Issues(Vec<IssueBean>),
    Transitions(Transitions),
    CheckedTransition(Value),
    Boards(Value),
    Epics(Vec<Value>),
    BoardProjects(Value),
    Sprints(Value),
    SoftwareIssue(Value),
}

pub(super) struct FormattingOptions<'a> {
    pub(super) renderer: Renderer,
    pub(super) full: bool,
    pub(super) fields: &'a [String],
}

impl FormattingOptions<'_> {
    pub(super) fn print(&self, records: &Records) -> Result<(), Error> {
        self.renderer.print(&self.output(records)?)
    }

    fn output(&self, records: &Records) -> Result<Output, Error> {
        let (value, default_fields, collection) = match records {
            Records::User(user) => (to_value(user)?, USER_FIELDS, None),
            Records::Project(project) => (to_value(project)?, PROJECT_FIELDS, None),
            Records::Projects(projects) => (to_value(projects)?, PROJECT_FIELDS, None),
            Records::Issue(issue) => (to_value(issue)?, ISSUE_FIELDS, None),
            Records::Issues(issues) => (to_value(issues)?, ISSUE_FIELDS, None),
            Records::Boards(boards) => (boards.clone(), BOARD_FIELDS, None),
            Records::Epics(epics) => (to_value(epics)?, EPIC_FIELDS, None),
            Records::BoardProjects(projects) => (
                projects.clone(),
                PROJECT_FIELDS,
                projects
                    .get("values")
                    .and_then(Value::as_array)
                    .map(|_| "values"),
            ),
            Records::Sprints(sprints) => (sprints.clone(), SPRINT_FIELDS, None),
            Records::SoftwareIssue(issue) => (issue.clone(), ISSUE_FIELDS, None),
            Records::CheckedTransition(result) => (result.clone(), CHECKED_TRANSITION_FIELDS, None),
            Records::Transitions(transitions) => (
                to_value(transitions)?,
                TRANSITION_FIELDS,
                Some("transitions"),
            ),
        };
        let issue = matches!(
            records,
            Records::Issue(_) | Records::Issues(_) | Records::SoftwareIssue(_)
        );
        let mut output = Output {
            value,
            fields: default_fields
                .iter()
                .map(|path| (*path).to_owned())
                .collect(),
            collection,
            full: self.full,
        };
        if matches!(records, Records::SoftwareIssue(_)) {
            output.fields.extend(
                [
                    "/fields/sprint/name",
                    "/fields/epic/name",
                    "/fields/flagged",
                ]
                .map(str::to_owned),
            );
        }
        if matches!(records, Records::CheckedTransition(result) if result.get("request").is_some())
        {
            output.fields.extend(
                TRANSITION_REQUEST_FIELDS
                    .iter()
                    .map(|path| (*path).to_owned()),
            );
        }
        let rows = output.rows();
        if self.full && !rows.is_empty() {
            let mut fields = BTreeSet::new();
            for row in rows.iter().filter_map(Value::as_object) {
                for (key, value) in row {
                    if issue
                        && key == "fields"
                        && let Some(issue_fields) = value.as_object().filter(|map| !map.is_empty())
                    {
                        fields.extend(issue_fields.keys().map(|key| field_pointer("/fields", key)));
                    } else {
                        fields.insert(field_pointer("", key));
                    }
                }
            }
            output.fields = fields.into_iter().collect();
        } else if !self.full && issue && !self.fields.is_empty() {
            output
                .fields
                .retain(|path| matches!(path.as_str(), "/id" | "/key"));
            let mut seen = BTreeSet::new();
            output.fields.extend(
                self.fields
                    .iter()
                    .filter(|key| !matches!(key.as_str(), "id" | "key") && seen.insert(*key))
                    .map(|key| field_pointer("/fields", key)),
            );
        }
        Ok(output)
    }
}

fn field_pointer(parent: &str, key: &str) -> String {
    let key = key.replace('~', "~0").replace('/', "~1");
    format!("{parent}/{key}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::Renderer;
    use serde::de::DeserializeOwned;
    use serde_json::json;

    fn fixture<T: DeserializeOwned>(value: &Value) -> T {
        serde_json::from_value(value.clone()).unwrap()
    }

    #[test]
    fn builds_escaped_pointers_for_custom_fields_across_rows() {
        let value = json!([
            {"id": "1", "fields": {"custom/field": 1}},
            {"id": "2", "fields": {"custom~field": 2}, "self": "url"}
        ]);
        let fields = ["custom/field", "custom~field"].map(str::to_owned);
        let records = Records::Issues(fixture(&value));
        let mut formatting = FormattingOptions {
            renderer: Renderer::Json,
            full: false,
            fields: &fields,
        };
        let compact = formatting.output(&records).unwrap();
        assert_eq!(compact.value, value);
        assert_eq!(
            compact.fields,
            [
                "/id",
                "/key",
                "/fields/custom~1field",
                "/fields/custom~0field"
            ]
        );
        formatting.full = true;
        let full = formatting.output(&records).unwrap();
        assert_eq!(
            full.fields,
            [
                "/fields/custom~0field",
                "/fields/custom~1field",
                "/id",
                "/self"
            ]
        );
    }

    fn render(renderer: Renderer, full: bool, records: &Records) -> String {
        render_with_fields(renderer, full, records, &[])
    }

    fn render_with_fields(
        renderer: Renderer,
        full: bool,
        records: &Records,
        fields: &[String],
    ) -> String {
        let formatting = FormattingOptions {
            renderer,
            full,
            fields,
        };
        let output = formatting.output(records).unwrap();
        let mut bytes = Vec::new();
        renderer.render(&mut bytes, &output).unwrap();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn compact_formats_share_issue_fields_and_csv_preserves_quoted_text() {
        let summary = "修复, \"登录\"\n第二行";
        let issue = json!({
            "id": "1",
            "key": "EX-1",
            "self": "https://example.com/issue/1",
            "fields": {
                "summary": summary,
                "status": { "id": "2", "name": "Open" },
                "assignee": null,
                "description": "not selected"
            }
        });
        let records = Records::Issue(fixture(&issue));
        let json_output = render(Renderer::Json, false, &records);
        assert_eq!(
            serde_json::from_str::<Value>(&json_output).unwrap(),
            json!({
                "id": "1",
                "key": "EX-1",
                "fields": { "summary": summary, "status": { "name": "Open" }, "assignee": null }
            })
        );

        let csv_output = render(Renderer::Csv, false, &records);
        let mut csv = csv::Reader::from_reader(csv_output.as_bytes());
        assert!(
            csv.headers()
                .unwrap()
                .iter()
                .any(|field| field == "fields.status.name")
        );
        assert_eq!(
            csv.records()
                .next()
                .unwrap()
                .unwrap()
                .iter()
                .collect::<Vec<_>>(),
            ["1", "EX-1", summary, "Open", "", "", ""]
        );

        let table = render(Renderer::Table, false, &records);
        assert!(table.contains("fields.status.name"));
        assert!(table.contains("第二行"));
        assert!(!table.contains("description"));
    }

    #[test]
    fn full_formats_include_fields_from_every_result() {
        let issues = json!([
            { "id": "1", "fields": { "description": {"type": "doc"} } },
            { "id": "2", "self": "https://example.com/issue/2", "fields": { "customfield_1": 42 } }
        ]);
        let records = Records::Issues(fixture(&issues));
        let json_output = render(Renderer::Json, true, &records);
        assert_eq!(serde_json::from_str::<Value>(&json_output).unwrap(), issues);

        let csv_output = render(Renderer::Csv, true, &records);
        let mut csv = csv::Reader::from_reader(csv_output.as_bytes());
        assert_eq!(
            csv.headers().unwrap(),
            &["fields.customfield_1", "fields.description", "id", "self"][..]
        );
        let rows: Vec<_> = csv.records().map(Result::unwrap).collect();
        assert_eq!(&rows[0], &["", r#"{"type":"doc"}"#, "1", ""][..]);
        assert_eq!(
            &rows[1],
            &["42", "", "2", "https://example.com/issue/2"][..]
        );

        let table = render(Renderer::Table, true, &records);
        assert!(table.contains("fields.customfield_1"));
        assert!(table.contains(r#"{"type":"doc"}"#));
    }

    #[test]
    fn explicit_search_fields_only_change_output_projection() {
        let issues = json!([
            { "id": "1" },
            { "id": "2", "fields": { "customfield_1": [1, 2], "summary": "Complete entity" }, "expand": "schema" }
        ]);
        let fields = ["customfield_1".to_owned()];
        let records = Records::Issues(fixture(&issues));
        let compact = render_with_fields(Renderer::Json, false, &records, &fields);
        assert_eq!(
            serde_json::from_str::<Value>(&compact).unwrap(),
            json!([{ "id": "1" }, { "id": "2", "fields": { "customfield_1": [1, 2] } }])
        );
        let csv_output = render_with_fields(Renderer::Csv, false, &records, &fields);
        let mut csv = csv::Reader::from_reader(csv_output.as_bytes());
        assert_eq!(
            csv.headers().unwrap(),
            &["id", "key", "fields.customfield_1"][..]
        );
        let rows: Vec<_> = csv.records().map(Result::unwrap).collect();
        assert_eq!(&rows[0], &["1", "", ""][..]);
        assert_eq!(&rows[1], &["2", "", "[1,2]"][..]);
        let full = render_with_fields(Renderer::Json, true, &records, &fields);
        assert_eq!(serde_json::from_str::<Value>(&full).unwrap(), issues);
    }

    #[test]
    fn avatars_are_preserved_in_data_and_appear_only_in_full_default_output() {
        let project = json!({
            "id": "1", "key": "EX", "name": "Example",
            "avatarUrls": {"48x48": "project-avatar"}
        });
        let records = [
            Records::User(fixture(&json!({
                "accountId": "1", "avatarUrls": {"48x48": "user-avatar"}
            }))),
            Records::Project(fixture(&project)),
            Records::Projects(fixture(&json!([project]))),
            Records::Issues(fixture(&json!([{"id": "1", "key": "EX-1", "fields": {
                "assignee": {"displayName": "A", "avatarUrls": {"48x48": "assignee-avatar"}}
            }}]))),
        ];
        for records in &records {
            for renderer in [Renderer::Json, Renderer::Table, Renderer::Csv] {
                assert!(!render(renderer, false, records).contains("avatar"));
                assert!(render(renderer, true, records).contains("avatar"));
            }
        }
    }

    #[test]
    fn preserves_empty_transitions_and_includes_metadata_in_full_output() {
        let transitions = json!({ "transitions": [], "expand": "transitions" });
        let records = Records::Transitions(fixture(&transitions));
        let compact = render(Renderer::Json, false, &records);
        assert_eq!(
            serde_json::from_str::<Value>(&compact).unwrap(),
            json!({"transitions": []})
        );
        let full = render(Renderer::Json, true, &records);
        assert_eq!(serde_json::from_str::<Value>(&full).unwrap(), transitions);
        let csv_output = render(Renderer::Csv, true, &records);
        let mut csv = csv::Reader::from_reader(csv_output.as_bytes());
        let row = csv.records().next().unwrap().unwrap();
        assert_eq!(&row[3], r#"{"expand":"transitions"}"#);
    }

    #[test]
    fn projects_full_renders_projects_inside_the_response() {
        let response = json!({
            "startAt": 0,
            "isLast": true,
            "values": [{"id": "1", "key": "EX", "name": "Example", "simplified": false}]
        });
        let records = Records::BoardProjects(response.clone());
        let compact = render(Renderer::Json, false, &records);
        assert_eq!(
            serde_json::from_str::<Value>(&compact).unwrap(),
            json!({"values": [{"id": "1", "key": "EX", "name": "Example"}]})
        );
        let full = render(Renderer::Json, true, &records);
        assert_eq!(serde_json::from_str::<Value>(&full).unwrap(), response);
    }
}
