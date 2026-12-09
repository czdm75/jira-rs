mod list;
mod output;
mod software;
mod transition;

use clap::{Args, CommandFactory, Parser, Subcommand, error::ErrorKind};
use jira_rs::sdk::{Error, JiraClient, parse_domain};
use reqwest::Url;
use serde_json::json;

use crate::renderer::Renderer;

use self::list::{EpicList, IssueList, ProjectList, SprintList};
use self::output::{FormattingOptions, Records};
use self::software::{BoardCommand, BoardList, SprintCommand};

#[derive(Parser)]
#[command(version, about = "Command-line client for Jira Cloud")]
struct Cli {
    /// Jira site hostname, for example example.atlassian.net.
    #[arg(long, global = true, env = "JIRA_DOMAIN")]
    domain: Option<String>,
    /// Jira account email.
    #[arg(long, global = true, env = "JIRA_EMAIL", hide_env_values = true)]
    email: Option<String>,
    /// Jira API token.
    #[arg(long, global = true, env = "JIRA_API_TOKEN", hide_env_values = true)]
    token: Option<String>,
    /// Output JSON.
    #[arg(long, global = true)]
    json: bool,
    /// Output CSV.
    #[arg(long, global = true)]
    csv: bool,
    /// Output a table (default).
    #[arg(long, global = true)]
    table: bool,
    /// Display every field returned by Jira.
    #[arg(long, global = true)]
    full: bool,
    /// Preview write requests without sending them.
    #[arg(long, global = true)]
    dry_run: bool,
    #[command(subcommand)]
    command: Command,
}

impl Cli {
    fn connection(&self) -> Result<(Url, &str, &str), clap::Error> {
        let domain = self
            .domain
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| Self::missing_connection_option("--domain", "JIRA_DOMAIN"))?;
        let domain = parse_domain(domain).map_err(|message| {
            Self::command().error(
                ErrorKind::ValueValidation,
                format!("invalid --domain: {message}"),
            )
        })?;
        let email = self
            .email
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| Self::missing_connection_option("--email", "JIRA_EMAIL"))?;
        let token = self
            .token
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| Self::missing_connection_option("--token", "JIRA_API_TOKEN"))?;
        Ok((domain, email, token))
    }

    fn missing_connection_option(option: &str, env: &str) -> clap::Error {
        Self::command().error(
            ErrorKind::MissingRequiredArgument,
            format!("provide {option} or set {env} to a non-empty value"),
        )
    }

    fn renderer(&self) -> Result<Renderer, clap::Error> {
        // Check after Clap collects global flags from all subcommand levels.
        match (self.json, self.csv, self.table) {
            (true, false, false) => Ok(Renderer::Json),
            (false, true, false) => Ok(Renderer::Csv),
            (false, false, _) => Ok(Renderer::Table),
            _ => Err(Self::command().error(
                ErrorKind::ArgumentConflict,
                "specify only one of --json, --csv, or --table",
            )),
        }
    }

    fn formatting(&self) -> Result<FormattingOptions<'_>, clap::Error> {
        let fields = match &self.command {
            Command::Issue(IssueCommand::Search { fields, .. }) => fields.as_slice(),
            Command::Issues(issues) => issues.options.fields(),
            Command::Board(board) => board.fields(),
            _ => &[],
        };
        Ok(FormattingOptions {
            renderer: self.renderer()?,
            full: self.full,
            fields,
        })
    }
}

#[derive(Subcommand)]
enum Command {
    /// Print the authenticated Jira user.
    Auth,
    /// List issues with composable project, epic, board, sprint, and JQL filters.
    Issues(IssueList),
    /// List epics from a project or board.
    Epics(EpicList),
    /// List visible Jira projects or projects associated with a board.
    Projects(ProjectList),
    /// List visible Jira boards.
    Boards(BoardList),
    /// List sprints on a board.
    Sprints(SprintList),
    /// Read Jira projects.
    #[command(subcommand)]
    Project(ProjectCommand),
    /// Read, search, and update Jira issues.
    #[command(subcommand)]
    Issue(IssueCommand),
    /// Read issues belonging to an epic.
    #[command(subcommand)]
    Epic(EpicCommand),
    /// Inspect a Jira board, its saved filter, or its columns.
    #[command(subcommand)]
    Board(BoardCommand),
    /// Read Jira Software sprints and their issues.
    #[command(subcommand)]
    Sprint(SprintCommand),
}

