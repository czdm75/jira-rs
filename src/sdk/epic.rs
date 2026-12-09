use progenitor_client::{ClientInfo, encode_path};
use serde_json::{Value, json};

use crate::api::{
    self,
    types::{FieldUpdateOperation, IssueBean, IssueUpdateDetails},
};

use super::{Error, JiraClient};

const EPIC_LEVEL: i64 = 1;

impl JiraClient {
    /// List issues at the epic hierarchy level in the project.
    pub async fn list_project_epics(
        &self,
        project_id_or_key: &str,
    ) -> Result<Vec<IssueBean>, Error> {
        let project = serde_json::to_string(project_id_or_key)?;
        self.search_issues(&format!(
            "project = {project} AND hierarchyLevel = {EPIC_LEVEL} ORDER BY key ASC"
        ))
        .await
    }

    /// List the visible direct children of an epic across projects.
    pub async fn list_epic_issues(&self, epic_id_or_key: &str) -> Result<Vec<IssueBean>, Error> {
        let id = self.get_epic_id(epic_id_or_key).await?;
        let id = serde_json::to_string(&id)?;
        self.search_issues(&format!("parent = {id} ORDER BY key ASC"))
            .await
    }

    /// Identify the issue's direct epic parent, if present, by key or ID.
    pub async fn get_issue_epic(&self, issue_id_or_key: &str) -> Result<Option<String>, Error> {
        let issue = self.get_issue_field(issue_id_or_key, "parent").await?;
        let Some(parent) = issue
            .fields
            .get("parent")
            .filter(|parent| !parent.is_null())
        else {
            return Ok(None);
        };
        let identifier = parent["key"]
            .as_str()
            .or_else(|| parent["id"].as_str())
            .ok_or("Jira returned a parent without a key or ID")?;
        let level = match parent
            .pointer("/fields/issuetype/hierarchyLevel")
            .and_then(Value::as_i64)
        {
            Some(level) => level,
            None => {
                let parent_issue = self.get_issue_field(identifier, "issuetype").await?;
                hierarchy_level(&parent_issue)?
            }
        };
        Ok((level == EPIC_LEVEL).then(|| identifier.to_owned()))
    }

    /// Set or clear an issue's epic. Dry runs return the planned edit without sending it.
    pub async fn update_issue_epic(
        &self,
        issue_id_or_key: &str,
        epic_id_or_key: Option<&str>,
        dry_run: bool,
    ) -> Result<Option<Value>, Error> {
        let body = if let Some(epic_id_or_key) = epic_id_or_key {
            let epic_id = self.get_epic_id(epic_id_or_key).await?;
            epic_update(Some(&epic_id))
        } else {
            if self.get_issue_epic(issue_id_or_key).await?.is_none() {
                return Ok(None);
            }
            epic_update(None)
        };

        if dry_run {
            return Ok(Some(json!({
                "method": "PUT",
                "url": format!(
                    "{}/rest/api/3/issue/{}",
                    self.api.baseurl(),
                    encode_path(issue_id_or_key),
                ),
                "headers": {
                    "Content-Type": "application/json",
                    "api-version": api::Client::api_version(),
                },
                "body": body,
            })));
        }

        self.api
            .edit_issue()
            .issue_id_or_key(issue_id_or_key)
            .body(body)
            .send()
            .await?;
        Ok(None)
    }

    async fn get_issue_field(&self, id_or_key: &str, field: &str) -> Result<IssueBean, Error> {
        Ok(self
            .api
            .get_issue()
            .issue_id_or_key(id_or_key)
            .fields(vec![field.to_owned()])
            .send()
            .await?
            .into_inner())
    }

    /// Resolve an epic key or ID to its Jira issue ID.
    pub async fn get_epic_id(&self, id_or_key: &str) -> Result<String, Error> {
        let issue = self.get_issue_field(id_or_key, "issuetype").await?;
        if hierarchy_level(&issue)? != EPIC_LEVEL {
            return Err(format!("Issue {id_or_key} is not an epic").into());
        }
        Ok(issue.id)
    }
}

fn hierarchy_level(issue: &IssueBean) -> Result<i64, Error> {
    issue
        .fields
        .get("issuetype")
        .and_then(|issue_type| issue_type["hierarchyLevel"].as_i64())
        .ok_or_else(|| {
            let identifier = issue.key.as_deref().unwrap_or(&issue.id);
            format!("Jira omitted the issue type hierarchy level for {identifier}").into()
        })
}

fn epic_update(epic_id: Option<&str>) -> IssueUpdateDetails {
    let mut body = IssueUpdateDetails::default();
    if let Some(id) = epic_id {
        body.fields.insert("parent".into(), json!({"id": id}));
    } else {
        body.update.insert(
            "parent".into(),
            vec![FieldUpdateOperation {
                set: Some(json!({"none": true})),
                ..FieldUpdateOperation::default()
            }],
        );
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_parent_assignment_and_removal_as_distinct_edits() {
        assert_eq!(
            serde_json::to_value(epic_update(Some("10001"))).unwrap(),
            json!({"fields": {"parent": {"id": "10001"}}}),
        );
        assert_eq!(
            serde_json::to_value(epic_update(None)).unwrap(),
            json!({"update": {"parent": [{"set": {"none": true}}]}}),
        );
    }

    #[test]
    fn classifies_issue_types_by_hierarchy_level() {
        let epic = serde_json::from_value(json!({
            "id": "10001",
            "fields": {"issuetype": {"name": "Feature", "hierarchyLevel": 1}}
        }))
        .unwrap();
        assert_eq!(hierarchy_level(&epic).unwrap(), EPIC_LEVEL);

        let missing_type = serde_json::from_value(json!({"id": "10002"})).unwrap();
        assert!(hierarchy_level(&missing_type).is_err());
    }
}
