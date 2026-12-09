use std::{collections::BTreeSet, env, fs, path::PathBuf};

use progenitor::InterfaceStyle;
use serde_json::Value;

const OPERATIONS: [&str; 8] = [
    "/rest/api/3/myself",
    "/rest/api/3/project/search",
    "/rest/api/3/project/{projectIdOrKey}",
    ISSUE_PATH,
    TRANSITIONS_PATH,
    "/rest/api/3/search/jql",
    "/rest/api/3/filter/{id}",
    "/rest/api/3/status",
];
const TRANSITIONS_PATH: &str = "/rest/api/3/issue/{issueIdOrKey}/transitions";
const ISSUE_PATH: &str = "/rest/api/3/issue/{issueIdOrKey}";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // https://dac-static.atlassian.com/cloud/jira/platform/swagger-v3.v3.json?_v=1.8516.171
    let mut platform = read_spec("openapi/jira-v3.json")?;
    prepare_platform(&mut platform)?;
    generate(
        platform,
        "jira_api.rs",
        InterfaceStyle::Builder,
        Some("super::check_content_type"),
    )?;

    // https://dac-static.atlassian.com/cloud/jira/software/swagger.v3.json?_v=1.8516.171
    let mut software = read_spec("openapi/jira-software-v3.json")?;
    prepare_software(&mut software)?;
    // Positional bindings support the optional structured bodies in this spec.
    generate(
        software,
        "jira_software_api.rs",
        InterfaceStyle::Positional,
        None,
    )
}

fn read_spec(path: &str) -> Result<Value, Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed={path}");
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn prepare_platform(spec: &mut Value) -> Result<(), Box<dyn std::error::Error>> {
    let paths = spec["paths"]
        .as_object_mut()
        .ok_or("missing OpenAPI paths")?;
    paths.retain(|path, _| OPERATIONS.contains(&path.as_str()));
    for path in OPERATIONS {
        paths
            .get_mut(path)
            .and_then(Value::as_object_mut)
            .filter(|item| item.contains_key("get"))
            .ok_or_else(|| format!("missing GET {path}"))?
            .retain(|key, _| {
                matches!(
                    key.as_str(),
                    "get" | "parameters" | "servers" | "summary" | "description"
                ) || (path == TRANSITIONS_PATH && key == "post")
                    || (path == ISSUE_PATH && key == "put")
            });
    }

    for (path, method) in [(TRANSITIONS_PATH, "post"), (ISSUE_PATH, "put")] {
        paths[path][method]["responses"]["204"]
            .as_object_mut()
            .ok_or_else(|| format!("missing {method} {path} 204 response"))?
            .remove("content");
    }

    // This client edits without requesting the updated issue in the response.
    let edit_issue = &mut paths[ISSUE_PATH]["put"];
    edit_issue["parameters"]
        .as_array_mut()
        .ok_or("missing edit issue parameters")?
        .retain(|parameter| parameter["name"] != "returnIssue");
    edit_issue["responses"]
        .as_object_mut()
        .ok_or("missing edit issue responses")?
        .remove("200");

    relax_order_by_enum(&mut paths["/rest/api/3/project/search"]["get"]);

    // Retain the response/request schemas reachable from these operations.
    let mut pending = BTreeSet::new();
    for path in paths.values() {
        collect_schema_refs(path, &mut pending);
    }
    let schemas = spec["components"]["schemas"]
        .as_object_mut()
        .ok_or("missing OpenAPI schemas")?;
    let mut reachable = BTreeSet::new();
    while let Some(name) = pending.pop_first() {
        if reachable.insert(name.clone()) {
            let schema = schemas
                .get(&name)
                .ok_or_else(|| format!("missing schema {name}"))?;
            collect_schema_refs(schema, &mut pending);
        }
    }
    schemas.retain(|name, _| reachable.contains(name));

    // The transition request identifies the action by ID. Its response schema
    // also includes a name and workflow metadata.
    schemas["IssueUpdateDetails"]["properties"]["transition"] = serde_json::json!({
        "type": "object",
        "properties": {"id": {"type": "string"}},
        "required": ["id"]
    });

    // The POC preserved extension fields on its top-level response beans.
    for name in [
        "User",
        "Project",
        "IssueBean",
        "Transitions",
        "IssueTransition",
    ] {
        schemas[name]["additionalProperties"] = serde_json::json!({});
    }

    // Keep empty user group/role lists distinct from lists Jira did not include.
    for name in [
        "SimpleListWrapperGroupName",
        "SimpleListWrapperApplicationRole",
    ] {
        schemas[name]["additionalProperties"] = serde_json::json!({});
        schemas[name]["properties"]["items"]["nullable"] = Value::Bool(true);
    }

    // Preserve the fields the POC required, including an empty transitions list.
    for (name, required) in [
        ("IssueBean", &["id"][..]),
        ("IssueTransition", &["id", "name"]),
        ("PageBeanProject", &["startAt", "values"]),
        ("Project", &["id", "key", "name"]),
        ("SearchAndReconcileResults", &["issues"]),
        ("Transitions", &["transitions"]),
    ] {
        let fields = schemas[name]["required"].as_array_mut();
        let mut fields = fields.map(std::mem::take).unwrap_or_default();
        for field in required {
            let field = Value::from(*field);
            if !fields.contains(&field) {
                fields.push(field);
            }
        }
        schemas[name]["required"] = fields.into();
    }

    Ok(())
}

