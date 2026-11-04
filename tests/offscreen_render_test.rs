//! 离屏渲染:把 app 渲成 PNG,做像素级验收时**不必开窗口**。
//!
//! 起因很具体:本仓原有的验收手段在「看起来对不对」这一环是空的。
//! `run_ui_headless`(`src/app/test_frame.rs`)只跑 egui 的布局与形状输出,
//! **不做字体栅格化**,所以它能断言"这一行文字是 xxx",却证明不了"它画出来长什么样";
//! 而配色 / 间距 / hover 这类东西 AX 树里根本没有。过去只能起真窗口截图 ——
//! 那会打断正在用电脑的人(2026-10-14 用户明确提出)。
//!
//! 这里补的就是那一环:`Harness` 内部同样是 `ctx.run_ui`,但把 `textures_delta`
//! 喂给真实的 wgpu 渲染器,于是**整帧真的被画出来了**,而全程没有窗口。
//!
//! # 为什么走 `build_eframe` 而不是 `build_ui`
//!
//! 为了**跑真实启动路径**:`ConfigApp::new_with(StartupOptions)` 是与 `main.rs`
//! 完全同一个构造函数,字体装配(`FontLoader`)、theme、样式全部走生产代码。
//! 它不吃 `eframe::CreationContext`(全仓 grep 零引用),所以不存在
//! "测试替身与真机不一致"的坑。eframe 0.36 的 `App` trait 正好是
//! `ui(&mut Ui, &mut Frame)` 形态,与 `Harness` 的驱动方式天然对齐。
//!
//! # 为什么默认 `#[ignore]`
//!
//! 它要初始化 wgpu(几百毫秒),而且**没有任何可失败的断言** —— 出图的目的是给人看,
//! 不是自动判定。放进默认 `cargo test` 只会白拖慢 1407 条测试。`cargo test` 仍会编译
//! 它,所以 `clippy --all-targets -D warnings` 照样覆盖得到。
//!
//! # 用法
//!
//! ```sh
//! cargo test --test offscreen_render_test -- --ignored --nocapture
//! # 换一份 schema(默认是视觉画廊):
//! CONFIGEN_RENDER_SCHEMA=examples/schema.example.toml \
//!     cargo test --test offscreen_render_test -- --ignored --nocapture
//! ```
//!
//! 出图固定在 `target/render-snapshots/<schema 文件名>.png`(在 .gitignore 内,
//! 不会污染仓库)。想比"改前 / 改后",自己先 `cp` 一份再重跑 —— 这是验收者的动作,
//! 不值得为它加一个环境变量。
//!
//! # 硬规则:output 必须被覆盖
//!
//! legacy 模式下 app 会按 schema 里写的 `output.path` 写盘,而示例 schema 写的是
//! `~/.config/configen/...` 这种**真实用户路径**。所以下面强制把 `output` 指到临时目录;
//! 同时 `--schema` 语义本来就是"强制 legacy 模式",连带绕开 `~/configen/manifest.toml`
//! 那条兜底发现路径 —— 见 `StartupOptions` 的 `force_legacy`。

use std::time::{Duration, Instant};

use configen::app::ConfigApp;
use configen::cli::StartupOptions;
use egui_kittest::Harness;

/// 默认渲染视觉画廊:它覆盖 preset / 间距 / 分隔线 / 字号权重,是像素验收信息量最大的一份。
/// 且它没有 `commands`(不会执行 shell),output 又会被下面覆盖掉。
const DEFAULT_SCHEMA: &str = "examples/schema.style-gallery.toml";
/// 与 schema 里 `[window]` 声明的尺寸一致,让出图等于真机首屏。
const SIZE: [f32; 2] = [1000.0, 800.0];

/// 字体在后台线程构建,是最慢的一环;给足余量,超时说明真的卡住了(而不是慢)。
const FONT_TIMEOUT: Duration = Duration::from_secs(15);

