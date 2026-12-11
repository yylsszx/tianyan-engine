//! 史记：全局编年事件（文言短句，模拟自身生成，非模板外置文本）。

use serde::{Deserialize, Serialize};

pub const E_MAX: usize = 640;

/// 事件类型。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub tick: u32,
    /// 0创世 1建邑 2发明 3战争 4会盟 5分裂 6饥荒 7大疫 8亡国 9大同 10民数 11通衢 12立仓
    pub kind: u8,
    /// 0-3 重要度。
    pub sev: u8,
    pub x: u16,
    pub y: u16,
    /// 相关文明 id（-1 = 无）。
    pub civ: i16,
    pub text: String,
}

/// 事件类型名（UI 图例）。
pub const EVENT_NAMES: [&str; 13] = [
    "创世", "建邑", "发明", "战争", "会盟", "分裂", "饥荒", "大疫", "亡国", "大同", "民数",
    "通衢", "立仓",
];

#[macro_export]
macro_rules! chronicle {
    // 在 Sim 内部便捷提交事件
    ($self:ident, $kind:expr, $sev:expr, $x:expr, $y:expr, $civ:expr, $($arg:tt)*) => {{
        let t: u32 = $self.tick;
        let x: u16 = $x;
        let y: u16 = $y;
        let c: i16 = $civ;
        let text: String = format!($($arg)*);
        if $self.events.len() >= $crate::chronicle::E_MAX {
            $self.events.remove(0);
        }
        $self.events.push($crate::chronicle::Event {
            tick: t,
            kind: $kind,
            sev: $sev,
            x,
            y,
            civ: c,
            text,
        });
    }};
}
