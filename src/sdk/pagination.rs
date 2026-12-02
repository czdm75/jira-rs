use std::collections::HashSet;

use serde::Deserialize;

use crate::api::types::{IssueBean, PageBeanProject, Project, SearchAndReconcileResults};

use super::Error;

pub(super) async fn collect_issues(
    mut fetch: impl AsyncFnMut(Option<&str>) -> Result<SearchAndReconcileResults, Error>,
) -> Result<Vec<IssueBean>, Error> {
    collect_cursor(async |token| {
        let page = fetch(token).await?;
        Ok((page.issues, page.is_last, page.next_page_token))
    })
    .await
}

pub(super) async fn collect_cursor<T>(
    mut fetch: impl AsyncFnMut(Option<&str>) -> Result<(Vec<T>, Option<bool>, Option<String>), Error>,
) -> Result<Vec<T>, Error> {
    let mut items = Vec::new();
    let mut token = None;
    let mut seen_tokens = HashSet::new();

    loop {
        let (issues, is_last, next_page_token) = fetch(token.as_deref()).await?;
        items.extend(issues);
        if is_last == Some(true) {
            return Ok(items);
        }

        let Some(next) = next_page_token.filter(|value| !value.is_empty()) else {
            if is_last == Some(false) {
                return Err("Jira omitted the cursor for the next page".into());
            }
            return Ok(items);
        };
        if !seen_tokens.insert(next.clone()) {
            return Err("Jira repeated a pagination cursor".into());
        }
        token = Some(next);
    }
}

pub(super) async fn collect_projects(
    mut fetch: impl AsyncFnMut(i64) -> Result<PageBeanProject, Error>,
) -> Result<Vec<Project>, Error> {
    collect_offset(async |start_at| {
        let page = fetch(start_at).await?;
        Ok(OffsetPage {
            start_at: Some(page.start_at),
            is_last: page.is_last,
            total: page.total,
            values: page.values,
        })
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OffsetPage<T> {
    pub(super) start_at: Option<i64>,
    pub(super) is_last: Option<bool>,
    pub(super) total: Option<i64>,
    pub(super) values: Vec<T>,
}

pub(super) async fn collect_offset<T>(
    mut fetch: impl AsyncFnMut(i64) -> Result<OffsetPage<T>, Error>,
) -> Result<Vec<T>, Error> {
    let mut items = Vec::new();
    let mut start_at = 0;

    loop {
        let page = fetch(start_at).await?;
        if page.values.is_empty() {
            return Ok(items);
        }

        if let Some(offset) = page.start_at
            && offset != start_at
        {
            return Err(format!(
                "Jira returned page offset {offset} for requested offset {start_at}"
            )
            .into());
        }

        start_at = start_at
            .checked_add(i64::try_from(page.values.len())?)
            .ok_or("Jira pagination offset overflowed")?;
        items.extend(page.values);

        if page
            .is_last
            .unwrap_or_else(|| page.total.is_some_and(|total| start_at >= total))
        {
            return Ok(items);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn follows_cursor_through_empty_pages_and_reads_id_only_issues() {
        let mut pages = [
            (
                None,
                r#"{"issues":[],"isLast":false,"nextPageToken":"next"}"#,
            ),
            (
                Some("next"),
                r#"{"issues":[{"id":"10001"}],"nextPageToken":"last"}"#,
            ),
            (
                Some("last"),
                r#"{"issues":[{"id":"10002","key":"EX-2"}],"isLast":true}"#,
            ),
        ]
        .into_iter();
        let issues = collect_issues(async |token| {
            let (expected, response) = pages.next().unwrap();
            assert_eq!(token, expected);
            Ok(serde_json::from_str(response)?)
        })
        .await
        .unwrap();
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].id, "10001");
        assert!(issues[0].key.is_none());
        assert_eq!(issues[1].key.as_deref(), Some("EX-2"));
    }

    #[tokio::test]
    async fn rejects_repeated_or_missing_cursors() {
        for (body, message) in [
            (r#"{"issues":[],"nextPageToken":"same"}"#, "repeated"),
            (r#"{"issues":[],"isLast":false}"#, "omitted"),
        ] {
            let error = collect_issues(async |_| Ok(serde_json::from_str(body)?))
                .await
                .unwrap_err();
            assert!(error.to_string().contains(message));
        }
    }

    #[tokio::test]
    async fn advances_by_returned_items_and_stops_at_last_page() {
        let mut pages = [
            (0, r#"{"startAt":0,"maxResults":50,"isLast":false,"total":2,"values":[{"id":"1","key":"A","name":"A"},{"id":"2","key":"B","name":"B"}]}"#),
            (2, r#"{"startAt":2,"isLast":true,"values":[{"id":"3","key":"C","name":"C"}]}"#),
        ].into_iter();
        let projects = collect_projects(async |start_at| {
            let (expected, response) = pages.next().unwrap();
            assert_eq!(start_at, expected);
            Ok(serde_json::from_str(response)?)
        })
        .await
        .unwrap();
        assert_eq!(
            projects
                .into_iter()
                .map(|project| project.id)
                .collect::<Vec<_>>(),
            ["1", "2", "3"]
        );
    }

    #[tokio::test]
    async fn accepts_empty_page_without_completion_metadata() {
        let projects = collect_projects(async |start_at| {
            assert_eq!(start_at, 0);
            Ok(serde_json::from_str(r#"{"startAt":0,"values":[]}"#)?)
        })
        .await
        .unwrap();
        assert!(projects.is_empty());
    }
}