#[test]
#[ignore = "要初始化 wgpu 且无自动断言;显式跑:cargo test --test offscreen_render_test -- --ignored"]
fn render_app_to_png() {
    let crate_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let schema = match std::env::var("CONFIGEN_RENDER_SCHEMA") {
        Ok(p) => std::path::PathBuf::from(p),
        Err(_) => crate_root.join(DEFAULT_SCHEMA),
    };

    let out_dir = crate_root.join("target/render-snapshots");
    std::fs::create_dir_all(&out_dir).expect("创建 target/render-snapshots 失败");

    // 活着直到本测试结束 —— app 可能在帧中写它。
    let tmp = tempfile::TempDir::new().expect("创建临时目录失败");
    let opts = StartupOptions {
        schema: Some(schema.clone()),
        manifest: None,
        // 覆盖 schema 里的真实 output 路径,这是本文件顶部说的那条硬规则。
        output: Some(tmp.path().join("render-output.json")),
        log: None,
        ..Default::default()
    };

    let mut harness = Harness::builder()
        .wgpu()
        .with_size(SIZE)
        // 与 eframe 原生端一致:系统字体 provider 负责 CJK 字形兜底,否则出图全是豆腐块.
        .with_context_setup(|ctx| {
            ctx.add_font_provider(std::sync::Arc::new(
                egui_system_font_provider::SystemFontProvider::new(),
            ));
        })
        // 首帧字体还没装上,中文必然缺字形;0.37 起默认会因此 panic.
        .allow_missing_glyphs()
        .build_eframe(|_cc| ConfigApp::new_with(opts));

    // 字体没装进 ctx 之前,中文会渲染成一排豆腐块 —— 那样的 PNG 验收不了任何东西。
    // 用 `cjk_loader.is_done()` 判据而不是 sleep 固定时长:字体线程的耗时随本机负载浮动
    // (冷启动实测 350ms 上下,但没理由赌),等条件比等时间可靠。
    let deadline = Instant::now() + FONT_TIMEOUT;
    while !harness.state().cjk_loader.is_done() {
        assert!(
            Instant::now() < deadline,
            "字体后台线程 {FONT_TIMEOUT:?} 未完成"
        );
        harness.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    // 字体是中途 `set_fonts` 换上来的,再跑几帧让字形图集重建、布局回到稳定态。
    //
    // `CONFIGEN_RENDER_HOVER=x,y` 把指针停在那个**逻辑坐标**上再出图,用来验收
    // hover 态:egui 的 hover 不在 AX 树里,也不进 `FullOutput.shapes` 的文本,
    // 只有出图才看得见。必须**每帧注入** —— `Harness::_step` 每帧都
    // `input.take()`,`RawInput` 不会留到下一帧,只推一次的话出图那帧指针早没了。
    // 注入完直接 `render()`(渲上一帧的 shapes),不再 `run()` —— 那会把指针清掉。
    // `CONFIGEN_RENDER_LANG=en` 出英文界面.界面语言是这次要验的那一维,而它既不在
    // schema 里也不在别处 —— 只有中英两张图对照,才看得出「换了一半」这类漏改
    // (顶层菜单换了、子菜单没换).默认仍是中文,与不传这个变量时完全一致.
    if std::env::var("CONFIGEN_RENDER_LANG").is_ok_and(|v| v.eq_ignore_ascii_case("en")) {
        harness.state_mut().lang = configen::i18n::Lang::En;
    }

    match std::env::var("CONFIGEN_RENDER_HOVER") {
        Ok(raw) => {
            let (x, y) = raw
                .split_once(',')
                .and_then(|(x, y)| {
                    Some((x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))
                })
                .expect("CONFIGEN_RENDER_HOVER 应为 \"x,y\" 形式");
            for _ in 0..20 {
                harness
                    .input_mut()
                    .events
                    .push(egui::Event::PointerMoved(egui::pos2(x, y)));
                harness.step();
            }
        }
        Err(_) => {
            harness.run();
        }
    }

    let name = schema
        .file_stem()
        .expect("schema 路径没有文件名")
        .to_string_lossy();
    let png = out_dir.join(format!("{name}.png"));
    let img = harness.render().expect("wgpu 离屏渲染失败");
    let (w, h) = (img.width(), img.height());
    img.save(&png).expect("写 PNG 失败");

    println!("✓ {w}×{h} → {}", png.display());
}
