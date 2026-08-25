use configen::app::ConfigApp;
use configen::info::{NAME, VERSION};
use configen::schema::{effective_title, validate_window};

fn print_help() {
    println!("{NAME} {VERSION}");
    println!();
    println!("用法: {NAME} [选项]");
    println!();
    println!("选项:");
    println!("  -v, --version    显示版本号");
    println!("  -h, --help       显示本帮助");
    println!();
    println!("环境变量:");
    println!("  CONFIGEN_SCHEMA    指定 schema.json 路径");
    println!("  CONFIGEN_MANIFEST  指定 manifest.json 路径(最高优先级,override home/cwd)");
    println!("  CONFIGEN_QUIET=1 抑制启动期日志");
    println!();
    println!("启动时按 4 级顺序查找 schema.json:");
    println!("  1. $CONFIGEN_SCHEMA");
    println!("  2. 当前目录的 schema.json");
    println!("  3. 可执行文件同目录的 schema.json");
    println!("  4. ~/configen/schema.json");
    println!();
    println!("manifest.json 按相同的 4 级顺序查找(CONFIGEN_MANIFEST 优先):");
    println!("  1. $CONFIGEN_MANIFEST");
    println!("  2. 当前目录的 manifest.json");
    println!("  3. 可执行文件同目录的 manifest.json");
    println!("  4. ~/configen/manifest.json");
    println!("  未找到 → 走 legacy 单 schema 模式,不创建空 manifest.");
    println!();
    println!("快捷键: ? (在应用内打开帮助)");
}

/// Plan C: 直接 swizzle AppKit 的 `-_crashOnException:` 实现,使其不再触发
/// `_NSAppCrashOnExceptions=YES` 默认路径上的 `abort() -> EXC_BAD_INSTRUCTION / SIGILL`
/// 转而走 `process::exit(1)`,从而不再生成 `Configen-*.ips`.
///
/// 触发链路被阻断在最后一公里:Foundation 抛 NSException 后,AppKit 在
/// `-raise` 末尾会调 `-_crashOnException:`,我们的 swizzled impl 把这条入口
/// 替换为我们的 no-op.
#[cfg(target_os = "macos")]
mod macos_crash_swizzle {
    use std::ffi::{c_char, c_void};

