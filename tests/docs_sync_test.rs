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
const SCHEMA_DOC: &str = include_str!("../docs/schema.md");
const MANIFEST_DOC: &str = include_str!("../docs/manifest.md");
const ACTIONS_DOC: &str = include_str!("../docs/actions.md");
const GALLERY: &str = include_str!("../examples/schema.style-gallery.toml");
const EXAMPLES_README: &str = include_str!("../examples/README.md");

/// 除 `CHANGELOG.md` 外,所有面向用户的文档.版本号同步由 `make check-version-sync`
/// 另外管,这里只管"同一份事实是不是抄成了几个不同的数".
///
/// **`CHANGELOG.md` 故意不在列表里**:它记的是每个版本当时的样子,`0.5.0` 那节写
/// 「7 种 `preset`」在当时是对的,今天改它反而是篡改历史.
const USER_DOCS: &[(&str, &str)] = &[
    ("README.md", include_str!("../README.md")),
    ("CONTRIBUTING.md", include_str!("../CONTRIBUTING.md")),
    ("CODE_OF_CONDUCT.md", include_str!("../CODE_OF_CONDUCT.md")),
    ("SECURITY.md", include_str!("../SECURITY.md")),
    ("docs/style-guide.md", STYLE_GUIDE),
    (
        "docs/architecture.md",
        include_str!("../docs/architecture.md"),
    ),
    (
        "docs/development.md",
        include_str!("../docs/development.md"),
    ),
    ("docs/schema.md", SCHEMA_DOC),
    ("docs/manifest.md", MANIFEST_DOC),
    ("docs/actions.md", ACTIONS_DOC),
    ("docs/cli.md", include_str!("../docs/cli.md")),
    (
        "docs/interaction.md",
        include_str!("../docs/interaction.md"),
    ),
    ("docs/index.md", include_str!("../docs/index.md")),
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

/// 三张「字段表」必须与 struct 对得上,两个方向都查.
///
/// 这三张表都是 struct 的**第二份拷贝**:`Manifest` 的顶层字段 / `ManifestEntry` 的
/// 条目字段(都在 `docs/manifest.md`)、`UiConfig` 的字段(在 `docs/schema.md`).
/// 实测三张各漏一条 —— manifest 顶层少了 `font` / `ui`(工作区级覆盖从三个变成五个,
/// 而标题/正文/计数都还写着"这三个字段"),`ui` 少了 `hide_tab_bar`(紧接着那句
/// "5 个字段独立判断"跟着一起错).字段在代码里都好好的,只有照着文档写的人会扑空.
///
/// 这几张表原先长在 README 里,随着内容下沉到 `docs/` 一并搬了过来 —— 搬的时候
/// 判据不变,只是取表的坐标跟着改.
///
/// 判据与 §2.6 preset 表那条同源:**键名从 struct 现取**,不在这里抄第二遍.
#[test]
fn readme_field_tables_match_the_structs() {
    let section = |doc: &str, name: &str, start: &str, end: &str| -> String {
        doc.split(start)
            .nth(1)
            .unwrap_or_else(|| panic!("{name} 里找不到 `{start}` —— 标题改名了,这条守卫已经失效"))
            .split(end)
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    let table_keys =
        |body: &str| -> Vec<String> { body.lines().filter_map(first_cell_key).collect() };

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
            table_keys(&section(
                MANIFEST_DOC,
                "docs/manifest.md",
                "## 2. 顶层字段",
                "\n## ",
            )),
            configen::schema::manifest_top_level_keys()
                .into_iter()
                .collect(),
        ),
        (
            "manifest 条目字段",
            table_keys(&section(
                MANIFEST_DOC,
                "docs/manifest.md",
                "## 3. `schemas[]` 条目字段",
                "\n## ",
            )),
            configen::schema::manifest_entry_keys()
                .into_iter()
                .collect(),
        ),
        (
            "ui 字段",
            table_keys(&section(
                SCHEMA_DOC,
                "docs/schema.md",
                "### 1.1 `ui`",
                "\n### ",
            )),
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
                "{label}:表里没有 `{k}` —— struct 有而文档没有,照着读的人会以为它不存在"
            );
        }
        for k in &documented {
            assert!(
                actual.contains(k),
                "{label}:表里列了 `{k}`,但 struct 里没有 —— 写上去也不生效"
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

/// 历史锚点写当时的版本字面,不用 `{{VERSION}}` 占位符.
///
/// 回归两批同类错误:
///
/// 1. `docs/decisions/0003` / `0004` 的修订块 —— 记录的是 `v0.16.0` 那次补正,却写成
///    `修订(v{{VERSION}})`.
/// 2. `docs/style-guide.md` 里七处「v{{VERSION}} 起 / 新增于 {{VERSION}} / ({{VERSION}}
///    新增)」—— 占位符渲染的是*当前*版本,每 bump 一次,`bool_widget` 的引入版本、
///    `date` 的加入版本、`section_order` 的渲染顺序变更全被改写成"最新版发生的".
///
/// 两者的共同点:占位符被当成了"某个版本"的简写,而它表达的是"**现在**的版本".
/// 判断标准是**语义**而不是位置 —— 凡是 `v{{VERSION}}` 这种带 `v` 前缀的、
/// 「新增于 / 始于 / 起」这类指明引入时刻的,都该是字面版本.
///
/// 指当前版本的占位符(README 顶部、`.dmg` 产物名)不受影响 —— 它们不带版本前缀.
#[test]
fn historical_version_anchors_use_literal_version() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<std::path::PathBuf> =
        USER_DOCS.iter().map(|(name, _)| root.join(name)).collect();
    markdown_files(&root.join("docs/decisions"), &mut files);

    let mut problems: Vec<String> = Vec::new();
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let name = path
            .strip_prefix(root)
            .unwrap_or(path)
            .display()
            .to_string();
        for (i, line) in text.lines().enumerate() {
            let historical = line.contains("v{{VERSION}}")
                || line.contains("新增于 {{VERSION}}")
                || line.contains("({{VERSION}} 新增)")
                || line.contains("{{VERSION}} 起");
            if historical {
                problems.push(format!(
                    "{}:{} —— 引入版本要写当时的字面(如 v0.16.0),不写 {{{{VERSION}}}}",
                    name,
                    i + 1
                ));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "历史版本锚点用了当前版本占位符:\n  {}",
        problems.join("\n  ")
    );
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
/// 后者是同一文档内的跳转,归 `local_doc_anchors_resolve` 管).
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
                // `foo.md#bar` 只看 `foo.md`(锚点那截归 `local_doc_anchors_resolve`);
                // 链接文字里可能带空格,取到空格为止.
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
/// 这个数被写进了两处正文(README 的「`validate` 会报什么」与 `cli_test.rs` 的注释),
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

/// 文档内部锚点必须真的落在某个标题上.
///
/// `local_doc_links_resolve` 只看链接的文件部分(`foo.md#bar` 里的 `foo.md`),
/// 锚点那截当初被显式跳过,注释写着「归别的地方管」—— 那个地方一直没建起来.
/// 于是章节标题一改名,留在目录里 / 正文里的旧锚点没有任何机制会报出来:
/// 点进去停在文档顶部,读者以为是自己点歪了.实际查出 8 处 —— `style-guide.md`
/// 的 §16 / §17 / §19 / §26 / §27 / §28 目录链接(标题里带 `/`,slug 中间是两个
/// 横线,写链接时按一个横线抄的),以及 `CHANGELOG.md` 里两处指向 README `#post_save`
/// 的链接(现在叫 `#-post_save`,标题里带反引号).
///
/// slug 规则照 GitHub 渲染器:`toLowerCase()` 之后**丢弃**全部标点 / 符号 / 分隔符,
/// 空格换成 `-`,`-` 与 `_` 原样保留,其余字母数字原样.注意是"丢弃"不是"替换"——
/// 标题 `16. 字段装饰(\`description\` / \`prefix\`)` 里的 ` / ` 会留下两个空格,
/// 于是 slug 中间是两个横线,而不是一个.
#[test]
fn local_doc_anchors_resolve() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut paths: Vec<std::path::PathBuf> =
        vec![root.join("README.md"), root.join("CHANGELOG.md")];
    markdown_files(&root.join("docs"), &mut paths);

    // 每个文件只读一次:围栏代码块抹掉(行号保持不变)后,既用来收标题,
    // 也用来扫链接 —— 代码块里的 `# 注释` 不是标题,里面的 `](#x)` 也不是链接.
    let masked: Vec<(std::path::PathBuf, String)> = paths
        .iter()
        .filter_map(|p| {
            let text = std::fs::read_to_string(p).ok()?;
            Some((p.clone(), mask_fenced_blocks(&text)))
        })
        .collect();

    // 锚点表按**规范化后的真实路径**存:`docs/index.md` 里写的是 `../README.md`,
    // 直接拿 `base.join(file)` 去查会因为中间多个 `..` 而查不到,变成静默跳过.
    let mut anchors: std::collections::HashMap<std::path::PathBuf, Vec<String>> =
        std::collections::HashMap::new();
    for (path, text) in &masked {
        if let Ok(key) = std::fs::canonicalize(path) {
            anchors.insert(key, heading_anchors(text));
        }
    }

    let mut problems: Vec<String> = Vec::new();
    for (path, text) in &masked {
        let base = path.parent().unwrap_or(root);
        let shown = path
            .strip_prefix(root)
            .unwrap_or(path)
            .display()
            .to_string();
        for (i, line) in text.lines().enumerate() {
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
                if target.starts_with("http") || target.starts_with("mailto:") {
                    continue;
                }
                let Some((file, anchor)) = target.split_once('#') else {
                    continue; // 没锚点的链接归 `local_doc_links_resolve` 管
                };
                let anchor = anchor.trim();
                if anchor.is_empty() {
                    continue;
                }
                let target_path = if file.trim().is_empty() {
                    path.clone()
                } else {
                    base.join(file.trim())
                };
                let Ok(key) = std::fs::canonicalize(&target_path) else {
                    continue; // 文件本身指不到,归 `local_doc_links_resolve` 报
                };
                let Some(list) = anchors.get(&key) else {
                    continue; // 非 markdown 目标(如 `VERSION`)没有锚点概念
                };
                if !list.iter().any(|a| a == anchor) {
                    problems.push(format!("{shown}:{} -> {target}", i + 1));
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "文档里有指不到标题的锚点:\n  {}",
        problems.join("\n  ")
    );
    assert!(masked.len() > 5, "扫到的文档太少,这条守卫可能已经失效");
}

/// §18「完整字段参考表」必须真的完整 —— `ConfigItem` 会读的每个键都要在表里.
///
/// 表名写着"完整",实测却漏了 17 个:`min` / `max` / `step` / `placeholder` /
/// `pattern` / `show_when` / `number_widget` / `bool_widget` / `choices_style` /
/// `format` / `secret` / `monospace` / `alpha` / `path_kind` / `path_filter` /
/// `multiline_label` / `disabled_tooltip`.它们各自在 §19 / §22 / §32 / §33 /
/// §34 / §39 有专章,所以写这些字段的人找得到说明 —— 但顾名思义来这张表查
/// "到底有哪些字段"的人看不到它们,会以为 `min` 之类不存在.
///
/// 判据与 §2.6 preset 表同源:**键名从 `config_item_keys()` 现取**,不在这里
/// 抄第二份清单.反方向也查:表里多出来的键必须是 group 自己的字段 —— 这张表
/// 把组的字段一并列了,`collapsible` / `default_open` / `items` 来自
/// `config_group_keys()`,写错名字(比如把 `default_open` 写成 `default-open`)
/// 一样要报出来.
///
/// 体例上由此得到一条硬要求:**一个字段占一行**.把 `min` / `max` 合并成
/// `| **`min`** / **`max`** |` 这种写法,单元格里只有一个键名是"第一列的字段名",
/// 另一个会被判成漏写 —— 参考表本来就该一行一个,想合并时请改写成两行,
/// 而不是给这条守卫开后门去扫单元格里的每个代码段(那样说明文字里的
/// `string` / `path` 之类也会被当成字段名).
#[test]
fn complete_field_reference_lists_every_config_item_key() {
    let table = STYLE_GUIDE
        .split("## 18. 完整字段参考表")
        .nth(1)
        .expect("§18 标题改名了,这条守卫已经失效")
        .split("\n## ")
        .next()
        .unwrap_or_default();

    // 取每行**第一个单元格**里的第一个行内代码段.不能简单地 `strip_prefix("| `")`:
    // 表里把"本次新增"的字段写成 `| **`show_when`**(v0.0.13 新增) |`,开头是 `| **`,
    // 按前缀筛会把这些行整行漏掉 —— 于是守卫报的"缺字段"里混进四个明明写着的东西.
    // 判据不能放宽成"扫单元格里的每个代码段":说明文字里的 `string` / `path` 会被
    // 当成字段名,反而放过真正的错字.
    let documented: Vec<String> = table.lines().filter_map(first_cell_key).collect();
    assert!(
        !documented.is_empty(),
        "§18 一张表都没扫到 —— 表格排版变了,这条守卫已经失效"
    );

    let item_keys = configen::schema::config_item_keys();
    let group_keys = configen::schema::config_group_keys();

    let missing: Vec<&str> = item_keys
        .iter()
        .map(String::as_str)
        .filter(|k| !documented.iter().any(|d| d == k))
        .collect();
    assert!(
        missing.is_empty(),
        "§18 标题写着「完整字段参考表」,却少了这些 `ConfigItem` 键:{missing:?} —— \
         照着这张表读的人会以为它们不存在"
    );

    let unknown: Vec<&str> = documented
        .iter()
        .map(String::as_str)
        .filter(|k| !item_keys.contains(*k) && !group_keys.contains(*k))
        .collect();
    assert!(
        unknown.is_empty(),
        "§18 列了这些键,但 `ConfigItem` 和 `ConfigGroup` 都不读它们:{unknown:?} —— \
         照抄的人写上去也不生效"
    );
}

/// 一份 markdown 里所有 ATX 标题的锚点,按 GitHub 规则算;同名标题追加 `-1` / `-2`.
fn heading_anchors(text: &str) -> Vec<String> {
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix('#') else {
            continue;
        };
        let rest = rest.trim_start_matches('#');
        // `#` 后面必须跟空格才是标题:`#foo` 是文字,`# foo` 才是.
        let Some(title) = rest.strip_prefix(' ') else {
            continue;
        };
        let base = github_slug(title);
        let n = counts.entry(base.clone()).or_insert(0);
        out.push(if *n == 0 { base } else { format!("{base}-{n}") });
        *n += 1;
    }
    out
}

/// GitHub 渲染器的标题 slug:转小写,丢弃标点 / 符号 / 分隔符,空格转 `-`.
fn github_slug(heading: &str) -> String {
    let mut out = String::new();
    for c in heading.trim().chars() {
        if c == ' ' {
            out.push('-');
        } else if c == '-' || c == '_' {
            out.push(c);
        } else if c.is_alphanumeric() {
            // 中文等非 ASCII 大写字母也会在这里被正确转小写.
            out.extend(c.to_lowercase());
        }
    }
    out
}

/// 抹掉围栏代码块(` ``` ` / `~~~` 包裹)里的内容,长度与行号保持不变.
///
/// 与 `mask_code_spans` 同一个道理,只是粒度从行内升到整块:代码块里的 `# 注释`
/// 渲染出来不是标题,里面的 `](#x)` 也不是链接,守卫得跟渲染结果一致.
fn mask_fenced_blocks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut open: Option<char> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        let fence = trimmed.chars().next().filter(|c| *c == '`' || *c == '~');
        let is_fence = fence.is_some_and(|c| trimmed.chars().take_while(|x| *x == c).count() >= 3);
        let masked = if is_fence {
            open = if open.is_some() { None } else { fence };
            true
        } else {
            open.is_some()
        };
        if masked {
            out.push_str(&" ".repeat(line.len()));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// 表格行**第一列**里的第一个行内代码段.
///
/// 不能简单地 `strip_prefix("| `")`:文档把"本次新增"的字段写成
/// `| **`show_when`**(v0.0.13 新增) |`,开头是 `| **`,按前缀筛会把这类行整行漏掉.
/// 判据也不能放宽成"扫单元格里的每个代码段":说明文字里的 `string` / `path` 会被
/// 当成字段名,反而放过真正的错字.由此得到一条体例要求:一个字段占一行.
fn first_cell_key(line: &str) -> Option<String> {
    let cell = line.strip_prefix("| ")?.split('|').next()?;
    let start = cell.find('`')? + 1;
    let end = cell[start..].find('`')? + start;
    Some(cell[start..end].to_owned())
}

/// `docs/schema.md` 的顶层字段表必须覆盖 `ConfigSchema` 会读的每个键.
///
/// 这张表长期只列了 7 行,而 `ConfigSchema` 有 12 个键 —— `font` / `actions` /
/// `spacing_scale` / `motion` / `groups` 只散落在正文各章里,照顶层字段表读的人
/// 根本不知道 schema 顶层还能写这些(想改全局字体的人会以为只能逐个字段写 `size`).
///
/// `section_order` 不该出现在表里:它是 `#[serde(skip)]` 的解析产物,作者写了也不生效;
/// 而 `schema_top_level_keys()` 正是从序列化结果现取的,天然把它排除在外 —— 所以
/// 双向比对两头都用它,不需要另外维护白名单.
#[test]
fn schema_top_level_field_table_is_complete() {
    let doc = include_str!("../docs/schema.md");
    let section = doc
        .split("## 1. 顶层字段")
        .nth(1)
        .expect("`## 1. 顶层字段` 标题改名了,这条守卫已经失效")
        .split("\n### ")
        .next()
        .unwrap_or_default();
    let documented: Vec<String> = section.lines().filter_map(first_cell_key).collect();
    assert!(
        !documented.is_empty(),
        "顶层字段表一张表都没扫到 —— 表格排版变了,这条守卫已经失效"
    );

    let actual = configen::schema::schema_top_level_keys();
    let missing: Vec<&str> = actual
        .iter()
        .map(String::as_str)
        .filter(|k| !documented.iter().any(|d| d == k))
        .collect();
    assert!(
        missing.is_empty(),
        "schema 顶层字段表少了这些键:{missing:?} —— 照着这张表读的人会以为顶层写不了它们"
    );

    let unknown: Vec<&str> = documented
        .iter()
        .map(String::as_str)
        .filter(|k| !actual.contains(*k))
        .collect();
    assert!(
        unknown.is_empty(),
        "顶层字段表列了这些键,但 `ConfigSchema` 不读它们:{unknown:?} —— 写上去也不生效"
    );
}

/// `docs/architecture.md` 的模块表必须提到 `src/` 下的每个源文件.
///
/// 这张表是二次开发者找"改 X 该看哪个文件"的第一站,而它自称"模块路径与 `src/`
/// 实际目录保持一致" —— 曾经早就不一致:`src/cli/` 的十几个文件、`src/app/` 的
/// 一半、`src/io/` 的三个子模块、`src/schema/config_item/` 全都没进表.表里没写的
/// 模块,照文档读的人不会知道它存在,改到那块时只能靠 grep 反推 —— 而架构文档
/// 本该省掉这一步.
///
/// 覆盖判据留了两档:可以逐个列文件(`src/app/form.rs`),也可以只写目录
/// (`src/app/`)表示"这一层不再细分".目录档**要求以 `/` 结尾** —— 这样
/// `src/io/mod.rs` 这种文件路径只按精确匹配算,不会被当成目录前缀.
#[test]
fn architecture_module_table_covers_every_source_file() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    assert!(
        !files.is_empty(),
        "src/ 下一个 .rs 都没扫到,这条守卫已经失效"
    );

    let doc = include_str!("../docs/architecture.md");
    // 只认**模块表第一列**里的键名.扫全篇的反引号片段会踩到正文里那句
    // 「模块路径与 `src/` 实际目录保持一致」——`src/` 一进来,`starts_with("src/")`
    // 就对所有文件成立,守卫当场变成永真式(第一版就是这么写的,测试直接绿了).
    let covered: Vec<String> = doc
        .lines()
        .filter_map(first_cell_key)
        .filter(|k| k.starts_with("src/"))
        .collect();
    assert!(
        covered.len() > 10,
        "architecture.md 的模块表里扫不到 `src/...` 路径 —— 排版变了,这条守卫已经失效"
    );

    let mut missing: Vec<String> = Vec::new();
    for f in &files {
        let Ok(rel) = f.strip_prefix(root) else {
            continue;
        };
        let rel = rel.display().to_string();
        let hit = covered.iter().any(|c| match c.strip_suffix('/') {
            Some(dir) => rel.starts_with(&format!("{dir}/")),
            None => *c == rel,
        });
        if !hit {
            missing.push(rel);
        }
    }
    assert!(
        missing.is_empty(),
        "architecture.md 的模块表没提到这些源文件:\n  {}\n\
         它们在 `src/` 里真实存在,而文档里半个字都没有 —— 要么补进表,要么按目录粗粒度写 `src/xxx/`",
        missing.join("\n  ")
    );
}

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// 新增 CLI 子命令时 README 必须同步.
///
/// 命令树是唯一事实源,README 只检查"有没有"——不把命令列表在测试里再抄一遍,
/// 否则守卫自己又变成一份会过期的副本.
///
/// 只认「命令行」章节里的 bash 速查块:正文某段随口写一句 `configen check` 曾经
/// 就能让这条守卫变绿,而速查块里其实没有那个命令.
#[test]
fn readme_lists_every_cli_subcommand() {
    let readme = include_str!("../README.md");
    let quick = readme
        .split("### 命令行")
        .nth(1)
        .and_then(|rest| rest.split("```bash").nth(1))
        .and_then(|rest| rest.split("```").next())
        .expect("README「命令行」章节要有 bash 速查块");
    for cmd in configen::cli::build_cli().get_subcommands() {
        let name = cmd.get_name();
        if name == "help" {
            continue;
        }
        assert!(
            quick.contains(&format!("configen {name}")),
            "README 的命令行速查块里找不到 `configen {name}` —— 新增子命令要同步那里"
        );
    }
}

/// 发布节奏快的时候,`CHANGELOG.md` 顶部那一节与 `VERSION` 很容易错位:版本 bump 了
/// 日志忘了加,或者反过来.两种都是「对外说的话与实际版本不符」,而且不会有任何东西报出来.
///
/// 只查**最新一节**与顺序,不碰历史条目的内容 —— 那部分记的是当时的实情,见
/// [`USER_DOCS`] 上面的说明.
#[test]
fn changelog_top_entry_matches_version_and_versions_descend() {
    let version = include_str!("../VERSION").trim();
    let changelog = include_str!("../CHANGELOG.md");
    let versions: Vec<&str> = changelog
        .lines()
        .filter_map(|line| line.strip_prefix("## ["))
        .filter_map(|rest| rest.split(']').next())
        .filter(|v| *v != "Unreleased")
        .collect();
    assert!(!versions.is_empty(), "CHANGELOG 里一个版本节都没有");
    assert_eq!(versions[0], version, "CHANGELOG 顶部那一节必须是最新版本");
    for pair in versions.windows(2) {
        assert!(
            semver_key(pair[0]) > semver_key(pair[1]),
            "版本节必须严格递减:{} 之后出现了 {}",
            pair[0],
            pair[1]
        );
    }
}

/// 顶层没有 schema 位置参数:文档里的 `cargo run -- schema.json` 会把 schema 当成
/// 子命令,启动直接报错.示例导读与用户文档里的 `cargo run --` 行都要守住这一点.
#[test]
fn cargo_run_examples_do_not_pass_schema_as_subcommand() {
    let mut docs: Vec<(&str, &str)> = USER_DOCS.to_vec();
    docs.push(("examples/README.md", EXAMPLES_README));
    for (name, text) in docs {
        for line in text.lines() {
            let Some(rest) = line.trim().strip_prefix("cargo run -- ") else {
                continue;
            };
            let first = rest.split_whitespace().next().unwrap_or("");
            assert!(
                !first.ends_with(".json") && !first.ends_with(".toml"),
                "{name}: 顶层没有 schema 位置参数,请用 `edit` 子命令:{line}"
            );
        }
    }
}

/// `x.y.z` → 三段数字.`Vec<u32>` 的字典序就是 semver 这三段的比较顺序.
fn semver_key(version: &str) -> Vec<u32> {
    version
        .split('.')
        .map(|p| {
            p.parse()
                .unwrap_or_else(|_| panic!("版本节标题不是 x.y.z:{version}"))
        })
        .collect()
}
