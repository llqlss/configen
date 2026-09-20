//! 文档与代码的同步守卫.
//!
//! 这条线索上反复出现的同一种漏法:**同一个事实被写了两份,改的时候只改了一份,
//! 而没有任何机制会报出来**.逮到过的形态:
//!
//! - `preset` 清单 —— `accented` 落地时解析 match 和 `as_str` 跟上了,§2.6 的表没有.
//! - `preset` 数量 —— 同一句「有几个预设」在六处各写各的:5 / 7 / 8 / 9.
//! - `preset` 参数 —— §17 逐列抄了一遍 §2.6,`ghost` 改参数后 §17 一直是旧的.
//! - 子标题编号 —— 章节重排后正文挪对了,`### N.M` 里的 `N` 没挪,9 处错位且重号.
//! - ADR 编号 —— `0003` 后面直接是 `0005`,因为写标题时数错了.
//! - 文档链接 —— 文件路径的第二份拷贝,`examples/` 一精简就死了一批.
//! - 随仓库发出去的示例 —— manifest 示例顶部还列着早已删除的 `icon`,两份「完全等价」
//!   的 manifest 在一边加了 `[ui]` 之后就不等价了.
//!
//! 所以这里的写法统一是:**只留一个事实源,其余位置要么现算、要么只检查"有没有"**.
//! 把期望值在测试里再抄一遍,只是把同一个毛病搬进测试里 —— 守卫本身从此也成了一份
//! 会过期的副本.

use std::path::Path;

use configen::io::load_manifest_from;
use configen::schema::{ItemResolvedStyle, PresetKind};

const STYLE_GUIDE: &str = include_str!("../docs/style-guide.md");
const README: &str = include_str!("../README.md");
const GALLERY: &str = include_str!("../examples/schema.style-gallery.toml");

/// 除 `CHANGELOG.md` 外,所有面向用户的文档.版本号同步由 `make check-version-sync`
/// 另外管,这里只管"同一份事实是不是抄成了几个不同的数".
///
/// **`CHANGELOG.md` 故意不在列表里**:它记的是每个版本当时的样子,`0.5.0` 那节写
/// 「7 种 `preset`」在当时是对的,今天改它反而是篡改历史.
const USER_DOCS: &[(&str, &str)] = &[
    ("README.md", include_str!("../README.md")),
    ("docs/style-guide.md", STYLE_GUIDE),
    (
        "docs/architecture.md",
        include_str!("../docs/architecture.md"),
    ),
    (
        "docs/development.md",
        include_str!("../docs/development.md"),
    ),
];

const ADR_INDEX: &str = include_str!("../docs/decisions/README.md");

