use serde_json::Value;

use crate::api::software::types::{GetAllBoardsResponseValuesItem, GetBoardResponse, IssueBean};

use super::{
    Error, JiraClient,
    pagination::{OffsetPage, collect_cursor, collect_offset},
};

/// The board or sprint context used to list Jira Software issues.
pub enum SoftwareIssueScope {
    Backlog(i64),
    Board(i64),
    BoardEpic { board_id: i64, epic_id: i64 },
    BoardSprint { board_id: i64, sprint_id: i64 },
    Sprint(i64),
}

impl JiraClient {
    pub async fn list_boards(
        &self,
        name: Option<&str>,
        project: Option<&str>,
    ) -> Result<Vec<GetAllBoardsResponseValuesItem>, Error> {
        collect_offset(async |start_at| {
            let page = self
                .software_api()
                .get_all_boards(
                    None,
                    None,
                    None,
                    None,
                    None,
                    name,
                    None,
                    None,
                    project,
                    None,
                    None,
                    Some(start_at),
                    None,
                )
                .await?
                .into_inner();
            Ok(OffsetPage {
                start_at: page.start_at,
                is_last: page.is_last,
                total: page.total,
                values: page.values,
            })
        })
        .await
    }

    pub async fn get_board(&self, board_id: i64) -> Result<GetBoardResponse, Error> {
        Ok(self.software_api().get_board(board_id).await?.into_inner())
    }

    pub async fn list_board_epics(&self, board_id: i64) -> Result<Vec<Value>, Error> {
        collect_offset(async |start_at| {
            let page = self
                .software_api()
                .get_epics(board_id, None, None, Some(start_at))
                .await?;
            Ok(serde_json::from_value(page.into_inner())?)
        })
        .await
    }

    pub async fn list_board_projects(&self, board_id: i64) -> Result<Vec<Value>, Error> {
        collect_offset(async |start_at| {
            let page = self
                .software_api()
                .get_projects(board_id, None, Some(start_at))
                .await?;
            Ok(serde_json::from_value(page.into_inner())?)
        })
        .await
    }

    /// Retrieve the projects statically referenced by the board filter.
    pub async fn get_board_projects_full(&self, board_id: i64) -> Result<Value, Error> {
        Ok(self
            .software_api()
            .get_projects_full(board_id)
            .await?
            .into_inner())
    }

    pub async fn list_board_sprints(&self, board_id: i64) -> Result<Vec<Value>, Error> {
        collect_offset(async |start_at| {
            let page = self
                .software_api()
                .get_all_sprints(board_id, None, Some(start_at), None)
                .await?;
            Ok(serde_json::from_value(page.into_inner())?)
        })
        .await
    }

    pub async fn get_sprint(&self, sprint_id: i64) -> Result<Value, Error> {
        Ok(self
            .software_api()
            .get_sprint(sprint_id)
            .await?
            .into_inner())
    }

    pub async fn get_agile_issue(&self, id_or_key: &str) -> Result<Value, Error> {
        Ok(self
            .software_api()
            .get_issue(id_or_key, None, None, None)
            .await?
            .into_inner())
    }

    /// Collect issues across all pages, optionally filtering by JQL.
    pub async fn list_software_issues(
        &self,
        scope: SoftwareIssueScope,
        jql: Option<&str>,
    ) -> Result<Vec<IssueBean>, Error> {
        let api = self.software_api();
        collect_cursor(async |token| {
            let page = match scope {
                SoftwareIssueScope::Backlog(board_id) => {
                    api.get_issues_for_backlog_jsis(
                        board_id, None, None, jql, None, token, None, None,
                    )
                    .await?
                }
                SoftwareIssueScope::Board(board_id) => {
                    api.get_issues_for_board_jsis(
                        board_id, None, None, jql, None, token, None, None,
                    )
                    .await?
                }
                SoftwareIssueScope::BoardEpic { board_id, epic_id } => {
                    api.get_board_issues_for_epic_jsis(
                        board_id, epic_id, None, None, jql, None, token, None, None,
                    )
                    .await?
                }
                SoftwareIssueScope::BoardSprint {
                    board_id,
                    sprint_id,
                } => {
                    api.get_board_issues_for_sprint_jsis(
                        board_id, sprint_id, None, None, jql, None, token, None, None,
                    )
                    .await?
                }
                SoftwareIssueScope::Sprint(sprint_id) => {
                    api.get_issues_for_sprint_jsis(
                        sprint_id, None, None, jql, None, token, None, None,
                    )
                    .await?
                }
            }
            .into_inner();
            Ok((page.issues, page.is_last, page.next_page_token))
        })
        .await
    }
}
