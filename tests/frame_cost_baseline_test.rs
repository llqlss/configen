//! 表单区每帧成本的基线测量.
//!
//! 起因:表单区用的是**裸 `ScrollArea::vertical()`,没有虚拟化**(全仓 grep 不到
//! `show_rows` / `show_viewport`),于是每帧成本线性正比于 item 数。这个问题在仓库里
//! 悬了很久,却一直没有一条能拿来下结论的测量 —— 唯一相关的那条断言是时序微基准,
//! 负载一高就 flaky。于是「要不要上虚拟化」每次都被重新怀疑一遍,又每次都推不出结论。
//!
//! 这里补的就是那个缺失的量具:跑**真实启动路径**(`ConfigApp::new_with`,与
//! `main.rs` 同一个构造函数)的离屏帧循环,把 item 数当自变量扫一遍。
//!
//! # 实测基线(2026-10-14,release-dev,Apple Silicon 10 核)
//!
//! ```text
//! items   UI µs/帧   UI µs/项   UI 占 16.7ms
//!    10         65       6.48          0.4%
//!   100        454       4.54          2.7%
//!   500       2386       4.77         14.3%
//!  2000      15750       7.87         94.3%
//! ```
//!
//! 同机跑两次逐档差 ≤11%(2000 项那档 15.8 ms / 17.6 ms)—— **别把小数位当真**,
//! 这里要回答的是量级问题,不是百分比问题.
//!
//! 结论(据此**决定不做虚拟化**,见 `src/app/form.rs` 里 `ScrollArea` 那处的注释):
//! 曲线确实是线性的,但本仓最大的示例 schema 才 85 项(`schema.style-gallery.toml`),
//! 按 4.8 µs/项 折算约 0.4 ms/帧 —— 连 16.7 ms 预算的 3% 都不到.悬崖在 **2000 项
//! 上下**(UI pass 单独吃满一个 60fps 帧),那已经远超这个工具的实际用量.
//!
//! 另一个反直觉的点:N 从 500 涨到 2000 时 µs/项从 4.77 抬到 7.87 —— 不是线性的.
//! 没查原因,本仓也够不着那个量级;真要管几千项配置时,这条曲线是第一个该看的东西.
//!
//! # 用法
//!
//! 必须跑**优化档**:debug 下每帧成本高一个数量级(实测约 17 倍),量出来的数没有参考价值.
//!
//! ```sh
//! cargo test --profile release-dev --test frame_cost_baseline_test -- --ignored --nocapture
//! ```
//!
//! # 为什么默认 `#[ignore]`
//!
//! 它是个**量具,不是门禁**。计时断言跨机器不可移植,本仓已经被那条 flaky 的
//! 时序微基准咬过一次;这里不重复那个错误 —— 打印数字给人看,由人来下结论。
//! `cargo test` 仍会编译它,所以 `clippy --all-targets -D warnings` 照样覆盖得到。

use std::time::{Duration, Instant};

use configen::app::ConfigApp;
use configen::cli::StartupOptions;
use egui_kittest::Harness;

/// 与真机首屏同尺寸,和 `offscreen_render_test` 取一致。
const SIZE: [f32; 2] = [1000.0, 800.0];
/// 字体在后台线程构建,是最慢的一环;给足余量,超时说明真的卡住了(而不是慢)。
const FONT_TIMEOUT: Duration = Duration::from_secs(15);
/// 预热帧:首帧要建字体图集、首次布局也没有缓存,算进去会把均值抬高。
const WARMUP_FRAMES: usize = 5;
/// 计时帧数。100 帧在 ms 量级上取样足够,又不会让整轮跑太久。
const MEASURED_FRAMES: usize = 100;

/// item 数扫描点。500 已经远超本仓最大的示例 schema,2000 是留给"万一有人拿它管
/// 一份万行配置"的余量 —— 曲线在这一段是不是还线性,正是要看的。
const SCAN: [usize; 4] = [10, 100, 500, 2000];

/// 造一份 N 项、类型轮转的 schema。
///
/// 类型轮转是为了别让某一类的控件主导结果:每类控件的每帧成本并不相同
/// (bool 只有一个 checkbox,path 还要算「浏览…」按钮的宽度)。
fn schema_with_n_items(n: usize) -> String {
    let configs: Vec<serde_json::Value> = (0..n)
        .map(|i| {
            let (ty, default) = match i % 4 {
                0 => ("string", serde_json::json!("value")),
                1 => ("integer", serde_json::json!(1)),
                2 => ("boolean", serde_json::json!(false)),
                _ => ("string", serde_json::json!("另一个值")),
            };
            serde_json::json!({
                "key": format!("field_{i:04}"),
                "label": format!("字段 {i}"),
                "type": ty,
                "default": default,
            })
        })
        .collect();
    serde_json::json!({
        "title": "帧成本基线",
        "output": { "path": "ignored.json", "save_mode": "manual" },
        "configs": configs,
    })
    .to_string()
}

