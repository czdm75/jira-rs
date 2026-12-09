use std::borrow::Cow;

use clap::{ArgGroup, Args, value_parser};
use jira_rs::sdk::{Error, JiraClient, SoftwareIssueScope};

use super::{
    output::Records,
    parse_id_or_key,
    software::{IssueSelection, query_issues},
};

const ACTIVE_SPRINTS_JQL: &str = "sprint in openSprints()";

#[derive(Args)]
#[command(group(ArgGroup::new("scope").required(true).multiple(true).args([
    "project", "epic", "board", "sprint", "active_sprints", "jql", "assignee", "mine", "status",
])))]
#[command(group(ArgGroup::new("backlog_scope").arg("backlog").requires("board")))]
pub(super) struct IssueList {
    /// Restrict results to a board by ID.
    #[arg(long, value_parser = value_parser!(i64).range(1..))]
    board: Option<i64>,
    #[command(flatten)]
    pub(super) options: IssueListOptions,
}

impl IssueList {
    pub(super) async fn query(&self, client: &JiraClient) -> Result<Records, Error> {
        self.options.query(client, self.board).await
    }
}

#[derive(Args)]
pub(super) struct IssueListOptions {
    /// List direct children of an epic by key or ID.
    #[arg(long, value_parser = parse_id_or_key)]
    epic: Option<String>,
    /// Restrict results to a sprint by ID.
    #[arg(long, value_parser = value_parser!(i64).range(1..))]
    sprint: Option<i64>,
    /// Restrict results to the board's backlog.
    #[arg(long, conflicts_with = "sprint")]
    backlog: bool,
    /// Restrict results to issues in an active sprint.
    #[arg(long, conflicts_with_all = ["backlog", "sprint"])]
    active_sprints: bool,
    #[command(flatten)]
    selection: IssueSelection,
}

impl IssueListOptions {
    pub(super) fn fields(&self) -> &[String] {
        &self.selection.fields
    }

    pub(super) async fn query(
        &self,
        client: &JiraClient,
        board: Option<i64>,
    ) -> Result<Records, Error> {
        let epic_id = match &self.epic {
            Some(epic) => Some(resolve_epic_id(client, epic).await?),
            None => None,
        };
        let (scope, jql) = self.query_filters(board, epic_id);
        match scope {
            Some(scope) => query_issues(client, scope, jql.as_deref()).await,
            None => {
                let jql = jql.as_deref().ok_or("provide at least one issue filter")?;
                Ok(Records::Issues(client.search_issues(jql).await?))
            }
        }
    }

    pub(super) fn query_filters(
        &self,
        board: Option<i64>,
        epic_id: Option<i64>,
    ) -> (Option<SoftwareIssueScope>, Option<Cow<'_, str>>) {
        use SoftwareIssueScope as Scope;

        let scope = match (board, self.sprint, self.backlog, epic_id) {
            (Some(board), _, true, _) => Some(Scope::Backlog(board)),
            (Some(board_id), Some(sprint_id), _, _) => Some(Scope::BoardSprint {
                board_id,
                sprint_id,
            }),
            (Some(board_id), None, _, Some(epic_id)) => {
                Some(Scope::BoardEpic { board_id, epic_id })
            }
            (Some(board), None, _, None) => Some(Scope::Board(board)),
            (None, Some(sprint), _, _) => Some(Scope::Sprint(sprint)),
            (None, None, _, _) => None,
        };
        let epic = epic_id
            .filter(|_| !matches!(scope, Some(Scope::BoardEpic { .. })))
            .map(|id| format!("parent = {id}"));
        let active_sprints = self.active_sprints.then(|| ACTIVE_SPRINTS_JQL.to_owned());
        let jql = self
            .selection
            .jql([epic, active_sprints].into_iter().flatten());
        (scope, jql)
    }
}

pub(super) async fn resolve_epic_id(client: &JiraClient, epic: &str) -> Result<i64, Error> {
    let id = client.get_epic_id(epic).await?;
    id.parse()
        .map_err(|_| format!("Jira returned an invalid ID {id:?} for epic {epic}").into())
}

#[derive(Args)]
#[command(group(ArgGroup::new("scope").required(true).args(["project", "board"])))]
pub(super) struct EpicList {
    /// List epic-level issues from a project key or ID.
    #[arg(long, value_parser = parse_id_or_key)]
    project: Option<String>,
    /// List epics on a board by ID.
    #[arg(long, value_parser = value_parser!(i64).range(1..))]
    board: Option<i64>,
}

