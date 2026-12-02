//! Static API bindings generated at build time from vendored Jira OpenAPI documents.

use reqwest::header::CONTENT_TYPE;

include!(concat!(env!("OUT_DIR"), "/jira_api.rs"));

/// Static Jira Software Cloud bindings, generated from the Software OpenAPI document.
#[allow(unreachable_patterns)] // Generated matches with a default response include two catch-alls.
pub mod software {
    include!(concat!(env!("OUT_DIR"), "/jira_software_api.rs"));
}

async fn check_content_type(
    response: &Result<reqwest::Response, reqwest::Error>,
) -> Result<(), String> {
    if let Ok(response) = response {
        validate_response(
            response.status(),
            response
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
        )?;
    }
    Ok(())
}

fn validate_response(
    status: reqwest::StatusCode,
    content_type: Option<&str>,
) -> Result<(), String> {
    if status.is_success() && status != reqwest::StatusCode::NO_CONTENT {
        let content_type = content_type.unwrap_or("missing or invalid");
        let media_type = content_type.split(';').next().unwrap_or_default().trim();
        if !media_type.eq_ignore_ascii_case("application/json") {
            return Err(format!(
                "Jira returned HTTP {status} with Content-Type {content_type:?}; expected application/json"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::StatusCode;

    #[test]
    fn rejects_html_even_when_status_is_ok() {
        let error =
            validate_response(StatusCode::OK, Some("text/html; charset=utf-8")).unwrap_err();
        assert!(error.contains("200 OK"));
        assert!(error.contains("text/html"));
    }

    #[test]
    fn accepts_json_with_charset() {
        assert!(validate_response(StatusCode::OK, Some("application/json; charset=utf-8")).is_ok());
    }

    #[test]
    fn accepts_transition_success_without_content_type() {
        assert!(validate_response(StatusCode::NO_CONTENT, None).is_ok());
    }

    #[test]
    fn preserves_response_extensions_and_empty_transitions() {
        let user = serde_json::json!({
            "accountId": "account-123",
            "active": true,
            "avatarUrls": {"48x48": "https://example.com/avatar.png"},
            "groups": {"items": [], "size": 0},
            "self": "https://example.atlassian.net/rest/api/3/myself",
            "unexpectedField": {"enabled": true}
        });
        let parsed: types::User = serde_json::from_value(user.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), user);

        let transitions = serde_json::json!({"transitions": []});
        let parsed: types::Transitions = serde_json::from_value(transitions.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), transitions);
    }
}
