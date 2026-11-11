//! 原生窗口几何的跨启动保留.
//!
//! 只在这一种情况下生效:**schema 里没写 `window` 段**.写了就整段归 schema
//! (ADR 0004),存档里那份不参与 —— 否则用户换了分辨率就会被一份看不见的旧状态
//! 压住,而 schema 里写着的东西反倒不作数.
//!
//! 存的是 egui 的**逻辑点**,与 `ViewportCommand::{InnerSize, OuterPosition}` 的
//! 单位一致,读回时原样发回去.eframe 自己那份 `WindowSettings` 存的是物理像素,
//! 走的是 `persist_window` —— 那条路读不受开关控制(app 构造之前就应用了),
//! 所以这里另存一份,不用它.

use eframe::egui;
use egui::NumExt as _;

/// 存档里放窗口几何的键.与 `configen.lang` 同一个命名空间,同一个 `app.ron`.
pub(super) const WINDOW_GEOMETRY_KEY: &str = "configen.window";

/// 一次会话结束时的窗口几何(单位:逻辑点).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WindowGeometry {
    pub inner_size: (f32, f32),
    /// 含标题栏/边框的外框尺寸.旧存档没有这个字段(`None`)时只能按 inner 估算.
    #[serde(default)]
    pub outer_size: Option<(f32, f32)>,
    /// 外框左上角的屏幕坐标 —— 与 `ViewportCommand::OuterPosition` 同一语义.
    pub position: (f32, f32),
}

impl WindowGeometry {
    /// 数值本身说不通(非有限 / 非正尺寸)时整份作废,免得把窗口设成 0×0.
    pub(super) fn is_sane(&self) -> bool {
        let (w, h) = self.inner_size;
        let (x, y) = self.position;
        w.is_finite()
            && h.is_finite()
            && x.is_finite()
            && y.is_finite()
            && w > 0.0
            && h > 0.0
            && self
                .outer_size
                .is_none_or(|(ow, oh)| ow.is_finite() && oh.is_finite() && ow > 0.0 && oh > 0.0)
    }
}