/// 量 N 项的一份 schema:`(UI pass 每帧耗时, 一次 render 耗时)`.
///
/// - `ui` = `ctx.run_ui` 那一段,即 app 自己的控件 + 布局代码 —— 虚拟化要砍的正是它。
/// - `render` = kittest 对**上一帧**的 shapes 做镶嵌并交给 wgpu 画出来。
///   ⚠️ 实测这一栏几乎不随 N 变(10 项与 2000 项都是 7ms 上下),因为里面压着量具
///   自己的固定开销:kittest 要把 `output` clone 一份、再分配 1000×800 的图并把像素
///   从 GPU 回读出来 —— 生产环境的 eframe 不做这件事。**别把它当成 app 的成本读**;
///   它的用处只有一个:证明镶嵌 + GPU 这一段不是瓶颈。
fn measure(n: usize) -> (Duration, Duration) {
    let dir = tempfile::tempdir().unwrap();
    let schema_path = dir.path().join("s.json");
    std::fs::write(&schema_path, schema_with_n_items(n)).unwrap();
    let opts = StartupOptions {
        schema: Some(schema_path),
        manifest: None,
        // 硬规则:必须覆盖 output,否则 schema 里那个相对路径会写进仓库根目录。
        output: Some(dir.path().join("out.json")),
        log: None,
    };

    let mut harness = Harness::builder()
        .wgpu()
        // 逐帧出图会把 wgpu 的排队时间算进 UI pass,而那一段不是这条曲线要回答的问题。
        // 镶嵌 + GPU 单独在下面的 `render()` 里量一次。
        .with_render_every_step(false)
        .with_size(SIZE)
        .build_eframe(|_cc| ConfigApp::new_with(opts));

    // 字体没装进 ctx 之前,中文标签会走另一套字形度量 —— 那量的是"字体还没好"的帧。
    // 用 `cjk_loader.is_done()` 判据而不是 sleep 固定时长:字体线程耗时随本机负载浮动,
    // 等条件比等时间可靠(与 `offscreen_render_test` 同款)。
    let deadline = Instant::now() + FONT_TIMEOUT;
    while !harness.state().cjk_loader.is_done() {
        assert!(
            Instant::now() < deadline,
            "字体后台线程 {FONT_TIMEOUT:?} 未完成"
        );
        harness.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    harness.run_steps(WARMUP_FRAMES);

    // 自检:schema 没加载成功的话,量到的是内置示例的帧成本 —— 数字看着正常,
    // 却跟 N 毫无关系.这条断言防的就是那个"量了个空帧".
    let loaded = harness
        .state()
        .sessions
        .values()
        .next()
        .expect("必有 session")
        .schema
        .configs
        .len();
    assert_eq!(loaded, n, "schema 没按预期加载,N={n} 的这组数据无效");

    let t = Instant::now();
    harness.run_steps(MEASURED_FRAMES);
    let ui = t.elapsed() / MEASURED_FRAMES as u32;

    let t = Instant::now();
    harness.render().expect("wgpu 离屏渲染失败");
    let render = t.elapsed();

    (ui, render)
}

#[test]
#[ignore = "量具而非门禁(计时断言跨机器不可移植);显式跑:cargo test --profile release-dev --test frame_cost_baseline_test -- --ignored --nocapture"]
fn frame_cost_scales_with_item_count() {
    // 「占 16.7ms 预算」只拿 UI pass 去除 —— 那是 app 自己的成本,也是虚拟化能砍掉的部分。
    // render 一栏不参与,它是量具的固定开销(见 `measure`)。
    println!("\nitems\tUI µs/帧\tUI µs/项\tUI 占 16.7ms\trender ms(量具,参考)");
    for n in SCAN {
        let (ui, render) = measure(n);
        let us = ui.as_secs_f64() * 1e6;
        println!(
            "{n}\t{us:.0}\t{:.2}\t\t{:.1}%\t\t{:.2}",
            us / n as f64,
            us / 1e3 / 16.7 * 100.0,
            render.as_secs_f64() * 1e3,
        );
    }
    println!("(本仓最大的示例 schema 是 examples/schema.style-gallery.toml,85 项)\n");
}
