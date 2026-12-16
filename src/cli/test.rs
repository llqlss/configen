//! `configen test`:纯数据地执行 schema 案例文件,不写盘、不执行 action.

use std::path::Path;

pub fn run_test(
    schema_path: &Path,
    cases_path: &Path,
    filter: Option<&str>,
    list: bool,
    exact: bool,
    json_out: bool,
) -> i32 {
    let schema_path = &crate::schema::expand_tilde(schema_path);
    let cases_path = &crate::schema::expand_tilde(cases_path);
    let schema = match crate::cli::query::load_schema_for_diff(schema_path) {
        Ok(s) => s,
        Err(e) => {
            crate::cli::write_stderr(&format!("读 schema {} 失败:{e}\n", schema_path.display()));
            return 2;
        }
    };
    let raw = match std::fs::read_to_string(cases_path) {
        Ok(s) => s,
        Err(e) => {
            crate::cli::write_stderr(&format!("读 {} 失败:{e}\n", cases_path.display()));
            return 2;
        }
    };
    let file: crate::schema::test_case::CaseFile = match toml::from_str(&raw) {
        Ok(f) => f,
        Err(e) => {
            crate::cli::write_stderr(&format!("解析 {} 失败:{e}\n", cases_path.display()));
            return 2;
        }
    };
    if file.version != 1 {
        crate::cli::write_stderr("案例文件 version 只支持 1\n");
        return 2;
    }
    let selected: Vec<_> = file
        .cases
        .iter()
        .filter(|c| filter.is_none_or(|f| c.name.contains(f)))
        .collect();
    // `--filter` 是 CI 里的选择器;拼错时如果仍返回 0,整个 job 会假绿.
    // 明确区分「案例文件本来就没有案例」和「filter 没选中任何案例」.
    if selected.is_empty() && filter.is_some() && !list {
        crate::cli::write_stderr(&format!(
            "没有案例匹配 --filter {:?}(共 {} 个案例)\n",
            filter.unwrap_or_default(),
            file.cases.len()
        ));
        return 2;
    }
    if list {
        if json_out {
            let names: Vec<&str> = selected.iter().map(|c| c.name.as_str()).collect();
            crate::cli::write_stdout(&format!("{}\n", serde_json::json!(names)));
        } else {
            for case in selected {
                crate::cli::write_stdout(&format!("{}\n", case.name));
            }
        }
        return 0;
    }
    let mut failures = Vec::new();
    for case in &selected {
        let errors = crate::schema::test_case::run_case(
            &schema,
            case,
            exact,
            cases_path.parent(),
            schema_path.parent(),
        );
        if !errors.is_empty() {
            failures.push((case.name.clone(), errors));
        }
    }
    if json_out {
        let rows: Vec<_> = failures
            .iter()
            .map(|(name, errors)| serde_json::json!({ "case": name, "failures": errors }))
            .collect();
        crate::cli::write_stdout(&format!(
            "{}\n",
            serde_json::json!({
                "total": selected.len(),
                "failed": failures.len(),
                "failures": rows,
            })
        ));
    } else {
        for (name, errors) in &failures {
            crate::cli::write_stderr(&format!("FAIL {name}\n"));
            for e in errors {
                crate::cli::write_stderr(&format!("  - {e}\n"));
            }
        }
        crate::cli::write_stdout(&format!(
            "{} cases, {} failed\n",
            selected.len(),
            failures.len()
        ));
    }
    if failures.is_empty() { 0 } else { 1 }
}
