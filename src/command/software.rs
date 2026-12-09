use std::borrow::Cow;

use clap::{Args, Subcommand, builder::NonEmptyStringValueParser, value_parser};
use jira_rs::sdk::{Error, JiraClient, SoftwareIssueScope};
use serde_json::to_value;

use super::{
    list::{IssueListOptions, query_board_projects, resolve_epic_id},
    output::Records,
    parse_id_or_key,
};

#[derive(Subcommand)]
pub(super) enum BoardCommand {
    // Board listings remain callable for existing scripts. Help advertises the top-level listings.
    /// List visible boards across all pages.
    #[command(hide = true)]
    List(BoardList),
    /// View a board by ID.
    View(BoardTarget),
    /// Show the board's saved filter JQL and any Kanban subquery.
    Filter(BoardTarget),
    /// Show the board columns and their mapped workflow statuses.
    Columns(BoardTarget),
    /// List issues in the board backlog across all pages.
    #[command(hide = true)]
    Backlog {
        #[command(flatten)]
        board: BoardTarget,
        #[command(flatten)]
        selection: IssueSelection,
    },
    /// List the board's epics across all pages.
    #[command(hide = true)]
    Epics(BoardTarget),
    /// List issues in an epic on the board across all pages.
    #[command(hide = true)]
    EpicIssues {
        #[command(flatten)]
        board: BoardTarget,
        #[command(flatten)]
        epic: BoardEpicTarget,
        #[command(flatten)]
        selection: IssueSelection,
    },
    /// List the board's issues across all pages.
    #[command(hide = true)]
    Issues {
        #[command(flatten)]
        board: BoardTarget,
        #[command(flatten)]
        options: IssueListOptions,
    },
    /// List projects associated with the board across all pages.
    #[command(hide = true)]
    Projects {
        #[command(flatten)]
        board: BoardTarget,
        /// List projects statically referenced by the board's saved filter.
        #[arg(long)]
        from_filter: bool,
    },
    /// List projects statically referenced by the board filter.
    #[command(hide = true)]
    ProjectsFull(BoardTarget),
    /// List the board's sprints across all pages.
    #[command(hide = true)]
    Sprints(BoardTarget),
    /// List issues in a sprint on the board across all pages.
    #[command(hide = true)]
    SprintIssues {
        #[command(flatten)]
        board: BoardTarget,
        #[command(flatten)]
        sprint: BoardSprintTarget,
        #[command(flatten)]
        selection: IssueSelection,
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
        filter: IssueListFilter,
    },
}

#[derive(Args)]
pub(super) struct BoardList {
    /// Filter by board name.
    #[arg(long)]
    name: Option<String>,
    /// Filter by project key or ID.
    #[arg(long)]
    project: Option<String>,
}

impl BoardList {
    pub(super) async fn query(&self, client: &JiraClient) -> Result<Records, Error> {
        let boards = client
            .list_boards(self.name.as_deref(), self.project.as_deref())
            .await?;
        Ok(Records::Boards(to_value(boards)?))
    }
}

#[derive(Args)]
#[group(required = true, multiple = false)]
pub(super) struct BoardTarget {
    /// Board ID.
    #[arg(long, value_name = "BOARD_ID", value_parser = value_parser!(i64).range(1..))]
    board: Option<i64>,
    /// Board ID (positional form).
    #[arg(value_name = "BOARD_ID", value_parser = value_parser!(i64).range(1..))]
    board_id: Option<i64>,
}

impl BoardTarget {
    fn id(&self) -> i64 {
        self.board.or(self.board_id).expect("board ID is required")
    }
}

#[derive(Args)]
#[group(required = true, multiple = false)]
pub(super) struct BoardEpicTarget {
    /// Epic key or ID.
    #[arg(long, value_parser = parse_id_or_key)]
    epic: Option<String>,
    /// Epic ID (positional form).
    #[arg(value_parser = value_parser!(i64).range(1..))]
    epic_id: Option<i64>,
}

impl BoardEpicTarget {
    async fn id(&self, client: &JiraClient) -> Result<i64, Error> {
        match &self.epic {
            Some(epic) => resolve_epic_id(client, epic).await,
            None => Ok(self.epic_id.expect("epic ID is required")),
        }
    }
}

