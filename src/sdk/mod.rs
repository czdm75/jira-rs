//! Authenticated Jira operations with pagination handled by the SDK.

mod auth;
mod epic;
mod pagination;
mod software;

use std::time::Duration;

use progenitor_client::{ClientInfo, encode_path};
use reqwest::{
    Url,
    header::{AUTHORIZATION, HeaderMap},
    redirect::Policy,
};
use serde_json::{Value, json};

use crate::api::{
    self,
    types::{
        IssueBean, IssueUpdateDetails, IssueUpdateDetailsTransition, Project, Transitions, User,
    },
};

pub use auth::parse_domain;
pub use software::SoftwareIssueScope;

pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// A Jira Cloud client authenticated with an email address and API token.
pub struct JiraClient {
    api: api::Client,
    software: api::software::Client,
}

impl JiraClient {
    /// Use credentials from JIRA_EMAIL and JIRA_API_TOKEN.
    pub fn from_env(site: Url) -> Result<Self, Error> {
        let token = auth::required_env("JIRA_API_TOKEN")?;
        let email = auth::required_env("JIRA_EMAIL")?;
        Self::new(site, &email, &token)
    }

    /// Connect to the Jira Cloud site represented by an HTTPS origin URL.
    pub fn new(site: Url, email: &str, token: &str) -> Result<Self, Error> {
        if site.scheme() != "https"
            || site.host().is_none()
            || site.path() != "/"
            || site.query().is_some()
            || site.fragment().is_some()
            || !site.username().is_empty()
            || site.password().is_some()
        {
            return Err("expected a Jira HTTPS origin URL".into());
        }
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, auth::authorization(email, token)?);
        let http = reqwest::Client::builder()
            .default_headers(headers)
            .timeout(Duration::from_secs(30))
            .redirect(Policy::none())
            .build()?;
        let base_url = site.as_str().trim_end_matches('/');
        Ok(Self {
            api: api::Client::new_with_client(base_url, http.clone()),
            software: api::software::Client::new_with_client(base_url, http),
        })
    }

    /// Access the generated Jira Software operations using the same site and HTTP client.
    ///
    /// ```no_run
    /// # async fn example() -> Result<(), jira_rs::sdk::Error> {
    /// use jira_rs::sdk::{JiraClient, parse_domain};
    ///
    /// let jira = JiraClient::from_env(parse_domain("example.atlassian.net")?)?;
    /// let sprint = jira.software_api().get_sprint(42).await?.into_inner();
    /// println!("{sprint}");
    /// # Ok(())
    /// # }
    /// ```
    pub fn software_api(&self) -> &api::software::Client {
        &self.software
    }

    pub async fn current_user(&self) -> Result<User, Error> {
        Ok(self.api.get_current_user().send().await?.into_inner())
    }

    pub async fn get_project(&self, id_or_key: &str) -> Result<Project, Error> {
        Ok(self
            .api
            .get_project()
            .project_id_or_key(id_or_key)
            .send()
            .await?
            .into_inner())
    }

    pub async fn get_issue(&self, id_or_key: &str) -> Result<IssueBean, Error> {
        Ok(self
            .api
            .get_issue()
            .issue_id_or_key(id_or_key)
            .send()
            .await?
            .into_inner())
    }

    pub async fn get_transitions(&self, id_or_key: &str) -> Result<Transitions, Error> {
        Ok(self
            .api
            .get_transitions()
            .issue_id_or_key(id_or_key)
            .send()
            .await?
            .into_inner())
    }

    /// Perform a transition by ID, or return the request preview in dry-run mode.
    pub async fn transition_issue(
        &self,
        id_or_key: &str,
        transition_id: &str,
        dry_run: bool,
    ) -> Result<Option<Value>, Error> {
        let body = IssueUpdateDetails {
            transition: Some(IssueUpdateDetailsTransition {
                id: transition_id.to_owned(),
            }),
            ..IssueUpdateDetails::default()
        };
        if dry_run {
            return Ok(Some(json!({
                "method": "POST",
                "url": format!(
                    "{}/rest/api/3/issue/{}/transitions",
                    self.api.baseurl(),
                    encode_path(id_or_key),
                ),
                "headers": {
                    "Content-Type": "application/json",
                    "api-version": api::Client::api_version(),
                },
                "body": body,
            })));
        }

        self.api
            .do_transition()
            .issue_id_or_key(id_or_key)
            .body(body)
            .send()
            .await?;
        Ok(None)
    }

    /// Collect all visible projects, optionally filtering by name or key.
    pub async fn list_projects(&self, query: Option<&str>) -> Result<Vec<Project>, Error> {
        pagination::collect_projects(async |start_at| {
            let mut request = self.api.search_projects().start_at(start_at);
            if let Some(query) = query {
                request = request.query(query);
            }
            Ok(request.send().await?.into_inner())
        })
        .await
    }

    /// Collect all Jira issues matching the JQL expression with all available issue fields.
    pub async fn search_issues(&self, jql: &str) -> Result<Vec<IssueBean>, Error> {
        pagination::collect_issues(async |token| {
            // Jira search only returns issue IDs when no fields are requested.
            let mut request = self
                .api
                .search_and_reconsile_issues_using_jql()
                .jql(jql)
                .fields(vec!["*all".to_owned()]);
            if let Some(token) = token {
                request = request.next_page_token(token);
            }
            Ok(request.send().await?.into_inner())
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn previews_transition_without_sending_it_or_printing_credentials() {
        let client = JiraClient::new(
            parse_domain("example.invalid").unwrap(),
            "jira@example.invalid",
            "test-token",
        )
        .unwrap();
        let request = client
            .transition_issue("EX-42", "7", true)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(request["method"], "POST");
        assert_eq!(
            request["url"],
            "https://example.invalid/rest/api/3/issue/EX-42/transitions"
        );
        assert_eq!(request["body"], json!({"transition": {"id": "7"}}));
        assert_eq!(request["headers"]["Content-Type"], "application/json");
        assert!(!request.to_string().contains("test-token"));
        assert!(!request.to_string().to_lowercase().contains("authorization"));
    }
}
