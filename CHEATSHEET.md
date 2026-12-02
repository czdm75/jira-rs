# Jira CLI Cheat Sheet

Set `JIRA_DOMAIN`, `JIRA_EMAIL`, and `JIRA_API_TOKEN`, or use the global options `--domain`, `--email`, and `--token`. Each option overrides its corresponding environment variable and can appear before or after a subcommand.

| Command | What it does |
| --- | --- |
| `jira-cli auth` | Show the authenticated Jira user. |
| `jira-cli project list [--query KEYWORD]` | List visible projects, optionally filtering by name or key. |
| `jira-cli project view PROJ` | Show a project by key or ID. |
| `jira-cli issue view PROJ-123` | Show an issue by key or ID. |
| `jira-cli issue view-agile PROJ-123` | Show an issue by key or ID with Jira Software fields. Alias: `view_agile`. |
| `jira-cli issue transitions PROJ-123` | List available transitions for an issue by key or ID. |
| `jira-cli issue transition-with-check PROJ-123 'In Progress' [--dry-run]` | Find and run an available transition to the named status. |
| `jira-cli issue search 'project = PROJ' [--fields summary,status]` | Search issues with JQL and optionally select issue fields to display. |
| `jira-cli board list [--name NAME] [--project PROJ]` | List visible boards, optionally filtering by name or project key or ID. |
| `jira-cli board view BOARD_ID` | Show a board. |
| `jira-cli board backlog BOARD_ID` | List the board's backlog issues. |
| `jira-cli board epics BOARD_ID` | List epics on the board. |
| `jira-cli board epic-issues BOARD_ID EPIC_ID` | List issues in an epic on the board. |
| `jira-cli board issues BOARD_ID` | List issues on the board. |
| `jira-cli board projects BOARD_ID` | List projects associated with the board. |
| `jira-cli board projects-full BOARD_ID` | List projects statically referenced by the board filter. |
| `jira-cli board sprints BOARD_ID` | List sprints on the board. |
| `jira-cli board sprint-issues BOARD_ID SPRINT_ID` | List issues in a sprint on the board. |
| `jira-cli sprint view SPRINT_ID` | Show a sprint. |
| `jira-cli sprint issues SPRINT_ID` | List issues in a sprint. |

Square brackets mark optional arguments. Paginated commands fetch all pages. All five Jira Software issue lists accept `--jql 'expression'`.

The global `--dry-run` flag can appear before or after a subcommand. For `issue transition-with-check`, it reads the issue's available transitions, then prints the planned POST without sending it. The preview omits authentication headers. Target status names are case-insensitive. The command requires exactly one available transition to the target. If there are several, it lists them and stops.

All commands support `--json`, `--csv`, `--table`, and `--full`. Choose at most one format flag. Table is the default. All three formats show the same compact set of fields by default.

| Command | Default fields |
| --- | --- |
| `auth` | Account ID, display name, email address, active flag |
| `project list`, `project view` | ID, key, name, project type |
| `issue view`, `issue search` | ID, key, summary, status name, assignee display name, issue type name, priority name |
| `issue transitions` | ID, name, destination status name |
| `issue transition-with-check` | Issue, target status, result, selected transition, and request preview in dry-run mode |
| `board list`, `board view` | ID, name, type, location project key |
| `board epics` | ID, key, name, summary, done flag |
| `board projects`, `board projects-full` | ID, key, name, project type |
| `board sprints`, `sprint view` | ID, name, state, start and end dates, goal |
| `issue view-agile` and Jira Software issue lists | Standard issue fields, sprint name, epic name, flagged status |

Platform issue search requests `*all`. Jira Software issue lists use the API's default field selection. Use `--full` to display all fields returned for each record. For compact issue searches, `--fields` accepts comma-separated Jira field IDs and displays those fields alongside the issue ID and key. Table and CSV use dotted column names for nested fields and JSON text for objects and arrays in cells.

```sh
jira-cli project list
jira-cli issue search 'project = PROJ' --csv
jira-cli issue view PROJ-123 --json --full
jira-cli --dry-run issue transition-with-check PROJ-123 'In Progress' --json
jira-cli board sprint-issues 42 123 --jql 'status = Open' --csv
jira-cli issue view-agile PROJ-123 --json
```