#[derive(Args)]
#[group(required = true, multiple = false)]
pub(super) struct BoardSprintTarget {
    /// Sprint ID.
    #[arg(long, value_name = "SPRINT_ID", value_parser = value_parser!(i64).range(1..))]
    sprint: Option<i64>,
    /// Sprint ID (positional form).
    #[arg(value_parser = value_parser!(i64).range(1..))]
    sprint_id: Option<i64>,
}

impl BoardSprintTarget {
    fn id(&self) -> i64 {
        self.sprint
            .or(self.sprint_id)
            .expect("sprint ID is required")
    }
}

#[derive(Args)]
pub(super) struct SprintTarget {
    #[arg(value_parser = value_parser!(i64).range(1..))]
    sprint_id: i64,
}

#[derive(Args)]
pub(super) struct IssueSelection {
    /// Filter by the issue's project key or ID.
    #[arg(long, value_parser = parse_id_or_key)]
    project: Option<String>,
    #[command(flatten)]
    filter: IssueListFilter,
    /// Display the given issue field IDs, comma-separated.
    #[arg(long, value_delimiter = ',')]
    pub(super) fields: Vec<String>,
}

impl IssueSelection {
    pub(super) fn jql(
        &self,
        scope_clauses: impl IntoIterator<Item = String>,
    ) -> Option<Cow<'_, str>> {
        let project = self
            .project
            .as_deref()
            .map(|project| format!("project = {}", jql_string(project)));
        self.filter.jql(project.into_iter().chain(scope_clauses))
    }
}

#[derive(Args)]
pub(super) struct IssueListFilter {
    /// Filter issues by a JQL expression, quoted as one argument.
    #[arg(long)]
    jql: Option<String>,
    /// Filter by the assignee's Jira account ID, email address, or full name.
    #[arg(long, value_parser = NonEmptyStringValueParser::new())]
    assignee: Option<String>,
    /// Show issues assigned to the authenticated Jira user.
    #[arg(long, conflicts_with = "assignee")]
    mine: bool,
    /// Filter by Jira status name or numeric ID.
    #[arg(long, value_parser = NonEmptyStringValueParser::new())]
    status: Option<String>,
}

impl IssueListFilter {
    fn jql(&self, scope_clauses: impl IntoIterator<Item = String>) -> Option<Cow<'_, str>> {
        let input = self.jql.as_deref();
        let mut clauses: Vec<_> = scope_clauses.into_iter().collect();
        if self.mine {
            clauses.push("assignee = currentUser()".to_owned());
        } else if let Some(assignee) = &self.assignee {
            clauses.push(format!("assignee = {}", jql_string(assignee)));
        }
        if let Some(status) = &self.status {
            let value = if status.bytes().all(|byte| byte.is_ascii_digit()) {
                Cow::Borrowed(status.as_str())
            } else {
                Cow::Owned(jql_string(status))
            };
            clauses.push(format!("status = {value}"));
        }
        if clauses.is_empty() {
            return input.map(Cow::Borrowed);
        }

        let input = input.unwrap_or_default().trim();
        let (predicate, order_by) = input.split_at(order_by_offset(input));
        if !predicate.is_empty() {
            clauses.push(format!("({})", predicate.trim_end()));
        }
        let mut jql = clauses.join(" AND ");
        if !order_by.is_empty() {
            jql.push(' ');
            jql.push_str(order_by);
        }
        Some(Cow::Owned(jql))
    }
}