fn prepare_software(spec: &mut Value) -> Result<(), Box<dyn std::error::Error>> {
    normalize_software_objects(spec);
    // Reuse the named schema to avoid a duplicate generated UserBeanAvatarUrls.
    spec["components"]["schemas"]["UserBean"]["properties"]["avatarUrls"] =
        serde_json::json!({"$ref": "#/components/schemas/UserBeanAvatarUrls"});
    let paths = spec["paths"]
        .as_object_mut()
        .ok_or("missing Software paths")?;
    relax_order_by_enum(&mut paths["/rest/agile/1.0/board"]["get"]);
    // The configuration example includes additional location fields such as id and name.
    let configuration = &mut paths["/rest/agile/1.0/board/{boardId}/configuration"]["get"]["responses"]
        ["200"]["content"]["application/json"]["schema"];
    configuration["additionalProperties"] = serde_json::json!({});
    configuration["properties"]["location"]["additionalProperties"] = serde_json::json!({});
    configuration["properties"]["columnConfig"]["properties"]["columns"]["items"]["properties"]["statuses"]
        ["items"]["properties"]["name"] = serde_json::json!({"type": "string"});
    // Atlassian documents this success status without its JSON response body.
    paths["/rest/agile/1.0/board/{boardId}/project/full"]["get"]["responses"]["200"]["content"] =
        serde_json::json!({"application/json": {"schema": {}}});
    for path in paths.values_mut().filter_map(Value::as_object_mut) {
        for operation in path.values_mut() {
            if let Some(responses) = operation
                .get_mut("responses")
                .and_then(Value::as_object_mut)
            {
                normalize_software_responses(responses);
            }
        }
    }
    Ok(())
}

fn normalize_software_responses(responses: &mut serde_json::Map<String, Value>) {
    for response in responses.values_mut() {
        // Atlassian documents some JSON bodies by example alone.
        if let Some(json) = response
            .pointer_mut("/content/application~1json")
            .and_then(Value::as_object_mut)
        {
            json.entry("schema")
                .or_insert_with(|| serde_json::json!({}));
        }
    }

    // Progenitor requires one body type per success/error group and counts
    // "default" in both groups. Stream heterogeneous bodies to preserve status and bytes.
    let mut unique_success = None;
    let mut unique_error = None;
    let mut mixed_success = false;
    let mut mixed_error = false;
    for (status, response) in responses.iter() {
        let schema = response.pointer("/content/application~1json/schema");
        if status.starts_with('2') || status == "default" {
            mixed_success |= *unique_success.get_or_insert(schema) != schema;
        }
        if status.starts_with(['4', '5']) || status == "default" {
            mixed_error |= *unique_error.get_or_insert(schema) != schema;
        }
    }
    let mixed_default = responses.contains_key("default") && (mixed_success || mixed_error);
    for (status, response) in responses {
        if mixed_default
            || (mixed_success && status.starts_with('2'))
            || (mixed_error && status.starts_with(['4', '5']))
        {
            // This media type selects Progenitor's byte-stream decoder. It
            // does not change what Jira sends or require an Accept header.
            response["content"] = serde_json::json!({"application/octet-stream": {}});
        }
    }
}

fn normalize_software_objects(value: &mut Value) {
    match value {
        Value::Object(object) => {
            // The incident/vulnerability severity objects carry an array constraint.
            if !object.contains_key("type")
                && object.contains_key("properties")
                && object.remove("minItems").is_some()
            {
                object.insert("type".into(), Value::from("object"));
            }
            object.values_mut().for_each(normalize_software_objects);
        }
        Value::Array(array) => array.iter_mut().for_each(normalize_software_objects),
        _ => {}
    }
}

fn relax_order_by_enum(operation: &mut Value) {
    // Typify maps '+name' and '-name' to the same Rust variant.
    if let Some(parameters) = operation["parameters"].as_array_mut() {
        for parameter in parameters
            .iter_mut()
            .filter(|param| param["name"] == "orderBy")
        {
            if let Some(schema) = parameter["schema"].as_object_mut() {
                schema.remove("enum");
            }
        }
    }
}

fn generate(
    spec: Value,
    output: &str,
    interface: InterfaceStyle,
    post_hook: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut settings = progenitor::GenerationSettings::default();
    settings.with_interface(interface);
    if let Some(post_hook) = post_hook {
        settings.with_post_hook_async(post_hook.parse()?);
    }
    let tokens =
        progenitor::Generator::new(&settings).generate_tokens(&serde_json::from_value(spec)?)?;
    let source = prettyplease::unparse(&syn::parse2(tokens)?);
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(output),
        source,
    )?;
    Ok(())
}

fn collect_schema_refs(value: &Value, refs: &mut BTreeSet<String>) {
    match value {
        Value::Object(object) => {
            if let Some(name) = object
                .get("$ref")
                .and_then(Value::as_str)
                .and_then(|reference| reference.strip_prefix("#/components/schemas/"))
            {
                refs.insert(name.to_owned());
            }
            for child in object.values() {
                collect_schema_refs(child, refs);
            }
        }
        Value::Array(array) => {
            for child in array {
                collect_schema_refs(child, refs);
            }
        }
        _ => {}
    }
}
