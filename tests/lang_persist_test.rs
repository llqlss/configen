//! 界面语言的持久化:切过语言之后重启窗口,该恢复的不该丢.
//!
//! 这里测的是 `ConfigApp::save` / `ConfigApp::restore_lang` 这一对,
//! 判定规则本身(manifest 与用户选择谁说了算)在 `src/i18n.rs` 里单独测过.
//!
//! 用内存版 `Storage` 而不是真的写文件:eframe 的存档格式是它自己的事,
//! 这里只该关心"存进去的能不能原样读回来".

use configen::app::ConfigApp;
use configen::i18n::Lang;
use eframe::Storage as _;

/// 内存版 `eframe::Storage` —— 不碰磁盘,不残留状态.
#[derive(Default)]
struct MemStorage(std::collections::HashMap<String, String>);

impl eframe::Storage for MemStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_string(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

/// 造一个 manifest,只在 `[ui]` 段里写语言.
fn app_with_manifest_language(raw: &str) -> ConfigApp {
    let mut app = ConfigApp::new_for_test();
    app.manifest.ui = Some(configen::schema::UiConfig {
        language: Some(raw.to_string()),
        ..Default::default()
    });
    app
}

/// 存一次再重启,语言要原样回来 —— 这是整个特性的最低要求.
#[test]
fn the_language_survives_a_restart() {
    let mut storage = MemStorage::default();

    let mut app = ConfigApp::new_for_test();
    app.lang = Lang::En;
    eframe::App::save(&mut app, &mut storage);

    let mut restarted = ConfigApp::new_for_test();
    restarted.restore_lang(Some(&storage));

    assert_eq!(restarted.lang, Lang::En, "存过英文,重启就该是英文");
}

/// 从没存过的全新用户落回默认中文,而不是被某种"空 = 英文"的默认值带走.
#[test]
fn a_fresh_install_starts_in_chinese() {
    let storage = MemStorage::default();

    let mut app = ConfigApp::new_for_test();
    app.restore_lang(Some(&storage));

    assert_eq!(app.lang, Lang::Zh);
}

/// **A3 的核心**:manifest 里写了语言、用户在界面上又改过 —— 重启后听用户的.
///
/// 走的是真实的两段式:先启动一次让 manifest 生效(这一步同时记下"manifest 当时
/// 写的是什么"),再切语言、重启.少了第一段就测不出东西 —— 存档里那份"上次的
/// manifest 值"是空的,判定会误以为配置刚被人改过.
///
/// 缺了这一条,`restore_lang` 写成"manifest 有值就用 manifest"也能让其余全绿.
#[test]
fn a_manual_choice_survives_an_unchanged_manifest() {
    let mut storage = MemStorage::default();

    let mut first = app_with_manifest_language("en");
    first.restore_lang(Some(&storage));
    assert_eq!(first.lang, Lang::En, "前提:manifest 里的 en 首次生效");

    first.lang = Lang::Zh; // 用户不服 manifest,自己切了中文
    eframe::App::save(&mut first, &mut storage);

    let mut restarted = app_with_manifest_language("en");
    restarted.restore_lang(Some(&storage));

    assert_eq!(restarted.lang, Lang::Zh, "manifest 没变,就该听用户的");
}

/// 用户改了 manifest 里的语言 —— 这次算"新要求",压过上次存的选择.
///
/// 与上一条配对:两条一起才钉住"变的才复位"里的那个"变".
///
/// 存档里存下的用户选择是**英文**,而 manifest 从 en 改成 zh —— 于是"听用户的"
/// 与"按 manifest 复位"给出**不同**的答案,这条才真的在测复位.
#[test]
fn changing_the_manifest_resets_the_language() {
    let mut storage = MemStorage::default();

    let mut first = app_with_manifest_language("en");
    first.restore_lang(Some(&storage));
    eframe::App::save(&mut first, &mut storage); // 用户没干预,存下的选择就是 en

    // 后来用户把 manifest 里的 en 改成了 zh
    let mut restarted = app_with_manifest_language("zh");
    restarted.restore_lang(Some(&storage));

    assert_eq!(
        restarted.lang,
        Lang::Zh,
        "manifest 换了语言,该按新的来,而不是继续用存档里的 en"
    );
}

/// 存档里塞了个认不出的值(改坏了 / 降级自更早的版本),不该把窗口带崩,
/// 落回默认中文即可.
#[test]
fn a_corrupt_saved_value_falls_back_to_chinese() {
    let mut storage = MemStorage::default();
    storage.set_string("configen.lang", "klason".to_string());

    let mut app = ConfigApp::new_for_test();
    app.restore_lang(Some(&storage));

    assert_eq!(app.lang, Lang::Zh);
}

/// 没有 storage(eframe 拿不到存档目录时的正常分支)不该 panic.
#[test]
fn a_missing_storage_is_not_a_crash() {
    let mut app = ConfigApp::new_for_test();
    app.restore_lang(None);
    assert_eq!(app.lang, Lang::Zh);
}