fn jql_string(value: &str) -> String {
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

// Keep the sort clause outside the parenthesized predicate. Quoted JQL
// strings and field names can themselves contain the words "order by".
fn order_by_offset(jql: &str) -> usize {
    let mut quote = None;
    let mut escaped = false;
    let bytes = jql.as_bytes();
    for (index, &byte) in bytes.iter().enumerate() {
        match quote {
            Some(_) if escaped => escaped = false,
            Some(_) if byte == b'\\' => escaped = true,
            Some(delimiter) if byte == delimiter => quote = None,
            None if matches!(byte, b'\'' | b'"') => quote = Some(byte),
            None if matches!(byte, b'o' | b'O')
                && (index == 0
                    || bytes[index - 1].is_ascii_whitespace()
                    || matches!(bytes[index - 1], b')' | b'\'' | b'"')) =>
            {
                let mut words = jql[index..].split_ascii_whitespace();
                if words
                    .next()
                    .is_some_and(|word| word.eq_ignore_ascii_case("order"))
                    && words
                        .next()
                        .is_some_and(|word| word.eq_ignore_ascii_case("by"))
                {
                    return index;
                }
            }
            _ => {}
        }
    }
    jql.len()
}

pub(super) async fn query_issues(
    client: &JiraClient,
    scope: SoftwareIssueScope,
    jql: Option<&str>,
) -> Result<Records, Error> {
    let issues = client.list_software_issues(scope, jql).await?;
    Ok(Records::SoftwareIssue(to_value(issues)?))
}

impl BoardCommand {
    pub(super) fn fields(&self) -> &[String] {
        match self {
            Self::Issues { options, .. } => options.fields(),
            Self::Backlog { selection, .. }
            | Self::EpicIssues { selection, .. }
            | Self::SprintIssues { selection, .. } => &selection.fields,
            _ => &[],
        }
    }

    pub(super) async fn query(&self, client: &JiraClient) -> Result<Records, Error> {
        Ok(match self {
            Self::List(boards) => boards.query(client).await?,
            Self::View(board) => Records::Boards(to_value(client.get_board(board.id()).await?)?),
            Self::Filter(board) => {
                let (filter, sub_query) = client.get_board_filter(board.id()).await?;
                let mut value = to_value(filter)?;
                if let Some(sub_query) = sub_query {
                    value["subQuery"] = sub_query.into();
                }
                Records::BoardFilter(value)
            }
            Self::Columns(board) => {
                Records::BoardColumns(client.get_board_columns(board.id()).await?)
            }
            Self::Epics(board) => Records::Epics(client.list_board_epics(board.id()).await?),
            Self::Projects { board, from_filter } => {
                query_board_projects(client, board.id(), *from_filter).await?
            }
            Self::ProjectsFull(board) => query_board_projects(client, board.id(), true).await?,
            Self::Sprints(board) => {
                Records::Sprints(client.list_board_sprints(board.id()).await?.into())
            }
            Self::Backlog { board, selection } => {
                query_issues(
                    client,
                    SoftwareIssueScope::Backlog(board.id()),
                    selection.jql(None).as_deref(),
                )
                .await?
            }
            Self::Issues { board, options } => options.query(client, Some(board.id())).await?,
            Self::EpicIssues {
                board,
                epic,
                selection,
            } => {
                query_issues(
                    client,
                    SoftwareIssueScope::BoardEpic {
                        board_id: board.id(),
                        epic_id: epic.id(client).await?,
                    },
                    selection.jql(None).as_deref(),
                )
                .await?
            }
            Self::SprintIssues {
                board,
                sprint,
                selection,
            } => {
                query_issues(
                    client,
                    SoftwareIssueScope::BoardSprint {
                        board_id: board.id(),
                        sprint_id: sprint.id(),
                    },
                    selection.jql(None).as_deref(),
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
                query_issues(
                    client,
                    SoftwareIssueScope::Sprint(sprint.sprint_id),
                    filter.jql(None).as_deref(),
                )
                .await?
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use clap::{Parser, error::ErrorKind};

    use super::*;
    use crate::command::{Cli, Command};

    #[test]
    fn status_and_assignee_filters_compose_with_jql_on_both_issue_commands() {
        let jql = r#"summary ~ "order by" OR status = Open OrDeR  By rank ASC"#;
        for (command, flags, expected) in [
            (
                "board",
                ["--jql", jql, "--mine", "--json", "--status", "In Progress"],
                r#"assignee = currentUser() AND status = "In Progress" AND (summary ~ "order by" OR status = Open) OrDeR  By rank ASC"#,
            ),
            (
                "sprint",
                [
                    "--jql",
                    "ORDER BY rank",
                    "--assignee",
                    r#"A "B"\C"#,
                    "--status",
                    "10300",
                ],
                r#"assignee = "A \"B\"\\C" AND status = 10300 ORDER BY rank"#,
            ),
        ] {
            let cli = Cli::try_parse_from(
                ["jira-cli", command, "issues", "12"]
                    .into_iter()
                    .chain(flags),
            )
            .unwrap();
            let jql = match &cli.command {
                Command::Board(BoardCommand::Issues { board, options }) => {
                    options.query_filters(Some(board.id()), None).1
                }
                Command::Sprint(SprintCommand::Issues { filter, .. }) => filter.jql(None),
                _ => panic!("expected an issue list"),
            };
            assert_eq!(jql.as_deref(), Some(expected));
        }
    }

    #[test]
    fn rejects_conflicting_assignee_options() {
        for command in ["board", "sprint"] {
            let error = Cli::try_parse_from([
                "jira-cli",
                command,
                "issues",
                "12",
                "--mine",
                "--assignee",
                "user@example.com",
            ])
            .err()
            .unwrap();
            assert_eq!(error.kind(), ErrorKind::ArgumentConflict);
        }
    }

    #[test]
    fn board_issue_scopes_are_mutually_exclusive_and_accept_status() {
        for args in [&["--backlog"][..], &["--sprint", "7"][..]] {
            let cli = Cli::try_parse_from(
                ["jira-cli", "board", "issues", "12", "--status", "Open"]
                    .into_iter()
                    .chain(args.iter().copied()),
            )
            .unwrap();
            let Command::Board(BoardCommand::Issues { board, options }) = cli.command else {
                panic!("expected a board issue list");
            };
            let (scope, jql) = options.query_filters(Some(board.id()), None);
            match args[0] {
                "--backlog" => assert!(matches!(scope, Some(SoftwareIssueScope::Backlog(12)))),
                _ => assert!(matches!(
                    scope,
                    Some(SoftwareIssueScope::BoardSprint {
                        board_id: 12,
                        sprint_id: 7
                    })
                )),
            }
            assert_eq!(jql.as_deref(), Some(r#"status = "Open""#));
        }
        for flags in [
            &["--backlog", "--sprint", "7"][..],
            &["--backlog", "--active-sprints"][..],
            &["--sprint", "7", "--active-sprints"][..],
        ] {
            let error = Cli::try_parse_from(
                ["jira-cli", "board", "issues", "12"]
                    .into_iter()
                    .chain(flags.iter().copied()),
            )
            .err()
            .unwrap();
            assert_eq!(error.kind(), ErrorKind::ArgumentConflict);
        }
    }

    #[test]
    fn active_sprints_compose_with_issue_filters_and_ordering() {
        let cli = Cli::try_parse_from([
            "jira-cli",
            "board",
            "issues",
            "12",
            "--active-sprints",
            "--mine",
            "--status",
            "In Progress",
            "--jql",
            "priority = High OR flagged is not EMPTY ORDER BY rank",
        ])
        .unwrap();
        let Command::Board(BoardCommand::Issues { board, options }) = cli.command else {
            panic!("expected a board issue list");
        };
        let (scope, jql) = options.query_filters(Some(board.id()), None);
        assert!(matches!(scope, Some(SoftwareIssueScope::Board(12))));
        assert_eq!(
            jql.as_deref(),
            Some(
                r#"sprint in openSprints() AND assignee = currentUser() AND status = "In Progress" AND (priority = High OR flagged is not EMPTY) ORDER BY rank"#
            ),
        );
    }

    #[test]
    fn named_board_issue_filters_select_the_same_scope_and_output_as_the_flat_command() {
        let flags = [
            "--board",
            "42",
            "--project",
            "PROJ",
            "--epic",
            "PROJ-10",
            "--status",
            "Open",
            "--fields",
            "summary,status",
        ];
        let cli =
            Cli::try_parse_from(["jira-cli", "board", "issues"].into_iter().chain(flags)).unwrap();
        assert_eq!(cli.formatting().unwrap().fields, ["summary", "status"]);
        let Command::Board(BoardCommand::Issues { board, options }) = cli.command else {
            panic!("expected a board issue list");
        };
        let (scope, jql) = options.query_filters(Some(board.id()), Some(10010));
        assert!(matches!(
            scope,
            Some(SoftwareIssueScope::BoardEpic {
                board_id: 42,
                epic_id: 10010
            })
        ));
        assert_eq!(
            jql.as_deref(),
            Some(r#"project = "PROJ" AND status = "Open""#)
        );
    }
}