/// 文档里凡提到 `preset` 的行,行上的数量必须等于代码里的数量.
///
/// 这一条是**被同一类错误逼出来的**:同一个「有几个预设」在 §2.6 写 5、§17 写 7、
/// §18 写 8、§9.4 写 9,README 又写 5,画廊文件的头注释写 7 —— 六处各写各的,而
/// `PresetKind` 只有一个真值.与其逐个盯住那六行,不如把所有"报数"的地方一次管住.
///
/// 判据刻意定得粗(行上出现 `N 种` 或 `N 个预设`,且该行含 `preset`,就要求 N 等于
/// 总数).想在一句话里提"其中三种"时会被误伤 —— 那时请改写成不带数字的说法,而不是
/// 给这条守卫开后门:开了后门,错的那几处也会从后门溜走.
#[test]
fn preset_counts_in_user_docs_match_the_code() {
    let total = PresetKind::ALL.len();
    // `"…共 7 种…"` + `" 种"` → 7.取后缀**前面**紧邻的那串数字.
    let counts = |line: &str, suffix: &str| -> Vec<usize> {
        let mut out = Vec::new();
        let mut rest = line;
        while let Some(pos) = rest.find(suffix) {
            let digits: String = rest[..pos]
                .chars()
                .rev()
                .take_while(char::is_ascii_digit)
                .collect();
            if let Ok(n) = digits.chars().rev().collect::<String>().parse() {
                out.push(n);
            }
            rest = &rest[pos + suffix.len()..];
        }
        out
    };

    let mut problems: Vec<String> = Vec::new();
    for (name, text) in USER_DOCS {
        for (i, line) in text.lines().enumerate() {
            if !line.contains("preset") {
                continue;
            }
            for n in counts(line, " 种")
                .into_iter()
                .chain(counts(line, " 个预设"))
            {
                if n != total {
                    problems.push(format!("{name}:{} 说 {n},{total} 才对 —— {line}", i + 1));
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "文档里的 preset 数量与代码对不上:\n  {}",
        problems.join("\n  ")
    );
}

/// 错误历史的条数上限同样只该有一个数.
///
/// 逮到的两处都写着「20 条」,而 `POST_SAVE_ERROR_LIMIT` 从引入那天起就是 50 ——
/// 数字是凭印象写的,没有任何东西会报出来.判据与 `preset` 那条同源:行里提到错误
/// 列表 / 失败命令,行上的数字就必须等于代码里的值.
///
/// 行首的有序列表编号(`3. ` / `10. `)先剥掉再取数 —— 否则 README 那条会被自己的
/// 序号绊倒.
#[test]
fn error_history_limit_in_docs_matches_the_code() {
    let limit = configen::app::notifications::POST_SAVE_ERROR_LIMIT;
    let mut problems: Vec<String> = Vec::new();
    for (name, text) in USER_DOCS {
        for (i, line) in text.lines().enumerate() {
            if !(line.contains("失败命令") || line.contains("错误列表")) {
                continue;
            }
            // 行首形态的 `NN. ` 才算有序列表编号;正文里的「见 3. 那节」不该被切.
            let body = match line.find(". ") {
                Some(pos) if line[..pos].trim().chars().all(|c| c.is_ascii_digit()) => &line[pos..],
                _ => line,
            };
            for tok in body.split(|c: char| !c.is_ascii_digit()) {
                if let Ok(n) = tok.parse::<usize>()
                    && n != limit
                {
                    problems.push(format!("{name}:{} 说 {n},{limit} 才对 —— {line}", i + 1));
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "文档里的错误历史上限与代码对不上:\n  {}",
        problems.join("\n  ")
    );
}

fn examples_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples")
}

/// README 里三张「字段表」必须与 struct 对得上,两个方向都查.
///
/// 这三张表都是 struct 的**第二份拷贝**:`Manifest` 的顶层字段、`ManifestEntry` 的
/// 条目字段、`UiConfig` 的字段.实测三张各漏一条 —— manifest 顶层少了 `font` / `ui`
/// (工作区级覆盖从三个变成五个,而标题/正文/计数都还写着"这三个字段"),`ui` 少了
/// `hide_tab_bar`(紧接着那句"5 个字段独立判断"跟着一起错).字段在代码里都好好的,
/// 只有照着 README 写的人会扑空.
///
/// 判据与 §2.6 preset 表那条同源:**键名从 struct 现取**,不在这里抄第二遍.
#[test]
fn readme_field_tables_match_the_structs() {
    let section = |start: &str, end: &str| -> String {
        README
            .split(start)
            .nth(1)
            .unwrap_or_else(|| panic!("README 里找不到 `{start}` —— 标题改名了,这条守卫已经失效"))
            .split(end)
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    // `| \`字段\` | 类型 | …` 的第一列.表头(`| 字段 |`)与分隔行都不以 `| \`` 开头.
    let table_keys = |body: &str| -> Vec<String> {
        body.lines()
            .filter_map(|l| l.strip_prefix("| `"))
            .filter_map(|rest| rest.split('`').next())
            .map(str::to_owned)
            .collect()
    };

    let ui_keys: Vec<String> = serde_json::to_value(configen::schema::UiConfig::default())
        .expect("UiConfig 必须能序列化")
        .as_object()
        .expect("UiConfig 序列化成 JSON object")
        .keys()
        .cloned()
        .collect();

    let cases: Vec<(&str, Vec<String>, Vec<String>)> = vec![
        (
            "manifest 顶层字段",
            table_keys(&section("#### 顶层字段", "\n#### ")),
            configen::schema::manifest_top_level_keys()
                .into_iter()
                .collect(),
        ),
        (
            "manifest 条目字段",
            table_keys(&section("#### `schemas[]` 条目字段", "\n#### ")),
            configen::schema::manifest_entry_keys()
                .into_iter()
                .collect(),
        ),
        (
            "ui 字段",
            table_keys(&section("### `ui`", "\n### ")),
            ui_keys,
        ),
    ];

    for (label, documented, actual) in cases {
        assert!(
            !documented.is_empty(),
            "{label} 一张表都没扫到 —— 表格排版变了,这条守卫已经失效"
        );
        for k in &actual {
            assert!(
                documented.contains(k),
                "{label}:README 表里没有 `{k}` —— struct 有而文档没有,照着读的人会以为它不存在"
            );
        }
        for k in &documented {
            assert!(
                actual.contains(k),
                "{label}:README 列了 `{k}`,但 struct 里没有 —— 写上去也不生效"
            );
        }
    }
}

/// 两份 manifest 示例必须解析成同一个 `Manifest`,并且它们引用的 schema 都得在.
///
/// `examples/manifest.example.toml` 开头写着「与 manifest.example.json 完全等价」——
/// 这句话在 JSON 版还没有 `ui` 块的时候就成立了,加了 `[ui]` 之后就不成立,
/// 而没有任何东西会报出来(两边各自都合法,只是不再是一回事).两份示例摆在一起
/// 就是为了让人对照 TOML ↔ JSON 的写法,一旦不等价,照着对照学的人先被坑.
///
/// 顺带钉住 `path`:示例里全是 `./schema.xxx.toml`,改个例子文件名就会让 manifest
/// 指空 —— 那种情况下程序照常启动,只是 tab 少一个,谁也不觉得是自己的错.
#[test]
fn manifest_examples_are_equivalent_and_point_at_real_files() {
    let load = |name: &str| {
        let (m, warn, _) = load_manifest_from(&[examples_dir().join(name)]);
        assert!(warn.is_none(), "{name} 加载时有告警:{warn:?}");
        m.unwrap_or_else(|| panic!("{name} 读不出来"))
    };

    let json = load("manifest.example.json");
    let toml = load("manifest.example.toml");
    assert_eq!(
        json, toml,
        "两份 manifest 示例不再等价 —— 要么补齐差异,要么改掉 toml 开头那句「完全等价」"
    );

    // 两份都要查:`path` 相等这件事由上面的 `assert_eq!` 保证,但那是**两边一起**
    // 写错时才不管用的方向 —— 所以各自再对着文件系统验一遍.
    for (label, m) in [("json", &json), ("toml", &toml)] {
        for entry in &m.schemas {
            let p = examples_dir().join(&entry.path);
            assert!(
                p.is_file(),
                "{label} manifest 示例里的 `{}` 指向 {} ,该文件不存在",
                entry.id,
                p.display()
            );
        }
    }
}

/// 子标题编号必须跟它所在的章节对上,且全文不重号.
///
/// `### N.M` 里的 `N` 是**章节位置的第二份拷贝** —— 章节被插入/重排时,正文挪对了、
/// 标题里的数字没挪.实际查出 9 处:`## 16` 底下挂 `### 8.1`, `## 19` 底下挂 `### 11.1`,
/// `## 21` 挂 `### 13.x`, `## 22` 挂 `### 14.x`, `## 27` 挂 `### 19.x`, `## 28` 挂
/// `### 20.x`, `## 32` 挂 `### 24.x`, `## 33` 挂 `### 25.x`, `## 34` 挂 `### 26.x`.
///
/// 危害不止"看着别扭":重号之后 `§11.1` 在本文档里指向**两个不同的小节**(§11 的字段定义
/// 与 §19 的 min/max/step),正文里那几处 `§11.4` 交叉引用随之失去唯一性.
#[test]
fn subsections_are_numbered_after_their_section() {
    let mut section: Option<String> = None;
    let mut seen: Vec<(String, usize)> = Vec::new();
    let mut problems: Vec<String> = Vec::new();

    for (i, line) in STYLE_GUIDE.lines().enumerate() {
        let n = i + 1;
        if let Some(rest) = line.strip_prefix("## ") {
            // 只看 `## 12. 标题` 这种编号章节;`## 附录 A` 没有编号,后续小节也就不用对.
            let num: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            section = (!num.is_empty() && rest[num.len()..].starts_with('.')).then_some(num);
        } else if let Some(rest) = line.strip_prefix("### ") {
            let num: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if num.is_empty() || !rest[num.len()..].starts_with('.') {
                continue;
            }
            match &section {
                Some(s) if *s != num => problems.push(format!(
                    "{n}: `### {num}.…` 挂在 `## {s}.` 底下,应为 `### {s}.…`"
                )),
                None => problems.push(format!("{n}: `### {num}.…` 前面没有编号章节")),
                Some(_) => {}
            }
            // 比全号 `N.M`,不是比 `N` —— 只比章节号的话同一章下的 22.1 / 22.2 / 22.3
            // 会两两判成"重号".
            let full: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            seen.push((full, n));
        }
    }

    for i in 0..seen.len() {
        for j in i + 1..seen.len() {
            if seen[i].0 == seen[j].0 {
                problems.push(format!(
                    "{} 行与 {} 行都叫 `### {full}`",
                    seen[i].1,
                    seen[j].1,
                    full = seen[i].0
                ));
            }
        }
    }

    assert!(
        problems.is_empty(),
        "样式手册的小节编号有问题:\n  {}",
        problems.join("\n  ")
    );
    assert!(
        !seen.is_empty(),
        "一个小节都没扫到 —— 标题格式变了,这条守卫已经失效"
    );
}

/// §5.6 说画廊「覆盖 9 种 preset」,那就得真的覆盖到.
///
/// 钉子钉在**画廊文件**上而不是 §5.6 那行文字上:文字写没写对是审校的事,文件里有没有
/// 才是读者照着敲的时候会不会扑空的事.画廊自己的头注释就停在「7 种 preset」(漏了
/// `pill` / `outlined`),而文件里其实早就有 9 种 —— 这正是"注释没人管"的样子.
#[test]
fn gallery_demonstrates_every_preset() {
    let used: Vec<&str> = GALLERY
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.trim().strip_prefix("preset = \""))
        .filter_map(|rest| rest.split('"').next())
        .collect();
    for k in PresetKind::ALL {
        assert!(
            used.contains(&k.as_str()),
            "画廊里没用过 preset「{}」—— §5.6 声称 9 种都覆盖了",
            k.as_str()
        );
    }
}

/// 样式手册 §2.6 那张 preset 表,与 `ItemResolvedStyle::from_preset` 必须一致.
///
/// 两个方向都查:
///
/// - **清单**:`PresetKind` 有而表里没有(新增预设忘了写文档 —— `accented` 就是这样),
///   或表里有而代码不认识(读者照着写只会白费劲,未知 preset 会被静默忽略).
/// - **数值**:`radius` / `padding` / `margin` 的期望值**从 `from_preset` 现算**,
///   不在这里重抄一遍 —— 抄一遍就等于把"同一个事实写两份"搬进测试里,而这份正是本轮
///   要消灭的东西(`ghost` 的参数在 preset 视觉优化里改过,§17 那张抄过去的表就一直
///   是旧的,谁也没发现).
///
/// `background` / `border` 两列是散文("透明"/"主题 widget_bg"),不参与比对.
#[test]
fn preset_table_matches_the_code() {
    let known: Vec<&str> = PresetKind::ALL.iter().map(|k| k.as_str()).collect();
    let rows = preset_table_rows();
    let listed: Vec<&str> = rows.iter().map(|(name, _)| name.as_str()).collect();

    for name in &known {
        assert!(
            listed.contains(name),
            "§2.6 的表格里没有 preset「{name}」—— 新增预设时请同步那张表"
        );
    }
    for name in &listed {
        assert!(
            known.contains(name),
            "§2.6 列了 preset「{name}」,但代码里没有 —— 未知字符串会被静默忽略,读者照着写只会白费劲"
        );
    }
    assert_eq!(
        listed.len(),
        known.len(),
        "§2.6 的表格有 {} 行,代码里有 {} 个预设:{listed:?}",
        listed.len(),
        known.len()
    );

    for (name, row) in &rows {
        let kind = *PresetKind::ALL
            .iter()
            .find(|k| k.as_str() == *name)
            .expect("上面已经比对过清单");
        let expect = numbers_tail(&ItemResolvedStyle::from_preset(kind));
        assert!(
            row.ends_with(&expect),
            "§2.6 里 `\"{name}\"` 那一行的数值与代码不符\n  文档:{row}\n  代码:…{expect}"
        );
    }
}

/// §2.6 那张表里每行的 `(preset 名, 整行原文)`.
///
/// **必须按章节切**:`| \`"xxx"\` | ...` 这个行形状在别处也有(`divider_style` 的
/// `| \`"divider"\` | ...` 就长得一模一样),全域扫描会把它当成 preset 报出来.
fn preset_table_rows() -> Vec<(String, String)> {
    let section = STYLE_GUIDE
        .split("### 2.6 快速预设")
        .nth(1)
        .expect("样式手册里找不到 §2.6 —— 标题改名了,这条守卫已经失效")
        .split("\n### ")
        .next()
        .unwrap_or_default();
    let rows: Vec<(String, String)> = section
        .lines()
        .filter_map(|l| {
            let rest = l.strip_prefix("| `\"")?;
            Some((rest.split('"').next()?.to_owned(), l.to_owned()))
        })
        .collect();
    assert!(
        !rows.is_empty(),
        "一个 preset 行都没扫到 —— §2.6 的表格排版变了,这条守卫已经失效"
    );
    rows
}

/// `| 4 | [12, 8, 12, 8] | [4, 4] |` —— 表格里可现算的那三列.
///
/// 圆角在代码里是 `f32`、在表里写整数,所以整数值去掉小数点(`4.0` → `4`).
fn numbers_tail(s: &ItemResolvedStyle) -> String {
    let num = |v: f32| {
        if v.fract() == 0.0 {
            format!("{}", v as i32)
        } else {
            format!("{v}")
        }
    };
    let [p0, p1, p2, p3] = s.padding;
    let [m0, m1] = s.margin;
    format!(
        "| {} | [{p0}, {p1}, {p2}, {p3}] | [{m0}, {m1}] |",
        num(s.radius)
    )
}

/// ADR 编号从 `0001` 连续排下来,且每份都在索引里.
///
/// 这条是被 `0003` 直接跳到 `0005` 逼出来的:目录里没有 `0004`,`git log --all
/// --diff-filter=A -- 'docs/decisions/0004*'` 也查不到它曾经存在过 —— 就是当年
/// 写标题时数错了.索引自己的写作约定却写着「NNNN 四位自增」.
///
/// 缺号的害处不在"不好看":ADR 靠编号被引用,读者看到 `0003` 后面跳到 `0005`,
/// 只会有一个反应 ——「我是不是少个文件?」,而这个疑问没有任何地方能解答.
#[test]
fn adr_numbers_are_contiguous_and_indexed() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/decisions");
    let mut nums: Vec<u32> = std::fs::read_dir(&dir)
        .expect("读不到 docs/decisions")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|n| n.ends_with(".md") && n != "README.md")
        .map(|n| {
            n.get(..4)
                .and_then(|p| p.parse::<u32>().ok())
                .unwrap_or_else(|| panic!("{n} 不叫 NNNN-xxx.md"))
        })
        .collect();
    nums.sort_unstable();
    assert!(
        !nums.is_empty(),
        "一个 ADR 都没扫到 —— 命名规则变了,这条守卫已经失效"
    );
    assert_eq!(
        nums,
        (1..=nums.len() as u32).collect::<Vec<u32>>(),
        "ADR 编号不连续 —— 缺号会让读者以为有文件丢了"
    );

    for n in &nums {
        assert!(
            ADR_INDEX.contains(&format!("[{n:04}](./{n:04}-")),
            "ADR {n:04} 没被索引链接 —— 新增 ADR 时请同步 docs/decisions/README.md 的表格"
        );
    }
}

/// 文档里的本地链接都要指得到东西.
///
/// 回归的是 `CHANGELOG.md` 里三处:`0.5.0` 那节写着「新增示例:
/// `examples/schema.spacing-demo.toml`」,而该文件在 `b2d3e60`(examples/ 从 18 份精简
/// 到 7 份)里已经没了.那次提交同步了 README / style-guide / development / CHANGELOG
/// 的 `[Unreleased]` 段,唯独没回头看**历史版本段**里的链接 —— 合并示例时容易只想着
/// "现在",历史段落没人翻.
///
/// 只查本地相对路径:`http(s)://` / `mailto:` / 纯 `#锚点` 一律跳过(前者要联网,
/// 后者是同一文档内的跳转,归别的地方管).
#[test]
fn local_doc_links_resolve() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<std::path::PathBuf> =
        vec![root.join("README.md"), root.join("CHANGELOG.md")];
    markdown_files(&root.join("docs"), &mut files);

    let mut problems: Vec<String> = Vec::new();
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let base = path.parent().unwrap_or(root);
        let shown = path
            .strip_prefix(root)
            .unwrap_or(path)
            .display()
            .to_string();
        for (i, line) in text.lines().enumerate() {
            // 反引号里的是**示例**,不是链接:文档里完全可以引用一段"坏链接长什么样"
            // (这份 CHANGELOG 自己就这么干).markdown 本来也不把代码段里的 `](…)`
            // 当链接渲染,守卫得跟渲染结果一致.
            let line = mask_code_spans(line);
            let line = line.as_str();
            let mut idx = 0;
            while let Some(rel) = line[idx..].find("](") {
                let start = idx + rel + 2;
                let Some(end) = line[start..].find(')') else {
                    break;
                };
                let target = &line[start..start + end];
                idx = start + end;
                if target.is_empty()
                    || target.starts_with("http")
                    || target.starts_with('#')
                    || target.starts_with("mailto:")
                    || target.starts_with('/')
                {
                    continue;
                }
                // `foo.md#bar` 只看 `foo.md`;链接文字里可能带空格,取到空格为止.
                let file = target.split('#').next().unwrap_or(target).trim();
                if !file.is_empty() && !base.join(file).exists() {
                    problems.push(format!("{shown}:{} -> {target}", i + 1));
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "文档里有指不到东西的本地链接:\n  {}",
        problems.join("\n  ")
    );
    assert!(files.len() > 5, "扫到的文档太少,这条守卫可能已经失效");
}

/// 把行内 `` `代码段` `` 的内容抹掉(等长替换成空格,行号仍然对得上).
///
/// 反引号里的 `[x](./y)` 是**示例**,不是链接 —— markdown 渲染器不当它是链接,守卫也
/// 不该当它是.这条是写这份 CHANGELOG 时被自己绊出来的:里面引用了 ADR 索引那句写坏的
/// `[ADR 0001](./0001-...)` 当反例,守卫却把它当成真链接报了出来.
fn mask_code_spans(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_code = false;
    for c in line.chars() {
        if c == '`' {
            in_code = !in_code;
            out.push(' ');
        } else if in_code {
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

fn markdown_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name();
        if p.is_dir() {
            // `target/` 里是构建产物,`node_modules` 之类同理 —— 都不属于受管文档.
            if name != "target" && name != ".git" && name != "node_modules" {
                markdown_files(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "md") {
            out.push(p);
        }
    }
}

/// 文档里说「`ConfigItem` N 个键」时,N 必须等于 `config_item_keys().len()`.
///
/// 这个数被写进了两处正文(README 的「`--validate` 会报什么」与 `cli_test.rs` 的注释),
/// 而它每加一个 schema 字段就变一次 —— 加 `bool_widget` 那次就是 60 → 61,没有任何
/// 东西会报出来.与 `preset_counts_in_user_docs_match_the_code` 同一个毛病、同一副药:
/// **数不手抄,现算**.
///
/// 判据要求该行同时出现 `ConfigItem` 与 `N 个键`(阿拉伯数字),所以想写「六十个键」
/// 这种中文数字就绕过了守卫 —— 那正是要拦的:换成阿拉伯数字,让守卫看得见.
#[test]
fn config_item_key_count_in_user_docs_matches_the_code() {
    let total = configen::schema::config_item_keys().len();
    let mut checked = 0;
    for (name, text) in USER_DOCS {
        for (i, line) in text.lines().enumerate() {
            if !line.contains("ConfigItem") {
                continue;
            }
            let Some(pos) = line.find("个键") else {
                continue;
            };
            // `个键` 之前紧邻的数字(先跳过中间的空白:`61 个键` 这种写法很常见).
            let n: String = line[..pos]
                .chars()
                .rev()
                .skip_while(|c| c.is_whitespace())
                .take_while(|c| c.is_ascii_digit())
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            assert!(
                !n.is_empty(),
                "{name}:{} 提到 `ConfigItem` 与「个键」却没给阿拉伯数字 —— \
                 这条守卫看不见中文数字,请写成 `{total} 个键`:{}",
                i + 1,
                line.trim()
            );
            assert_eq!(
                n.parse::<usize>().expect("上面已确认是数字"),
                total,
                "{name}:{} 写着「{n} 个键」,实际 `config_item_keys()` 有 {total} 个",
                i + 1
            );
            checked += 1;
        }
    }
    assert!(
        checked > 0,
        "一处都没扫到 —— 这句话被删了或者改了说法,守卫已失效"
    );
}
