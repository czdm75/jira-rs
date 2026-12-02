use std::collections::BTreeSet;

use jira_rs::{
    api::types::IssueTransition,
    sdk::{Error, JiraClient},
};
use serde_json::json;

use super::output::Records;

pub(super) async fn run(
    client: &JiraClient,
    id_or_key: &str,
    target: &str,
    dry_run: bool,
) -> Result<Records, Error> {
    let transitions = client.get_transitions(id_or_key).await?;
    let (transition, destination) = select_transition(&transitions.transitions, target)?;

    let request = client
        .transition_issue(id_or_key, &transition.id, dry_run)
        .await?;
    let mut result = json!({
        "issue": id_or_key,
        "to": destination,
        "result": if dry_run { "dry-run" } else { "transitioned" },
        "transition": {
            "id": transition.id,
            "name": transition.name,
            "global": transition.is_global,
        },
    });
    if let Some(request) = request {
        result["request"] = request;
    }
    Ok(Records::CheckedTransition(result))
}

fn select_transition<'a>(
    transitions: &'a [IssueTransition],
    target: &str,
) -> Result<(&'a IssueTransition, &'a str), Error> {
    let target_name = target.trim().to_lowercase();

    // Jira returns transitions that apply to this issue's current status,
    // including global transitions whose conditions are met.
    let available: Vec<_> = transitions
        .iter()
        .filter_map(|transition| Some((transition, transition.to.as_ref()?.name.as_deref()?)))
        .collect();
    let matching: Vec<_> = available
        .iter()
        .copied()
        .filter(|(_, name)| name.to_lowercase() == target_name)
        .collect();

    match matching.as_slice() {
        [selected] => Ok(*selected),
        [] => {
            let destinations = available
                .iter()
                .map(|(_, name)| *name)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(", ");
            let destinations = if destinations.is_empty() {
                "none"
            } else {
                &destinations
            };
            Err(format!(
                "no available transition to {target:?} (available target statuses: {destinations})"
            )
            .into())
        }
        _ => {
            let choices = matching
                .iter()
                .map(|(transition, _)| format!("{} ({})", transition.name, transition.id))
                .collect::<Vec<_>>()
                .join(", ");
            Err(format!("multiple available transitions to {target:?}: {choices}").into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_destination_status_name_for_local_and_global_transitions() {
        let transitions: Vec<_> = serde_json::from_value(json!([
            {"id": "10", "name": "Start work", "to": {"name": "In Progress"}},
            {"id": "20", "name": "Resolve", "isGlobal": true, "to": {"name": "Done"}},
        ]))
        .unwrap();
        for (target, expected) in [("in progress", "10"), ("DONE", "20")] {
            let (transition, _) = select_transition(&transitions, target).unwrap();
            assert_eq!(transition.id, expected);
        }
        let error = select_transition(&transitions, "Resolve").unwrap_err();
        assert!(
            error
                .to_string()
                .contains("available target statuses: Done, In Progress")
        );
    }

    #[test]
    fn rejects_ambiguous_transitions_to_the_same_status() {
        let transitions = serde_json::from_value::<Vec<_>>(json!([
            {"id": "10", "name": "Resolve", "to": {"name": "Done"}},
            {"id": "20", "name": "Close", "isGlobal": true, "to": {"name": "Done"}},
        ]))
        .unwrap();
        let error = select_transition(&transitions, "Done")
            .unwrap_err()
            .to_string();
        assert!(error.contains("Resolve (10), Close (20)"));
    }
}
