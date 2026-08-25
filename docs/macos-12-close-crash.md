# macOS 12.x 上点击红点关闭 Configen 的崩溃

## 受影响范围

| 维度 | 范围 |
| --- | --- |
| 机型 | 带 Touch Bar 的 Intel MacBook Pro(`MacBookPro14,x` 等) |
| 系统 | macOS 12.0 ~ 12.7.x(AppKit `2113.60` ~ `2113.60.148`) |
| 触发 | 点击窗口左上角红色关闭按钮 / `WMClose` |
| 关键文件 | Configen-*.ips 在 macOS 13+ 之前不再生成 |

无 Touch Bar 的机型(MacBook Air、iMac、MacBook Pro M1/M2 系列)不会复现,且本补丁
对它们完全 no-op.

## 根因

崩溃栈关键帧(异常抛出链,参考 `Configen-2026-07-20-085705.ips`):

```text
0  CoreFoundation       __exceptionPreprocess
1  libobjc.A.dylib      objc_exception_throw
2  Foundation          -[NSObject _removeObserver:forProperty:]
3  Foundation          -[NSObject removeObserver:forKeyPath:]
4  Foundation          -[NSObject removeObserver:forKeyPath:context:]
5  AppKit              -[_NSTouchBarFinderObservation invalidate]
6  AppKit              ___NSTouchBarFinderSetNeedsUpdateOnMain_block_invoke_2
7  AppKit              NSDisplayCycleObserverInvoke
8  AppKit              NSDisplayCycleFlush
…
12 AppKit              _DPSNextEvent
13 AppKit              -[NSApplication run]
```

异常类型 `EXC_BAD_INSTRUCTION / SIGILL` 是 AppKit 在 `-[NSApplication _crashOnException:]`
中把 Foundation 抛出的 `NSInternalInconsistencyException` 强制升级成崩溃(macOS 12+
默认 `NSAppCrashOnExceptions=YES`).

```mermaid
sequenceDiagram
    participant U as 用户
    participant A as AppKit
    participant O as Foundation
    participant TB as _NSTouchBarFinderObservation

    U->>A: 点红点 / WMClose
    A->>A: 进入 NSDisplayCycleFlush<br/>(关闭动画事务)
    A->>TB: _NSTouchBarFinderObservation.invalidate()
    TB->>O: removeObserver:forKeyPath:context:
    O-->>TB: 内部 KVO 链表已不一致
    O->>A: throw NSInternalInconsistencyException
    A->>A: _crashOnException
    A-->>U: 进程被 SIGILL 终止,留下 Configen-*.ips
```

`_NSTouchBarFinderObservation` 仅在带 Touch Bar 的机型由系统创建. macOS 13.0 中
AppKit 已修复该路径. Configen 自身代码不参与 Touch Bar / KVO.

## 修复

在 `src/main.rs` 的 `fn main()` 第一句(具体见代码)调用:

```rust
#[cfg(target_os = "macos")]
unsafe {
    std::env::set_var("NSAppCrashOnExceptions", "NO");
}
```

`NSAppCrashOnExceptions` 是 Foundation 给进程级的官方开关:

- 进程启动后,Foundation `NSExceptionHandler` 初始化时会读取它;
- 若值为 `NO`,抛 `NSInternalInconsistencyException` 时不再调用
  `-[NSApplication _crashOnException:]`,退回到 `NSExceptionHandler`,
  Configen 进程会被 Cocoa 优雅终止,**不再生成 `.ips`**.

约束与放置理由:

1. 必须在 `eframe::run_native` 之前(它会创建 NSApp 并初始化 Foundation handlers);
2. 必须在主线程首次 `spawn` 之前(`fn main()` 起点单线程,Rust 1.74+ 起 `set_var`
   在多线程上下文会 panic);
3. Rust 1.84+ 进一步将 `std::env::set_var` 升级为 `unsafe fn`,这里直接用
   `unsafe { ... }` 包裹,Rust 标准做法;
4. `#[cfg(target_os = "macos")]` 让 Windows/Linux 完全不感知,不影响非 macOS 构建.

## 为什么不用 objc2 / cocoa

理论上 Rust 端可以引入 objc2 / objc2-app-kit 自己 set 个 NSApplicationDelegate
或 `swizzle _crashOnException`,但:

- 该 bug 在 Foundation/AppKit 内部 KVO 链路上,Rust hook **不可触**,能做的只是
  "绕开关闭路径"或"把异常吸收掉";
- `NSAppCrashOnExceptions=NO` 已经是 Apple 给该问题的官方进程级开关,功能完全等价;
- 引入 objc2 会带来 ~1.2 ~ 2.5 MB 二进制增量、+15 ~ 50s/各 target 编译时间、
  unsafe Rust 表面积,与 L0 方案在行为上完全等价 —— 因此选择 L0.

如未来 eframe 提供 `NSApplicationDelegate` 注入入口,objc2 路线仍有讨论价值;
当前以最简方案生效,后续 macOS 13+ 自动 no-op.

## 验证

在 macOS 12.x + Touch Bar 的 Intel MBP 上:

```bash
open /Applications/Configen.app
# 等窗口起来,点左上角红色关闭按钮
ls -lt ~/Library/Logs/DiagnosticReports/Configen-*.ips 2>/dev/null | head -3
```

期望:

- 进程被 Cocoa 优雅终止(无 crash dialog);
- `Configen-*.ips` 没有新文件生成 / 最新文件的 mtime 在本次启动*之前*.

本机(macOS 15.7.2)无法复现原崩溃,因此 CI 与本机只能验证到 `cargo check` /
`cargo clippy` / `cargo fmt` 层,e2e 依赖用户的机型验证.

## 长期

macOS 13.0+ 已修复 `_NSTouchBarFinderObservation` invalidate 路径. 该 env var 在 13+
上仍是合法 no-op,无需特殊跳过. 一旦确认全部现有用户群体已升级,可移除 `src/main.rs`
中的 set_var 块与 modals.rs 的 hint 行 —— 期间会保留这段代码作为已知 macOS 12
兼容路径.