#[derive(Subcommand)]
enum ProjectCommand {
    /// List visible projects across all pages.
    List {
        /// Filter by project name or key.
        #[arg(long)]
        query: Option<String>,
    },
    /// View a project by key or ID.
    View {
        #[arg(value_parser = parse_id_or_key)]
        id_or_key: String,
    },
    /// List epics in a project by key or ID.
    Epics {
        #[arg(value_parser = parse_id_or_key)]
        project: String,
    },
}

#[derive(Subcommand)]
enum EpicCommand {
    /// List the direct child issues of an epic by key or ID.
    Issues {
        #[arg(value_parser = parse_id_or_key)]
        epic: String,
    },
}

#[derive(Subcommand)]
enum IssueCommand {
    /// View an issue by key or ID.
    View(IssueTarget),
    /// View an issue with Jira Software fields by key or ID.
    #[command(alias = "view_agile")]
    ViewAgile(IssueTarget),
    /// Show an issue's direct epic parent.
    Epic(IssueTarget),
    /// Set or replace an issue's epic parent.
    SetEpic {
        #[command(flatten)]
        issue: IssueTarget,
        /// Epic key or ID.
        #[arg(value_parser = parse_id_or_key)]
        epic: String,
    },
    /// Clear an issue's epic parent.
    ClearEpic(IssueTarget),
    /// List available transitions for an issue.
    Transitions(IssueTarget),
    /// Find and run an available transition to a target status.
    TransitionWithCheck {
        #[command(flatten)]
        issue: IssueTarget,
        /// Target status name, quoted as one argument if it contains spaces.
        #[arg(value_parser = clap::builder::NonEmptyStringValueParser::new())]
        target_status: String,
    },
    /// Search issues with JQL across all pages.
    Search {
        /// JQL expression, quoted as one argument.
        jql: String,
        /// Display the given issue field IDs, comma-separated.
        #[arg(long, value_delimiter = ',')]
        fields: Vec<String>,
    },
}

#[derive(Args)]
struct IssueTarget {
    #[arg(value_parser = parse_id_or_key)]
    id_or_key: String,
}

fn parse_id_or_key(value: &str) -> Result<String, String> {
    if value.is_empty()
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err("expected a key or numeric ID".into());
    }
    Ok(value.to_owned())
}

pub(crate) async fn run() -> Result<(), Error> {
    let cli = Cli::parse();
    let formatting = cli.formatting().unwrap_or_else(|error| error.exit());
    let (domain, email, token) = cli.connection().unwrap_or_else(|error| error.exit());
    let client = JiraClient::new(domain, email, token)?;
    let records = query(&cli.command, &client, cli.dry_run).await?;
    formatting.print(&records)
}

async fn query(command: &Command, client: &JiraClient, dry_run: bool) -> Result<Records, Error> {
    Ok(match command {
        Command::Auth => Records::User(client.current_user().await?),
        Command::Issues(issues) => issues.query(client).await?,
        Command::Epics(epics) => epics.query(client).await?,
        Command::Projects(projects) => projects.query(client).await?,
        Command::Boards(boards) => boards.query(client).await?,
        Command::Sprints(sprints) => sprints.query(client).await?,
        Command::Project(ProjectCommand::List { query }) => {
            Records::Projects(client.list_projects(query.as_deref()).await?)
        }
        Command::Project(ProjectCommand::View { id_or_key }) => {
            Records::Project(Box::new(client.get_project(id_or_key).await?))
        }
        Command::Project(ProjectCommand::Epics { project }) => {
            Records::Issues(client.list_project_epics(project).await?)
        }
        Command::Epic(EpicCommand::Issues { epic }) => {
            Records::Issues(client.list_epic_issues(epic).await?)
        }
        Command::Issue(IssueCommand::View(target)) => {
            Records::Issue(client.get_issue(&target.id_or_key).await?)
        }
        Command::Issue(IssueCommand::ViewAgile(target)) => {
            Records::SoftwareIssue(client.get_agile_issue(&target.id_or_key).await?)
        }
        Command::Issue(IssueCommand::Epic(target)) => Records::IssueEpic(json!({
            "issue": target.id_or_key,
            "epic": client.get_issue_epic(&target.id_or_key).await?,
        })),
        Command::Issue(IssueCommand::SetEpic { issue, epic }) => {
            update_issue_epic(client, issue, Some(epic), dry_run).await?
        }
        Command::Issue(IssueCommand::ClearEpic(issue)) => {
            update_issue_epic(client, issue, None, dry_run).await?
        }
        Command::Issue(IssueCommand::Transitions(target)) => {
            Records::Transitions(client.get_transitions(&target.id_or_key).await?)
        }
        Command::Issue(IssueCommand::TransitionWithCheck {
            issue,
            target_status,
        }) => transition::run(client, &issue.id_or_key, target_status, dry_run).await?,
        Command::Issue(IssueCommand::Search { jql, .. }) => {
            Records::Issues(client.search_issues(jql).await?)
        }
        Command::Board(command) => command.query(client).await?,
        Command::Sprint(command) => command.query(client).await?,
    })
}

