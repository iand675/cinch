//! SARIF 2.1.0 diagnostic output for relational metaprogramming lints and errors.

use crate::meta_driver::MetaDiagnosticRecord;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

pub fn render_sarif_report(
    diagnostics: &[MetaDiagnosticRecord],
    module_files: &HashMap<String, String>,
) -> String {
    let mut rules_by_id: BTreeMap<String, Value> = BTreeMap::new();
    let mut results: Vec<Value> = Vec::with_capacity(diagnostics.len());

    for diag in diagnostics {
        let level = match diag.severity.as_str() {
            "Error" | "error" => "error",
            "Warning" | "warning" => "warning",
            _ => "note",
        };
        rules_by_id.entry(diag.code.clone()).or_insert_with(|| {
            json!({
                "id": diag.code,
                "name": diag.code,
                "shortDescription": { "text": diag.message },
                "defaultConfiguration": { "level": level }
            })
        });

        let file_uri = module_files
            .get(&diag.module)
            .cloned()
            .unwrap_or_else(|| format!("{}.cinch", diag.module.replace('.', "/")));
        let start_line = diag.span.line().max(1);
        let start_col = diag.span.col().max(1);

        let mut result_obj = json!({
            "ruleId": diag.code,
            "level": level,
            "message": { "text": diag.message },
            "locations": [{
                "physicalLocation": {
                    "artifactLocation": { "uri": file_uri },
                    "region": {
                        "startLine": start_line,
                        "startColumn": start_col
                    }
                }
            }]
        });

        if !diag.code_flow.is_empty() {
            let thread_locs: Vec<Value> = diag
                .code_flow
                .iter()
                .map(|(sp, msg)| {
                    json!({
                        "location": {
                            "physicalLocation": {
                                "artifactLocation": { "uri": file_uri },
                                "region": {
                                    "startLine": sp.line().max(1),
                                    "startColumn": sp.col().max(1)
                                }
                            },
                            "message": { "text": msg }
                        }
                    })
                })
                .collect();
            result_obj["codeFlows"] = json!([{
                "threadFlows": [{
                    "locations": thread_locs
                }]
            }]);
        }

        if let Some(ref edit) = diag.suggest_edit.as_ref().filter(|e| e.verified != Some(false)) {
            let edit_uri = edit
                .module
                .as_ref()
                .and_then(|m| module_files.get(m))
                .cloned()
                .unwrap_or_else(|| file_uri.clone());
            let eline = edit.span.line().max(1);
            let ecol = edit.span.col().max(1);
            result_obj["fixes"] = json!([{
                "description": { "text": edit.description },
                "artifactChanges": [{
                    "artifactLocation": { "uri": edit_uri },
                    "replacements": [{
                        "deletedRegion": {
                            "startLine": eline,
                            "startColumn": ecol
                        },
                        "insertedContent": { "text": edit.replacement }
                    }]
                }]
            }]);
        }

        results.push(result_obj);
    }

    let rules: Vec<Value> = rules_by_id.into_values().collect();
    let sarif = json!({
        "$schema": "https://raw.githubusercontent.com/oasis-tcs/sarif-spec/master/Schemata/sarif-schema-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "cinch",
                    "rules": rules
                }
            },
            "results": results
        }]
    });
    serde_json::to_string_pretty(&sarif).unwrap_or_else(|_| "{}".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Span;
    use crate::meta_driver::SuggestEdit;

    #[test]
    fn sarif_report_emits_schema_210_code_flows_and_fixes() {
        let diag = MetaDiagnosticRecord {
            severity: "Warning".into(),
            code: "W-META-TEST".into(),
            module: "Main".into(),
            span: Span::new(10, 3),
            message: "unused capability".into(),
            notes: vec![],
            target: Some("Main.f".into()),
            derivation: Some(0),
            code_flow: vec![(Span::new(12, 5), "flows into sink".into())],
            suggest_edit: Some(SuggestEdit {
                module: None,
                span: Span::new(10, 3),
                replacement: "safeCall".into(),
                description: "replace with safeCall".into(),
                verified: Some(true),
            }),
        };
        let files = HashMap::from([("Main".into(), "src/Main.cinch".into())]);
        let raw = render_sarif_report(&[diag], &files);
        let parsed: Value = serde_json::from_str(&raw).expect("valid SARIF JSON");
        assert_eq!(parsed["version"], "2.1.0");
        let res = &parsed["runs"][0]["results"][0];
        assert_eq!(res["ruleId"], "W-META-TEST");
        assert_eq!(res["level"], "warning");
        assert_eq!(res["locations"][0]["physicalLocation"]["artifactLocation"]["uri"], "src/Main.cinch");
        assert_eq!(res["codeFlows"][0]["threadFlows"][0]["locations"][0]["location"]["message"]["text"], "flows into sink");
        assert_eq!(res["fixes"][0]["artifactChanges"][0]["replacements"][0]["insertedContent"]["text"], "safeCall");
    }
}
