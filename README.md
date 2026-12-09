# jira-rs

`jira-cli` is a command-line client for Jira Cloud. Use it to query issues, epics, projects, boards, and sprints, and to update issue status or epic membership.

Since jira have massive features and APIs, I curently only implemented those I need in my personal workflow.

## Getting started

Install from this checkout with `cargo install --path .`. Set `JIRA_DOMAIN` to your Jira hostname and `JIRA_EMAIL` and `JIRA_API_TOKEN` to your account email and API token. Run `jira-cli auth` to check which account is connected.

## Commands

Choose the command for the Jira object you want to query. For listings, use scope filters such as `--project`, `--epic`, and `--board` to narrow the results.

| Jira object | List or search | Inspect or update |
| --- | --- | --- |
| Issues | `jira-cli issues --board 42 --epic PROJ-10` | `jira-cli issue view PROJ-42`, `jira-cli issue set-epic PROJ-42 PROJ-10 --dry-run` |
| Epics | `jira-cli epics --project PROJ` or `jira-cli epics --board 42` | `jira-cli issue view PROJ-10` |
| Projects | `jira-cli projects --board 42` | `jira-cli project view PROJ` |
| Boards | `jira-cli boards --project PROJ` | `jira-cli board view 42`, `jira-cli board filter 42`, `jira-cli board columns 42` |
| Sprints | `jira-cli sprints --board 42` | `jira-cli sprint view 7` |
| Account | | `jira-cli auth` |

See the [CLI cheat sheet](CHEATSHEET.md) for the full command list and filter combinations.

## My workflow

The examples use board ID `42` and issue key `PROJ-42`. Substitute your board ID and issue key.

### Scrum Board Operations

Choose your main working board. I recommend

1. Create some team-wide, canonical board for exaustive, issue listing within project, and a sprint should only be closed / open by one canonical board.
2. Create your own boards with different filters, no need to be exaustive or exclusive, but they should only be used for editing issues, not sprints.

Then use 2. as your main working board.

By default jira scrum board follows status category as its three columns:

- todo
- in progress
- done

Use `jira-cli board columns 42` to see which statuses map to each board column. When closing a sprint, it uses right-most column to decide what is finished.

And issue can belong to many closed sprints, but only one active sprint. This make them either be:

| Sprint Membership        | To Do                                                       | In Progress                                     | Done                                                     |
| ---                      | ---                                                         | ---                                             | ---                                                      |
| No Sprint                | Backlog — unplanned work                                    | Backlog — unplanned WIP                         | Completed outside a sprint                               |
| Closed Sprint(s) Only    | Backlog — unfinished or reopened work from previous sprints | Backlog — unfinished work from previous sprints | Historical Done — completed in or after previous sprints |
| Future Sprint (± Closed) | Planned — upcoming sprint work                              | Started early                                   | Completed early                                          |
| Active Sprint (± Closed) | Planned — current sprint work, not started                  | Doing — current sprint work in progress         | Current Sprint Done                                      |

- Use `jira-cli sprints --board 42` to list the board's sprints.
- Use `jira-cli issues --board 42` to view board issues with their active sprint or latest closed sprint.
- Use `jira-cli issues --board 42 --backlog --mine` to see your backlog when planning the next sprint.
- Use `jira-cli issues --board 42 --active-sprints --mine` to see your issues in active sprints.

### Operate issues

An issue's status transition is defined with workflow. Transitions should follow the defined graph, or:

- Use `jira-cli issue transitions PROJ-42` to list the issue's available transitions.
- Use `jira-cli issue transition-with-check PROJ-42 'In Progress' --dry-run` to preview the transition. Omit `--dry-run` to apply it.

### Create and Edit issues

TODO, should watch how to handle custom fields 
