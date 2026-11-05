use std::path::{Path, PathBuf};

use super::ConfigApp;
use super::notifications;

use super::{Manifest, ManifestEntry, SCHEMA_FILE_EXTS, ToastKind};

use crate::i18n::{t, t_fmt};
use crate::io::{load_schema_for, save_manifest};
use crate::schema::expand_tilde;

impl ConfigApp {
    /// 用户在菜单 / 侧栏点 + 时调用:弹文件选择 → 调 `add_schema_path` 添加 → 保存到 disk.
    /// 完成后立即激活新的 tab.
    pub fn add_schema_via_dialog(&mut self) {
        if self.legacy_mode {
            notifications::show_toast_error(self, t(self.lang, "manifest.add_needs_manifest_mode"));
            return;
        }
        if !self.manifest.edits_allowed() {
            notifications::show_toast_error(self, t(self.lang, "manifest.locked_add"));
            return;
        }
        let path = match rfd::FileDialog::new()
            .set_title(t(self.lang, "dialog.pick_schema"))
            .add_filter("Schema", SCHEMA_FILE_EXTS)
            .pick_file()
        {
            Some(p) => p,
            None => return,
        };
        self.add_schema_path(path);
    }

    /// 给定路径添加 schema 到 manifest.
    ///
    /// 与 `add_schema_via_dialog` 拆分的目的:把"弹文件选择"这一 native dialog
    /// 调用与"添加 + 校验 + 写盘"逻辑分离,后者是纯 Rust,可在 integration test
    /// 里直接调用验证 H-SCHEMA-2 修复(坏 schema 不再被静默添加).
    ///
    /// 前置条件:`!self.legacy_mode` 且 `manifest.edits_allowed()`.
    /// 违反前置时静默 no-op,调用方应先检查或自行处理 toast.
    pub fn add_schema_path(&mut self, path: PathBuf) {
        if self.legacy_mode || !self.manifest.edits_allowed() {
            return;
        }
        // 1. 校验能解析 — H-SCHEMA-2 修复:之前 `let _ = load_schema_for(&path)`
        // 完全丢弃结果,坏 schema(整体 JSON/TOML 反序列化失败 / 路径冲突 /
        // 文件不可读)会被静默添加进 manifest,等 activate 后 UI 才弹警告,
        // 用户体验灾难 — 选了坏文件后"成功"提示,但 tab 激活看到 default schema.
        //
        // 现在拦截致命警告(Parse / Read / PathConflict).FormatPathMismatch
        // 是用户故意写的不匹配(output.format vs path 扩展名),继续允许,
        // UI 路径(`schema_load_warning`)会自己弹软警告.
        let (_schema, _source, load_warning) = load_schema_for(&path);
        if let Some(w) = load_warning.as_ref() {
            use crate::schema::SchemaLoadWarningKind as K;
            if matches!(w.kind, K::Parse | K::Read | K::PathConflict) {
                notifications::show_toast_error(
                    self,
                    t_fmt(
                        self.lang,
                        "manifest.add_rejected",
                        &[
                            ("kind", &format!("{:?}", w.kind)),
                            ("err", &w.detail.render(self.lang)),
                        ],
                    ),
                );
                return;
            }
        }
        // 2. 派生 id
        let abs = expand_tilde(&path);
        let name = abs
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("schema")
            .to_string();
        // 同一份 schema 已在 manifest 里:不再加第二条,直接把那个 tab 切出来.
        //
        // 加第二条的后果不是"多一个视图":两个 session 写**同一个** output 文件,
        // 谁最后保存谁赢,而另一边界面上的值不会跟着变(它只信自己的内存)——
        // 用户在 A 里改的字,在 B 里看不到,下一次在 B 保存就静默没了.
        // 多出来的 tab 与侧栏条目还都叫同一个名字,更分不清谁是谁.
        //
        // 比的是**解析后**的路径,不是 `entry.path` 的字面值:manifest 里常写成
        // `./schema.json`,而 `/tmp/x` 与 `/private/tmp/x`(macOS symlink)也是同一个文件.
        // 按字面值比,这两种写法会绕过查重,又回到两个 session 抢一个 output.
        let manifest_dir = self.manifest_loaded_path.as_deref().and_then(Path::parent);
        let target = crate::watcher::canonicalize_path(&abs);
        if let Some(existing) =
            self.manifest.schemas.iter().find(|e| {
                crate::watcher::canonicalize_path(&e.resolved_path(manifest_dir)) == target
            })
        {
            let id = existing.id.clone();
            notifications::show_toast(
                self,
                t_fmt(self.lang, "manifest.already_added", &[("name", &name)]),
                ToastKind::Info,
            );
            self.activate(&id);
            return;
        }
        let base_id = Manifest::derive_id(&abs, Some(&name));
        let id = self.manifest.unique_id(&base_id);
        let entry = ManifestEntry {
            id: id.clone(),
            name: name.clone(),
            path: abs.clone(),
        };
        self.manifest.schemas.push(entry);
        self.manifest.version = crate::schema::MANIFEST_VERSION;
        // 3. 保存到 disk. 写到"实际加载成功"的路径(读到哪写到哪).
        let Some(write_path) = self.manifest_loaded_path.clone() else {
            notifications::show_toast_error(self, t(self.lang, "manifest.not_loaded"));
            return;
        };
        match save_manifest(&self.manifest, &write_path) {
            Ok(()) => notifications::show_toast(
                self,
                t_fmt(self.lang, "manifest.added_schema", &[("name", &name)]),
                ToastKind::Success,
            ),
            Err(e) => {
                let msg = t_fmt(
                    self.lang,
                    "manifest.save_failed",
                    &[("err", &e.to_string())],
                );
                notifications::show_toast_error(self, msg);
                // 回滚
                self.manifest.schemas.pop();
                return;
            }
        }
        // 4. 激活新 tab
        self.activate(&id);
    }

