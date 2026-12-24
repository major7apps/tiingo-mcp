use rmcp::{
    ErrorData,
    model::{CompleteRequestParams, CompleteResult, CompletionInfo, Reference},
};

use super::{prompts, resources};

/// Suggest values from the fixed lists in this server. Completion never calls Tiingo.
pub fn complete(request: &CompleteRequestParams) -> Result<CompleteResult, ErrorData> {
    let argument = &request.argument;
    let known = match &request.r#ref {
        Reference::Prompt(prompt) => prompts::suggestions(&prompt.name, &argument.name)?.to_vec(),
        Reference::Resource(resource) => resources::suggestions(&resource.uri, &argument.name)?,
        _ => return Err(ErrorData::invalid_params("unknown reference type", None)),
    };
    let completion = CompletionInfo::with_all_values(matching(&known, &argument.value))
        .map_err(|error| ErrorData::internal_error(error, None))?;
    Ok(CompleteResult::new(completion))
}

/// Match without regard to case and put prefix matches first.
///
/// Only the last item of a comma-separated value is completed, and earlier items are kept.
fn matching(known: &[&str], value: &str) -> Vec<String> {
    let start = value.rfind(',').map_or(0, |comma| comma + 1);
    let (done, current) = value.split_at(start);
    let current = current.trim().to_ascii_lowercase();
    let (prefix, inner): (Vec<&str>, Vec<&str>) = known
        .iter()
        .filter(|candidate| candidate.contains(&current))
        .partition(|candidate| candidate.starts_with(&current));
    prefix
        .into_iter()
        .chain(inner)
        .map(|candidate| format!("{done}{candidate}"))
        .collect()
}