async fn update_issue_epic(
    client: &JiraClient,
    issue: &IssueTarget,
    epic: Option<&str>,
    dry_run: bool,
) -> Result<Records, Error> {
    let request = client
        .update_issue_epic(&issue.id_or_key, epic, dry_run)
        .await?;
    let result = match (dry_run, request.is_some(), epic.is_some()) {
        (_, true, _) => "dry-run",
        (true, false, _) => "no change",
        (_, _, true) => "updated",
        _ => "cleared",
    };
    let mut relation = json!({"issue": issue.id_or_key, "epic": epic, "result": result});
    if let Some(request) = request {
        relation["request"] = request;
    }
    Ok(Records::IssueEpic(relation))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_connection_options_across_command_levels() {
        let cli = Cli::try_parse_from([
            "jira-cli",
            "--domain",
            "example.atlassian.net",
            "issue",
            "--email",
            "jira@example.com",
            "view",
            "EX-1",
            "--token",
            "test-token",
        ])
        .unwrap();
        let (domain, email, token) = cli.connection().unwrap();
        assert_eq!(domain.as_str(), "https://example.atlassian.net/");
        assert_eq!(email, "jira@example.com");
        assert_eq!(token, "test-token");
    }

    #[test]
    fn parses_global_output_options_and_explicit_issue_columns() {
        let cli = Cli::try_parse_from([
            "jira-cli",
            "--csv",
            "issue",
            "search",
            "project = EX",
            "--domain",
            "example.atlassian.net",
            "--full",
            "--fields",
            "summary,customfield_123",
        ])
        .unwrap();
        let formatting = cli.formatting().unwrap();
        assert!(formatting.full);
        assert!(matches!(formatting.renderer, Renderer::Csv));
        assert_eq!(formatting.fields, ["summary", "customfield_123"]);
    }

    #[test]
    fn defaults_to_table_and_accepts_explicit_table_or_json() {
        let args = ["jira-cli", "auth", "--domain", "example.atlassian.net"];
        let cli = Cli::try_parse_from(args).unwrap();
        assert!(matches!(cli.renderer().unwrap(), Renderer::Table));

        let cli = Cli::try_parse_from(args.into_iter().chain(["--table", "--full"])).unwrap();
        assert!(matches!(cli.renderer().unwrap(), Renderer::Table));
        assert!(cli.full);

        let cli = Cli::try_parse_from(args.into_iter().chain(["--json", "--full"])).unwrap();
        assert!(matches!(cli.renderer().unwrap(), Renderer::Json));
        assert!(cli.full);
    }

    #[test]
    fn rejects_conflicting_formats_at_any_command_level() {
        for (top_level, nested) in [
            (&["--json", "--csv"][..], &[][..]),
            (&[][..], &["--json", "--table"][..]),
            (&["--csv"][..], &["--table"][..]),
        ] {
            let args = ["jira-cli"]
                .into_iter()
                .chain(top_level.iter().copied())
                .chain(["project", "list", "--domain", "example.atlassian.net"])
                .chain(nested.iter().copied());
            let err = Cli::try_parse_from(args)
                .and_then(|cli| cli.renderer())
                .err()
                .unwrap_or_else(|| panic!("expected conflicting flags: {top_level:?}, {nested:?}"));
            assert_eq!(err.kind(), ErrorKind::ArgumentConflict);
        }
    }
}
