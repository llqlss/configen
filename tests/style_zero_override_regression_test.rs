//! 回归:字段级显式 `border_width = 0` / `radius = 0` 无法覆盖 preset 的默认值.
//!
//! `docs/style-guide.md` §2.2 写着两条承诺:
//! - 「`border_width <= 0` 等同无边框」;
//! - 「`background` / `border_color` / `border_width` / `radius` / … 都会覆盖 preset 默认值」.
//!
//! 实现里合并用的是 `if value > 0.0`,把 `Some(0)` 和 `None`(未写)混成了同一档.
//! 于是 `preset = "card"` + `border_width = 0` 仍然画着 1px 边框、`radius = 0`
//! 仍然是 4px 圆角 —— 作者写下的显式值被静默忽略.

use configen::schema::{ConfigGroup, ConfigItem, ConfigType, ItemResolvedView};

fn item_with(preset: &str) -> ConfigItem {
    let mut item = ConfigItem::new("k", "K", ConfigType::String, serde_json::json!("x"));
    item.preset = Some(preset.to_string());
    item
}

/// `border_width = 0` 要真的关掉 preset 的边框 —— 包括预构建 Frame 上的 stroke.
#[test]
fn an_explicit_zero_border_width_turns_off_the_preset_border() {
    let mut item = item_with("card");
    item.border_width = Some(0.0);
    let view = ItemResolvedView::for_item(&item);
    assert_eq!(
        view.style.border_width, 0.0,
        "显式 border_width=0 被忽略,仍用 card preset 的 1px"
    );
    assert_eq!(
        view.item_frame.stroke.width, 0.0,
        "预构建的 Frame 仍画着边框"
    );
}

/// `radius = 0` 要真的把 preset 的圆角抹平.
#[test]
fn an_explicit_zero_radius_squares_the_preset_corner() {
    let mut item = item_with("card");
    item.radius = Some(0.0);
    let view = ItemResolvedView::for_item(&item);
    assert_eq!(
        view.style.radius, 0.0,
        "显式 radius=0 被忽略,仍是 card preset 的 4px 圆角"
    );
    assert_eq!(view.item_frame.corner_radius, egui::CornerRadius::ZERO);
}

/// group 容器走同一套字段与同一份文档承诺,不能只在 item 上修.
#[test]
fn the_same_overrides_work_on_group_containers() {
    let mut group = ConfigGroup {
        key: "g".into(),
        label: "G".into(),
        preset: Some("card".into()),
        ..Default::default()
    };
    group.border_width = Some(0.0);
    group.radius = Some(0.0);
    let view = ItemResolvedView::for_group(&group);
    assert_eq!(
        view.style.border_width, 0.0,
        "group 的 border_width=0 被忽略"
    );
    assert_eq!(view.style.radius, 0.0, "group 的 radius=0 被忽略");
}
