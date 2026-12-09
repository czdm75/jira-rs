# Jira CLI Cheat Sheet

Run each command with `jira-cli`.

## Issues

| Command | What it does |
| --- | --- |
| `issues --project PROJ` | List issues in a project. |
| `issues --epic PROJ-10` | List an epic's direct child issues. Add `--project PROJ` to filter by each child's project. |
| `issues --board 42` | List issues on a board. |
| `issues --board 42 --epic PROJ-10` | List an epic's issues on a board. |
| `issues --board 42 --backlog --mine` | List the board's backlog issues assigned to you. |
| `issues --sprint 7` | List issues in a sprint. Add `--board 42` to restrict results to the board. |
| `issues --board 42 --active-sprints` | List board issues in active sprints. |
| `issue search 'project = PROJ'` | Run a JQL search. Add `--fields summary,status` to choose output columns. |
| `issue view PROJ-42` | Show an issue by key or ID. |
| `issue view-agile PROJ-42` | Show an issue with Jira Software fields. Alias `view_agile`. |
| `issue epic PROJ-42` | Show the issue's direct epic parent. |
| `issue set-epic PROJ-42 PROJ-10` | Set or replace the issue's epic parent. Supports `--dry-run`. |
| `issue clear-epic PROJ-42` | Clear the issue's epic parent. Supports `--dry-run`. |
| `issue transitions PROJ-42` | List available status transitions. |
| `issue transition-with-check PROJ-42 'In Progress'` | Find and run a transition to the named status. Supports `--dry-run`. |

`issues` requires at least one filter. Combine scope filters with `--jql 'JQL'`, `--status STATUS`, and either `--assignee USER` or `--mine`. Use `--fields summary,status` to choose output columns. Choose at most one of `--backlog`, `--sprint`, or `--active-sprints`. `--backlog` requires `--board`.

## Epics

| Command | What it does |
| --- | --- |
| `epics --project PROJ` | List epic-level issues in a project by key or ID. |
| `epics --board 42` | List epics on a board. |

## Projects

| Command | What it does |
| --- | --- |
| `projects` | List visible projects. Add `--query KEYWORD` to filter by name or key. |
| `projects --board 42` | List projects associated with the board. Add `--from-filter` for projects statically referenced by its saved filter. |
| `project view PROJ` | Show a project by key or ID. |

## Boards

| Command | What it does |
| --- | --- |
| `boards` | List visible boards. Filter with `--project PROJ` or `--name Platform`, or combine both. |
| `board view 42` | Show the board. |
| `board filter 42` | Show the saved filter JQL and any Kanban subquery. |
| `board columns 42` | Show columns in order with their mapped workflow statuses. |

## Sprints

| Command | What it does |
| --- | --- |
| `sprints --board 42` | List the board's sprints. |
| `sprint view 7` | Show a sprint by ID. |

## Account

| Command | What it does |
| --- | --- |
| `auth` | Show the authenticated Jira user. |

Existing scripts can still use the nested listing commands, including `project list`, `project epics`, `epic issues`, `sprint issues`, and the nested board listings.