    #[link(name = "objc", kind = "dylib")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn class_getInstanceMethod(class: *mut c_void, sel: *mut c_void) -> *mut c_void;
        fn method_setImplementation(method: *mut c_void, imp: *const c_void) -> *const c_void;
    }

    /// NSApplication._crashOnException: 默认实现会按下面顺序:
    ///   1. 调 NSGetUncaughtExceptionHandler()(macOS 12.6+ 已经不再触发)
    ///   2. `abort()` -> SIGILL
    ///
    /// 我们替换后: 第 1 步不变;但函数体里 abort 不会执行(因为我们 exit 了).
    unsafe extern "C" fn replacement_impl(
        _self: *mut c_void,
        _cmd: *mut c_void,
        _exception: *mut c_void,
    ) {
        let pid = std::process::id();
        // Audit 文件:看到这个表示 _crashOnException: 真的被调用过且被我们接管.
        // 不论后续 process::exit 是否成功,文件已经在磁盘上.
        let path = format!("/tmp/configen-intercepted.{pid}");
        let _ = std::fs::write(
            &path,
            format!(
                "intercepted -_crashOnException: at unix_ms={:?}\n",
                std::time::SystemTime::now()
            ),
        );
        // stderr 输出可能不被 GUI launch 接收,但保留作 self-test 通道.
        use std::io::Write;
        eprintln!(
            "[configen-guard] intercepted -[_NSTouchBarFinderObservation]/NSApplication _crashOnException: on PID={pid}, exiting cleanly"
        );
        let _ = std::io::stderr().flush();
        std::process::exit(1);
    }

    /// 在 `NSApplication` (以及其父类链上) 用 `class_getInstanceMethod` 找
    /// `-_crashOnException:` method,再用 `method_setImplementation` 替换.
    /// macOS 12.7.3 (AppKit 2113.60.148) 实测可以成功覆盖.
    pub unsafe fn install() -> Result<(), &'static str> {
        let class_c_name = b"NSApplication\0";
        let sel_name = b"_crashOnException:\0";
        // Rust 2024 edition 要求 unsafe op 在 unsafe block 内显式标.
        let (cls, sel, method, prev) = unsafe {
            let cls = objc_getClass(class_c_name.as_ptr() as *const c_char);
            if cls.is_null() {
                return Err("NSApplication class lookup failed");
            }
            let sel = sel_registerName(sel_name.as_ptr() as *const c_char);
            if sel.is_null() {
                return Err("_crashOnException: selector registration failed");
            }
            let method = class_getInstanceMethod(cls, sel);
            if method.is_null() {
                return Err(
                    "-_crashOnException: not present in NSApplication or its superclass chain",
                );
            }
            let new_imp: *const c_void = replacement_impl as *const c_void;
            let prev = method_setImplementation(method, new_imp);
            (cls, sel, method, prev)
        };
        let _ = (cls, sel, method); // keep alive
        eprintln!(
            "[configen-guard] swizzled -[NSApplication _crashOnException:], previous IMP={:?}",
            prev
        );
        // 写 audit 文件:ProgrammaticDetectability via /tmp;GUI launch 时 stderr
        // 不会进 ASL log(用户可见),所以 `/tmp/<tag>.<pid>` 是验证 swizzle
        // 是否成功装载的 directly visible 方式.
        let pid = std::process::id();
        let path = format!("/tmp/configen-guard.{pid}");
        let contents = format!(
            "swizzled at {}\nprev IMP = {:?}\n",
            std::env::var("APP_CONFIGEN_TIMING").unwrap_or_default(),
            prev
        );
        let _ = std::fs::write(&path, contents);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod macos_terminate_guard {
    //! macOS 12.x (带 Touch Bar 的 Intel MacBook Pro) 关闭崩溃抑制.
    //!
    //! 在 `fn main()` 入口注册一层 Foundation 的 uncaught exception handler.
    //!
    //! ## 背景
    //!
    //! 崩溃栈(见 `Configen-2026-07-20-*.ips`):
    //!   -[`_NSTouchBarFinderObservation invalidate`]
    //!     -> Foundation `removeObserver:forKeyPath:`
    //!     -> NSInternalInconsistencyException
    //!     -> `-_crashOnException` -> `EXC_BAD_INSTRUCTION / SIGILL`.
    //!
    //! ## 兜底 mechanism
    //! 公开 C API `NSSetUncaughtExceptionHandler` 接受一个 C function pointer.
    //! Foundation 在 raise uncaught NSException 时会先调它,默认是 NULL.
    //! 我们注册一个有值的 handler 之后,Foundation 会在调用我们 handler
    //! 之后 **不再触发** `-_crashOnException`,因此进程仅被 `std::process::exit`
    //! 收尾,不再有 SIGILL,也不会再生成 `Configen-*.ips`.
    //!
    //! 我们同时叠加两道兜底:
    //!   1. NSAppCrashOnExceptions=NO (env var):在 macOS 12.0 ~ 12.5 仍有效.
    //!   2. NSSetUncaughtExceptionHandler = Some(handler):在 macOS 12.6+ Foundation
    //!      不再读 env 时,这一道兜底几乎一定生效(Apple 公开 documented).

    use std::ffi::c_void;

    /// Foundation 公开 handler 签名:
    /// `typedef void (*NSExceptionHandler)(NSException *exception);`
    pub type NSExceptionHandler = unsafe extern "C" fn(*mut c_void);

    #[link(name = "Foundation", kind = "framework")]
    unsafe extern "C" {
        fn NSSetUncaughtExceptionHandler(handler: NSExceptionHandler);
    }

    /// Foundation 抛 uncaught `NSException` 时调用.
    ///
    /// 我们只:
    ///   - 输出一行 stderr 留 audit(强制 flush,免得进程被 exit 截断);
    ///   - `std::process::exit(1)`,让进程以普通退出码终止,不触发 `_crashOnException`
    ///     -> 不生成 `.ips`,不出现 Crash Reporter 弹窗.
    unsafe extern "C" fn handler(_exception: *mut c_void) {
        use std::io::Write;
        let pid = std::process::id();
        // We do NOT touch `exception` (it is an opaque NSException*). We only emit
        // a marker so the user can correlate with Console.app / launchctl.
        eprintln!("[configen-guard] catched NSException on PID={pid}, exiting cleanly");
        let _ = std::io::stderr().flush();
        std::process::exit(1);
    }

    /// 必须在 `NSApplication` 创建前调用. 单进程级别,只调一次.
    pub unsafe fn install() {
        // safe Rust 2024 要求 unsafe 操作必须在 unsafe block 中显式标.
        unsafe {
            NSSetUncaughtExceptionHandler(handler);
        }
    }
}