/// 把记住的几何收进显示器范围:尺寸先缩到最大那块屏,位置落在交集最大的那块屏上.
///
/// 返回 `None` 表示**不恢复**:位置与所有显示器都不相交(拔掉副屏的典型后果)——
/// 照搬的话窗口会跑到屏幕外,而用户没有任何办法把它拖回来.
///
/// `monitors` 为空(NativeOptions 阶段 / 某些环境下拿不到)时不做判断,原样返回.
pub(super) fn fit_into_monitors(
    geo: WindowGeometry,
    monitors: &[egui::Rect],
) -> Option<(egui::Vec2, Option<egui::Pos2>)> {
    if !geo.is_sane() {
        return None;
    }
    let mut size = egui::vec2(geo.inner_size.0, geo.inner_size.1);
    let pos = egui::pos2(geo.position.0, geo.position.1);
    if monitors.is_empty() {
        return Some((size, Some(pos)));
    }

    let largest = monitors
        .iter()
        .map(|m| m.size())
        .reduce(|a, b| a.max(b))
        .unwrap_or(size);
    size = size.at_most(largest).at_least(egui::vec2(1.0, 1.0));

    // 位置是**外框**左上角,判断可见性与收回边界都得用外框尺寸;
    // 用 inner 会把标题栏算丢,窗口底部仍会露出屏幕.
    let outer = geo
        .outer_size
        .map(|(w, h)| egui::vec2(w, h))
        .unwrap_or(size);
    let window = egui::Rect::from_min_size(pos, outer);
    let (monitor, overlap) = monitors
        .iter()
        .map(|m| (*m, window.intersect(*m).area()))
        .fold(
            (monitors[0], 0.0),
            |best, cur| if cur.1 > best.1 { cur } else { best },
        );
    if overlap <= 0.0 {
        return Some((size, None));
    }
    // 窗口比显示器还大时上界会小于下界,`max(ZERO)` 把它压成"贴着左上角".
    let slack = (monitor.size() - outer).max(egui::Vec2::ZERO);
    let pos = pos.clamp(monitor.min, monitor.min + slack);
    Some((size, Some(pos)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mons() -> Vec<egui::Rect> {
        // 主屏 0..1440,副屏接在右边 1440..2880(模拟外接显示器).
        vec![
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1440.0, 900.0)),
            egui::Rect::from_min_size(egui::pos2(1440.0, 0.0), egui::vec2(1440.0, 900.0)),
        ]
    }

    #[test]
    fn a_window_that_still_fits_is_restored_verbatim() {
        let geo = WindowGeometry {
            inner_size: (800.0, 600.0),
            outer_size: None,
            position: (100.0, 80.0),
        };
        let (size, pos) = fit_into_monitors(geo, &mons()).expect("应当恢复");
        assert_eq!(size, egui::vec2(800.0, 600.0));
        assert_eq!(pos, Some(egui::pos2(100.0, 80.0)));
    }

    #[test]
    fn a_window_on_a_disconnected_monitor_is_not_repositioned() {
        let geo = WindowGeometry {
            inner_size: (800.0, 600.0),
            outer_size: None,
            // 副屏拔掉之后这里没有任何显示器.
            position: (5000.0, 200.0),
        };
        let (size, pos) = fit_into_monitors(geo, &mons()).expect("尺寸还能用");
        assert_eq!(size, egui::vec2(800.0, 600.0));
        assert_eq!(
            pos, None,
            "位置应当放弃,交给默认摆放 —— 否则窗口永久在屏幕外"
        );
    }

    #[test]
    fn a_window_hanging_off_the_edge_is_pulled_back() {
        let geo = WindowGeometry {
            inner_size: (800.0, 600.0),
            outer_size: None,
            position: (1000.0, 700.0),
        };
        let (_, pos) = fit_into_monitors(geo, &mons()).expect("应当恢复");
        let pos = pos.expect("还有交集,位置可用");
        assert_eq!(pos, egui::pos2(640.0, 300.0), "右下角要贴回主屏内");
    }

    #[test]
    fn a_window_larger_than_any_monitor_is_shrunk() {
        let geo = WindowGeometry {
            inner_size: (4000.0, 3000.0),
            outer_size: None,
            position: (0.0, 0.0),
        };
        let (size, _) = fit_into_monitors(geo, &mons()).expect("应当恢复");
        assert_eq!(size, egui::vec2(1440.0, 900.0));
    }

    #[test]
    fn nonsense_geometry_is_dropped_entirely() {
        for geo in [
            WindowGeometry {
                inner_size: (0.0, 600.0),
                outer_size: None,
                position: (0.0, 0.0),
            },
            WindowGeometry {
                inner_size: (f32::NAN, 600.0),
                outer_size: None,
                position: (0.0, 0.0),
            },
            WindowGeometry {
                inner_size: (800.0, 600.0),
                outer_size: None,
                position: (f32::INFINITY, 0.0),
            },
        ] {
            assert!(
                fit_into_monitors(geo, &mons()).is_none(),
                "{geo:?} 不该被恢复"
            );
        }
    }

    #[test]
    fn without_monitor_information_the_geometry_is_taken_as_is() {
        let geo = WindowGeometry {
            inner_size: (800.0, 600.0),
            outer_size: None,
            position: (5000.0, 200.0),
        };
        let (_, pos) = fit_into_monitors(geo, &[]).expect("拿不到显示器就不判断");
        assert_eq!(pos, Some(egui::pos2(5000.0, 200.0)));
    }
    /// 位置是外框坐标,收回边界时必须算上标题栏高度.
    #[test]
    fn title_bar_is_counted_when_pulling_the_window_back() {
        let geo = WindowGeometry {
            inner_size: (800.0, 600.0),
            outer_size: Some((800.0, 628.0)),
            position: (1000.0, 700.0),
        };
        let (size, pos) = fit_into_monitors(geo, &mons()).expect("应当恢复");
        assert_eq!(size, egui::vec2(800.0, 600.0));
        assert_eq!(
            pos,
            Some(egui::pos2(640.0, 272.0)),
            "外框底部 700+628 超出 900,必须按外框高度收回到 272"
        );
    }
}