    /// 从 manifest 移除 schema.同时关闭 tab(自动)并写盘.
    ///
    /// ROUND-3a UX-1:对应 session 有未保存编辑时,不再静默 close_tab 后丢弃 —
    ///   把 id push 到 `pending_schema_removals`,由 `modals::render_remove_schema_confirm`
    ///   弹二次确认.用户点"确认"才调 `confirm_remove_schema_from_manifest` 真正写盘;
    ///   "取消"则只把 pending 项移除,不动 manifest.
    ///   legacy 模式只有一个 schema,根本进不了这个路径,无需考虑.
    pub fn remove_schema_from_manifest(&mut self, id: &str) {
        if self.legacy_mode {
            return;
        }
        if !self.manifest.edits_allowed() {
            notifications::show_toast_error(self, t(self.lang, "manifest.locked_remove"));
            return;
        }
        let has_unsaved = self
            .sessions
            .get(id)
            .map(|s| s.has_unsaved_changes())
            .unwrap_or(false);
        if has_unsaved && !self.pending_schema_removals.iter().any(|p| p == id) {
            self.pending_schema_removals.push(id.to_string());
            return;
        }
        // 没有未保存编辑,或者已经在 pending 队列里(重复点击幂等).
        if has_unsaved {
            return;
        }
        self.do_remove_schema_from_manifest(id);
    }

    /// 用户在确认弹窗里点了"确认移除"后调用,真正执行 close_tab + retain + save_manifest.
    /// 与 `remove_schema_from_manifest` 的差异:不再二次弹确认.
    pub fn confirm_remove_schema_from_manifest(&mut self, id: &str) {
        self.pending_schema_removals.retain(|p| p != id);
        if self.legacy_mode || !self.manifest.edits_allowed() {
            return;
        }
        self.do_remove_schema_from_manifest(id);
    }

    /// 取消 pending schema 移除确认(用户点弹窗的"取消"按钮或 × 关闭).
    pub fn cancel_remove_schema_from_manifest(&mut self, id: &str) {
        self.pending_schema_removals.retain(|p| p != id);
    }

    /// 把二次确认弹窗的裁决落下去:**先确认(真正写盘),再取消**.
    ///
    /// 抽成方法是为了让它能被真正驱动 —— `render_*` 拿不到 egui 上下文就没法在测试里
    /// 点按钮,而这段顺序恰恰是出过问题的地方:**必须按 id,不能按弹窗快照里的下标**.
    ///
    /// 原因在 [`Self::confirm_remove_schema_from_manifest`] 会把自己那条 retain 掉,
    /// 队列随之缩短,先前记下的下标就全错位了:队列是 `[A, B]` 时确认 A、取消 B,
    /// 取消那条算出的下标已经越界(剩下只有 `[B]`),于是**什么都没删** —— 弹窗下一帧
    /// 原样回来,点几次取消都关不掉.
    pub fn apply_remove_decisions(&mut self, confirmed: &[String], cancelled: &[String]) {
        for id in confirmed {
            self.confirm_remove_schema_from_manifest(id);
        }
        for id in cancelled {
            self.cancel_remove_schema_from_manifest(id);
        }
    }

    /// 实际执行 schema 移除:retain → save_manifest → close_tab → toast.
    /// 写盘失败时把 entry 插回原位置,内存与磁盘都不动;tab 也不关.
    /// `remove_schema_from_manifest` 与 `confirm_remove_schema_from_manifest` 共用.
    fn do_remove_schema_from_manifest(&mut self, id: &str) {
        let Some(pos) = self.manifest.schemas.iter().position(|e| e.id == id) else {
            notifications::show_toast_error(
                self,
                t_fmt(self.lang, "manifest.id_not_found", &[("id", id)]),
            );
            return;
        };
        let Some(write_path) = self.manifest_loaded_path.clone() else {
            notifications::show_toast_error(self, t(self.lang, "manifest.not_loaded"));
            return;
        };
        let entry = self.manifest.schemas.remove(pos);
        match save_manifest(&self.manifest, &write_path) {
            Ok(()) => {
                if self.open_tabs.contains(id) {
                    self.close_tab(id);
                }
                notifications::show_toast(
                    self,
                    t(self.lang, "manifest.removed_schema"),
                    ToastKind::Info,
                );
            }
            Err(e) => {
                // 回滚:磁盘没删成,内存里也不能少 —— 否则下次成功写 manifest
                // 会把这笔没生效的移除真正写进去.
                self.manifest.schemas.insert(pos, entry);
                let msg = t_fmt(
                    self.lang,
                    "manifest.save_failed",
                    &[("err", &e.to_string())],
                );
                notifications::show_toast_error(self, msg);
            }
        }
    }
}