fn main() -> eframe::Result<()> {
    // macOS 12.x 上,带 Touch Bar 的 Intel MacBook 关闭窗口时,_NSTouchBarFinderObservation.invalidate
    // 会触发 NSInternalInconsistencyException,然后 _crashOnException 把它升级为 SIGILL
    // 生成 Configen-*.ips. 这里安装两层 Foundation 公开的兜底:
    //   Layer 1. NSAppCrashOnExceptions=NO (12.0 ~ 12.5 早期有效,12.6+ Apple 引入 hardcoded
    //            后该 env var 被忽略). 仍保留作为历史兼容.
    //   Layer 2. NSSetUncaughtExceptionHandler = Some(handler) — 在 macOS 12.7+ Foundation
    //            不读 env 时,这是真正生效的那一层.参见 `macos_terminate_guard` 模块.
    // `fn main()` 入口是单线程,Rust 1.74+ 起 set_var 在多线程上下文会 panic(1.84+ 升级为
    // unsafe fn),这里 unsafe 块是合规的.
    #[cfg(target_os = "macos")]
    unsafe {
        std::env::set_var("NSAppCrashOnExceptions", "NO");
        // Plan C 优先: swizzle -[_crashOnException:] 是真正生效的那一层.
        // Plan B (NSSetUncaughtExceptionHandler) 在 macOS 12.6+ 已被 AppKit 绕开,
        // 但因为 0 cost,仍作为 fallback 保留.
        // 任一成功即可;两者都成功无副作用.
        match macos_crash_swizzle::install() {
            Ok(()) => {
                std::env::set_var("NSAppCrashOnExceptions", "NO");
            }
            Err(err) => {
                eprintln!("[configen-guard] swizzle failed: {err}; falling back to Plan B");
                macos_terminate_guard::install();
            }
        }
    }
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 {
        match args[1].as_str() {
            "-v" | "--version" => {
                println!("{NAME} {VERSION}");
                return Ok(());
            }
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            other => {
                eprintln!("未知选项: {other}");
                std::process::exit(2);
            }
        }
    }

    let app = ConfigApp::new();
    // 兼容 legacy 模式:必有 active;多 session 模式可能为空(空 manifest).
    let schema_for_size = app.first_schema_or_default();
    let size = validate_window(schema_for_size.window);
    let title = effective_title(&schema_for_size).to_string();

    // 启动期视口:`inner_size` / `min_inner_size` / `resizable` / `always_on_top`
    // 都是已知信息,直接塞进 NativeOptions.
    //
    // `position` 例外:preset 模式需要 monitor 尺寸推导屏幕坐标,而 eframe 在
    // `run_native` 调用前拿不到 monitor 信息;preset 推迟到首帧,由 ConfigApp
    // 用 `pending_viewport_cmds` 发 `ViewportCommand::OuterPosition`.
    // 坐标模式(x, y)在本段直接 with_position(屏幕坐标,无需 monitor).
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([size.width, size.height])
        .with_min_inner_size([size.min_width, size.min_height])
        .with_resizable(size.resizable)
        .with_title(title)
        // 空 IconData 会阻止 eframe 注入默认图标,让 macOS 使用 .app 内的 icon.icns.
        .with_icon(eframe::egui::IconData::default());

    // 启动期:`with_always_on_top()` 在 egui 0.35 是无参数方法(总是开启),
    // 所以只能"开 / 不开"二选一.always_on_top=false 时不调用即可.
    if size.always_on_top {
        viewport = viewport.with_always_on_top();
    }

    if let (Some(x), Some(y)) = (size.x, size.y) {
        viewport = viewport.with_position(egui::pos2(x, y));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native("Configen", options, Box::new(|_cc| Ok(Box::new(app))))
}
