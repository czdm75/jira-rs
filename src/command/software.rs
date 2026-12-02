use clap::{Args, Subcommand, value_parser};
use jira_rs::sdk::{Error, JiraClient, SoftwareIssueScope};
use serde_json::to_value;

use super::output::Records;

#[derive(Subcommand)]
pub(super) enum BoardCommand {
    /// List visible boards across all pages.
    List {
        /// Filter by board name.
        #[arg(long)]
        name: Option<String>,
        /// Filter by project key or ID.
        #[arg(long)]
        project: Option<String>,
    },
    /// View a board by ID.
    View(BoardTarget),
    /// List issues in the board backlog across all pages.
    Backlog {
        #[command(flatten)]
        board: BoardTarget,
        #[command(flatten)]
        filter: IssueFilter,
    },
    /// List the board's epics across all pages.
    Epics(BoardTarget),
    /// List issues in an epic on the board across all pages.
    EpicIssues {
        #[command(flatten)]
        board: BoardTarget,
        #[arg(value_parser = value_parser!(i64).range(1..))]
        epic_id: i64,
        #[command(flatten)]
        filter: IssueFilter,
    },
    /// List the board's issues across all pages.
    Issues {
        #[command(flatten)]
        board: BoardTarget,
        #[command(flatten)]
        filter: IssueFilter,
    },
    /// List projects associated with the board across all pages.
    Projects(BoardTarget),
    /// List projects statically referenced by the board filter.
    ProjectsFull(BoardTarget),
    /// List the board's sprints across all pages.
    Sprints(BoardTarget),
    /// List issues in a sprint on the board across all pages.
    SprintIssues {
        #[command(flatten)]
        board: BoardTarget,
        #[command(flatten)]
        sprint: SprintTarget,
        #[command(flatten)]
        filter: IssueFilter,
    },
}

#[derive(Subcommand)]
pub(super) enum SprintCommand {
    /// View a sprint by ID.
    View(SprintTarget),
    /// List a sprint's issues across all pages.
    Issues {
        #[command(flatten)]
        sprint: SprintTarget,
        #[command(flatten)]
        filter: IssueFilter,
    },
}

#[derive(Args)]
pub(super) struct BoardTarget {
    #[arg(value_parser = value_parser!(i64).range(1..))]
    board_id: i64,
}

#[derive(Args)]
pub(super) struct SprintTarget {
    #[arg(value_parser = value_parser!(i64).range(1..))]
    sprint_id: i64,
}

#[derive(Args)]
pub(super) struct IssueFilter {
    /// Filter issues by a JQL expression, quoted as one argument.
    #[arg(long)]
    jql: Option<String>,
}

impl IssueFilter {
    async fn query(
        &self,
        client: &JiraClient,
        scope: SoftwareIssueScope,
    ) -> Result<Records, Error> {
        let issues = client
            .list_software_issues(scope, self.jql.as_deref())
            .await?;
        Ok(Records::SoftwareIssue(to_value(issues)?))
    }
}

impl BoardCommand {
    pub(super) async fn query(&self, client: &JiraClient) -> Result<Records, Error> {
        Ok(match self {
            Self::List { name, project } => Records::Boards(to_value(
                client
                    .list_boards(name.as_deref(), project.as_deref())
                    .await?,
            )?),
            Self::View(board) => {
                Records::Boards(to_value(client.get_board(board.board_id).await?)?)
            }
            Self::Epics(board) => Records::Epics(client.list_board_epics(board.board_id).await?),
            Self::Projects(board) => {
                Records::BoardProjects(client.list_board_projects(board.board_id).await?.into())
            }
            Self::ProjectsFull(board) => {
                Records::BoardProjects(client.get_board_projects_full(board.board_id).await?)
            }
            Self::Sprints(board) => {
                Records::Sprints(client.list_board_sprints(board.board_id).await?.into())
            }
            Self::Backlog { board, filter } => {
                filter
                    .query(client, SoftwareIssueScope::Backlog(board.board_id))
                    .await?
            }
            Self::Issues { board, filter } => {
                filter
                    .query(client, SoftwareIssueScope::Board(board.board_id))
                    .await?
            }
            Self::EpicIssues {
                board,
                epic_id,
                filter,
            } => {
                filter
                    .query(
                        client,
                        SoftwareIssueScope::BoardEpic {
                            board_id: board.board_id,
                            epic_id: *epic_id,
                        },
                    )
                    .await?
            }
            Self::SprintIssues {
                board,
                sprint,
                filter,
            } => {
                filter
                    .query(
                        client,
                        SoftwareIssueScope::BoardSprint {
                            board_id: board.board_id,
                            sprint_id: sprint.sprint_id,
                        },
                    )
                    .await?
            }
        })
    }
}

impl SprintCommand {
    pub(super) async fn query(&self, client: &JiraClient) -> Result<Records, Error> {
        Ok(match self {
            Self::View(sprint) => Records::Sprints(client.get_sprint(sprint.sprint_id).await?),
            Self::Issues { sprint, filter } => {
                filter
                    .query(client, SoftwareIssueScope::Sprint(sprint.sprint_id))
                    .await?
            }
        })
    }
}
