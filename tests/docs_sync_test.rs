//! 文档与代码的同步守卫.
//!
//! 这条线索上反复出现的同一种漏法:**同一个事实被写了两份,改的时候只改了一份,
//! 而没有任何机制会报出来**.到目前为止逮到过三种形态:
//!
//! - `preset` 清单 —— `accented` 落地时解析 match 和 `as_str` 跟上了,§2.6 的表没有.
//! - `preset` 参数 —— §17 逐列抄了一遍 §2.6,`ghost` 改参数后 §17 一直是旧的.
//! - 子标题编号 —— 章节重排后正文挪对了,`### N.M` 里的 `N` 没挪,9 处错位且重号.
//!
//! 所以这里的写法统一是:**只留一个事实源,其余位置要么现算、要么只检查"有没有"**.
//! 把期望值在测试里再抄一遍,只是把同一个毛病搬进测试里 —— 守卫本身从此也成了一份
//! 会过期的副本.

use configen::schema::{ItemResolvedStyle, PresetKind};

const STYLE_GUIDE: &str = include_str!("../docs/style-guide.md");
const GALLERY: &str = include_str!("../examples/schema.style-gallery.toml");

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