impl EpicList {
    pub(super) async fn query(&self, client: &JiraClient) -> Result<Records, Error> {
        if let Some(board) = self.board {
            return Ok(Records::Epics(client.list_board_epics(board).await?));
        }
        let project = self
            .project
            .as_deref()
            .ok_or("provide a project or board")?;
        Ok(Records::Issues(client.list_project_epics(project).await?))
    }
}

#[derive(Args)]
pub(super) struct ProjectList {
    /// Filter by project name or key.
    #[arg(long, conflicts_with = "board")]
    query: Option<String>,
    /// List projects associated with a board by ID.
    #[arg(long, value_parser = value_parser!(i64).range(1..))]
    board: Option<i64>,
    /// List projects statically referenced by the board's saved filter.
    #[arg(long, requires = "board")]
    from_filter: bool,
}

impl ProjectList {
    pub(super) async fn query(&self, client: &JiraClient) -> Result<Records, Error> {
        Ok(match self.board {
            Some(board) => query_board_projects(client, board, self.from_filter).await?,
            None => Records::Projects(client.list_projects(self.query.as_deref()).await?),
        })
    }
}

pub(super) async fn query_board_projects(
    client: &JiraClient,
    board: i64,
    from_filter: bool,
) -> Result<Records, Error> {
    let projects = if from_filter {
        client.get_board_projects_full(board).await?
    } else {
        client.list_board_projects(board).await?.into()
    };
    Ok(Records::BoardProjects(projects))
}

#[derive(Args)]
pub(super) struct SprintList {
    /// List sprints on a board by ID.
    #[arg(long, value_parser = value_parser!(i64).range(1..))]
    board: i64,
}

impl SprintList {
    pub(super) async fn query(&self, client: &JiraClient) -> Result<Records, Error> {
        Ok(Records::Sprints(
            client.list_board_sprints(self.board).await?.into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;
    use crate::command::{Cli, Command};

    fn parse_issues(flags: &[&str]) -> IssueList {
        let cli = Cli::try_parse_from(
            ["jira-cli", "issues"]
                .into_iter()
                .chain(flags.iter().copied()),
        )
        .unwrap();
        let Command::Issues(issues) = cli.command else {
            panic!("expected an issue list");
        };
        issues
    }

    #[test]
    fn combines_board_epic_scope_with_project_and_custom_predicates() {
        let issues = parse_issues(&[
            "--project",
            "OTHER",
            "--epic",
            "PROJ-10",
            "--board",
            "42",
            "--mine",
            "--jql",
            "priority = High OR status = Open ORDER BY Rank",
        ]);
        let (scope, jql) = issues.options.query_filters(issues.board, Some(10010));
        assert!(matches!(
            scope,
            Some(SoftwareIssueScope::BoardEpic {
                board_id: 42,
                epic_id: 10010
            })
        ));
        assert_eq!(
            jql.as_deref(),
            Some(
                r#"project = "OTHER" AND assignee = currentUser() AND (priority = High OR status = Open) ORDER BY Rank"#
            ),
        );
    }

    #[test]
    fn keeps_epic_filter_with_sprint_backlog_and_platform_search() {
        let issues = parse_issues(&["--epic", "PROJ-10", "--board", "42", "--sprint", "7"]);
        let (scope, jql) = issues.options.query_filters(issues.board, Some(10010));
        assert!(matches!(
            scope,
            Some(SoftwareIssueScope::BoardSprint {
                board_id: 42,
                sprint_id: 7
            })
        ));
        assert_eq!(jql.as_deref(), Some("parent = 10010"));

        let issues = parse_issues(&["--epic", "PROJ-10", "--board", "42", "--backlog"]);
        let (scope, jql) = issues.options.query_filters(issues.board, Some(10010));
        assert!(matches!(scope, Some(SoftwareIssueScope::Backlog(42))));
        assert_eq!(jql.as_deref(), Some("parent = 10010"));

        let issues = parse_issues(&["--epic", "PROJ-10", "--active-sprints"]);
        let (scope, jql) = issues.options.query_filters(issues.board, Some(10010));
        assert!(scope.is_none());
        assert_eq!(
            jql.as_deref(),
            Some("parent = 10010 AND sprint in openSprints()")
        );
    }
}
