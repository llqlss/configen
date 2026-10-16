//! 代码里引用的文案 key 必须在表里查得到.
//!
//! `src/i18n.rs` 的 `both_tables_have_exactly_the_same_keys` 只保证 **zh 与 en 对齐**
//! —— 两张表**同时**少一条它照样绿.而 `t()` 查不到 key 时是"把 key 原样返回",于是
//! 漏一条的表现是界面上冒出一行 `lint.scoped.item`,既不 panic 也不报错,任何断言
//! 都碰不到它.批次二(诊断文案)一次性往 `cli.rs` 里塞了八十来个新 key,正是最容易
//! 整批漏掉的时刻,所以这条扫的是"代码提到了、表里没有".
//!
//! 扫描规则两条,都是为了让名单**自己维护自己**,而不是攒一份越写越长的例外:
//!
//! 1. **只看用了 i18n 的文件** —— 判据是文件里出现 `i18n::t`.没用表的地方,形如
//!    `a.b.c` 的字面量必然是 schema 字段路径(内置示例 schema 里成百上千个).
//! 2. **只认首段是已知命名空间的字面量** —— 命名空间从表里**现取**(`menu` / `lint` /
//!    `toast` …),于是 `ui.language`、`when.state`、`post_save.timeout_ms` 这些字段
//!    路径自动出局,不必逐个登记.
//!
//! 剩下 [`NOT_A_KEY`] 那几条要人看一眼:它们的首段恰好与某个命名空间同名.

/// 首段撞上命名空间、但其实不是文案 key 的字面量.
const NOT_A_KEY: &[&str] = &[
    // 启动耗时打点的标记名,与文案无关(同名命名空间 `manifest.*` 是加载提示).
    "manifest.log.system",
];

/// 剥掉 `//` 注释之后,把这一行里的字符串字面量取出来.
///
/// 与 `tests/ui_test.rs` 的中文扫描同一套简化:不处理跨行字符串(`locales` 那份表
/// 是 TOML,不在这条路径上),够用且读得懂.
fn string_literals(line: &str) -> Vec<&str> {
    let code = line.split("//").next().unwrap_or("");
    let mut out = Vec::new();
    let mut rest = code;
    while let Some(open) = rest.find('"') {
        let after = &rest[open + 1..];
        let Some(end) = after.find('"') else { break };
        out.push(&after[..end]);
        rest = &after[end + 1..];
    }
    out
}

fn rust_sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("src 子目录应当存在") {
        let path = entry.expect("读目录项").path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn every_key_the_source_mentions_exists_in_both_tables() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let table_keys = |file: &str| -> std::collections::HashSet<String> {
        let raw = std::fs::read_to_string(root.join("locales").join(file)).expect("读文案表");
        let parsed: toml::Value = toml::from_str(&raw).expect("文案表应当是合法 TOML");
        parsed
            .as_table()
            .expect("文案表是扁平的 key = 值")
            .keys()
            .cloned()
            .collect()
    };
    let (zh, en) = (table_keys("zh.toml"), table_keys("en.toml"));
    assert!(
        zh.len() > 200,
        "文案表读进来只剩 {} 条 —— 解析出错了",
        zh.len()
    );

    // 命名空间从表里现取:加了新的顶层分组(`toast.` / `lint.` …)不必改这里.
    let namespaces: std::collections::HashSet<&str> = zh
        .iter()
        .filter_map(|k| k.split_once('.').map(|(ns, _)| ns))
        .collect();
    assert!(namespaces.len() > 5, "命名空间只取到 {:?}", namespaces);

    let mut sources = Vec::new();
    rust_sources(&root.join("src"), &mut sources);
    assert!(sources.len() > 10, "src 下只扫到 {} 个文件", sources.len());

    let mut missing: Vec<String> = Vec::new();
    let mut scanned = 0usize;
    for path in sources {
        let src = std::fs::read_to_string(&path).expect("读源码");
        // 没用表的地方,`a.b.c` 一律是字段路径,不必进这份名单.
        if !src.contains("i18n") {
            continue;
        }
        scanned += 1;
        let lines: Vec<&str> = src.lines().collect();
        // 测试里的字面量是样例,不是被引用的文案.
        let end = lines
            .iter()
            .position(|l| l.trim_start().starts_with("#[cfg(test)]"))
            .unwrap_or(lines.len());
        for (i, line) in lines[..end].iter().enumerate() {
            for literal in string_literals(line) {
                // 必须以**点分**形态出现 —— 单独一个 `"menu"` / `"errors"` 是字段名或
                // JSON 键,不是文案 key.
                let (ns, rest) = match literal.split_once('.') {
                    Some(pair) => pair,
                    None => continue,
                };
                if !namespaces.contains(ns) || rest.is_empty() || NOT_A_KEY.contains(&literal) {
                    continue;
                }
                if !zh.contains(literal) || !en.contains(literal) {
                    missing.push(format!(
                        "{}:{} —— {literal:?}(zh:{} en:{})",
                        path.strip_prefix(root).unwrap_or(&path).display(),
                        i + 1,
                        zh.contains(literal),
                        en.contains(literal),
                    ));
                }
            }
        }
    }
    assert!(scanned > 15, "只有 {scanned} 个文件用了 i18n —— 判据写错了");
    assert!(
        missing.is_empty(),
        "源码引用了表里没有的 key —— `t()` 会把 key 原样显示到界面上:\n{}",
        missing.join("\n")
    );
}
