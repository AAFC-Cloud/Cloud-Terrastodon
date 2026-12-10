use super::agent_chat_bubble_style::AgentChatBubbleStyle;
use eframe::egui::Color32;
use eframe::egui::CornerRadius;
use eframe::egui::Stroke;
use eframe::egui::Visuals;
use eframe::egui::ecolor::Hsva;

const FALLBACK_WINDOWS_ACCENT: Color32 = Color32::from_rgb(0, 120, 212);

/// Cohesive messenger bubble colors derived from the user's Windows accent preference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct AgentChatBubblePalette {
    pub user: AgentChatBubbleStyle,
    pub agent: AgentChatBubbleStyle,
    pub tool: AgentChatBubbleStyle,
    pub system: AgentChatBubbleStyle,
    pub error: AgentChatBubbleStyle,
}

impl AgentChatBubblePalette {
    /// Build a chat palette from the active OS accent preference and egui theme visuals.
    pub(super) fn for_visuals(visuals: &Visuals) -> Self {
        Self::from_user_accent(windows_user_accent_color(), visuals)
    }

    /// Build a chat palette from an explicit user accent color and theme visuals.
    pub(super) fn from_user_accent(user_accent: Color32, visuals: &Visuals) -> Self {
        let dark = visuals.dark_mode;
        let surface = visuals.panel_fill;
        let agent_accent = complementary_agent_color(user_accent);

        let user = AgentChatBubbleStyle {
            fill: blend(surface, user_accent, if dark { 0.28 } else { 0.18 }),
            stroke: Stroke::new(
                1.0,
                blend(surface, user_accent, if dark { 0.50 } else { 0.42 }),
            ),
            label: readable_label_color(user_accent, dark),
            corner_radius: CornerRadius {
                nw: 12,
                ne: 12,
                sw: 12,
                se: 4,
            },
        };

        let agent = AgentChatBubbleStyle {
            fill: blend(surface, agent_accent, if dark { 0.22 } else { 0.15 }),
            stroke: Stroke::new(
                1.0,
                blend(surface, agent_accent, if dark { 0.42 } else { 0.36 }),
            ),
            label: readable_label_color(agent_accent, dark),
            corner_radius: CornerRadius {
                nw: 12,
                ne: 12,
                sw: 4,
                se: 12,
            },
        };

        // Tool calls use a lightened variant of the agent's complementary hue so they stay
        // visibly tied to the assistant turn while receding behind primary replies.
        let tool_fill = if dark {
            blend(
                agent.fill,
                blend(agent_accent, Color32::WHITE, 0.55),
                0.14,
            )
        } else {
            blend(surface, agent_accent, 0.065)
        };
        let tool = AgentChatBubbleStyle {
            fill: tool_fill,
            stroke: Stroke::new(
                1.0,
                blend(surface, agent_accent, if dark { 0.28 } else { 0.22 }),
            ),
            label: blend(visuals.text_color(), agent.label, 0.72),
            corner_radius: CornerRadius::same(10),
        };

        let system = AgentChatBubbleStyle {
            fill: if dark {
                blend(surface, Color32::WHITE, 0.05)
            } else {
                blend(surface, Color32::from_gray(220), 0.35)
            },
            stroke: visuals.widgets.noninteractive.bg_stroke,
            label: visuals.weak_text_color(),
            corner_radius: CornerRadius::same(10),
        };

        let error_fg = visuals.error_fg_color;
        let error = AgentChatBubbleStyle {
            fill: blend(surface, error_fg, if dark { 0.16 } else { 0.08 }),
            stroke: Stroke::new(1.0, blend(surface, error_fg, if dark { 0.42 } else { 0.32 })),
            label: error_fg,
            corner_radius: CornerRadius::same(10),
        };

        Self {
            user,
            agent,
            tool,
            system,
            error,
        }
    }
}

fn complementary_agent_color(user_accent: Color32) -> Color32 {
    let hsva = Hsva::from(user_accent);
    if hsva.s < 0.12 {
        // When the user picks a neutral/gray Windows accent, give the agent a calm slate-teal
        // tone so both participants remain visually distinct.
        return Color32::from(Hsva::new(0.54, 0.38, 0.62, 1.0));
    }
    let opposite_hue = (hsva.h + 0.5).rem_euclid(1.0);
    let saturation = hsva.s.clamp(0.45, 0.80);
    let value = hsva.v.clamp(0.55, 0.85);
    Color32::from(Hsva::new(opposite_hue, saturation, value, 1.0))
}

fn readable_label_color(accent: Color32, dark_mode: bool) -> Color32 {
    let mut hsva = Hsva::from(accent);
    if dark_mode {
        hsva.v = hsva.v.clamp(0.78, 0.96);
        hsva.s = hsva.s.min(0.75);
    } else {
        hsva.v = hsva.v.clamp(0.24, 0.56);
        if hsva.s >= 0.12 {
            hsva.s = hsva.s.max(0.42);
        }
    }
    hsva.a = 1.0;
    Color32::from(hsva)
}

fn blend(base: Color32, tint: Color32, amount: f32) -> Color32 {
    let amount = amount.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| -> u8 {
        ((f32::from(a) * (1.0 - amount)) + (f32::from(b) * amount))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(
        mix(base.r(), tint.r()),
        mix(base.g(), tint.g()),
        mix(base.b(), tint.b()),
    )
}

#[cfg_attr(not(windows), allow(dead_code))]
fn color_from_abgr_dword(value: u32) -> Color32 {
    Color32::from_rgb(
        (value & 0xff) as u8,
        ((value >> 8) & 0xff) as u8,
        ((value >> 16) & 0xff) as u8,
    )
}

#[cfg_attr(not(windows), allow(dead_code))]
fn color_from_argb_dword(value: u32) -> Color32 {
    Color32::from_rgb(
        ((value >> 16) & 0xff) as u8,
        ((value >> 8) & 0xff) as u8,
        (value & 0xff) as u8,
    )
}

#[cfg(windows)]
fn windows_user_accent_color() -> Color32 {
    use std::sync::Mutex;
    use std::sync::OnceLock;
    use std::time::Duration;
    use std::time::Instant;

    const REFRESH_INTERVAL: Duration = Duration::from_secs(5);
    static CACHED: OnceLock<Mutex<(Instant, Color32)>> = OnceLock::new();

    let now = Instant::now();
    let cache = CACHED.get_or_init(|| Mutex::new((now, read_windows_accent_from_registry())));
    match cache.lock() {
        Ok(mut guard) => {
            if now.saturating_duration_since(guard.0) >= REFRESH_INTERVAL {
                let refreshed = read_windows_accent_from_registry();
                *guard = (now, refreshed);
            }
            guard.1
        }
        Err(_) => read_windows_accent_from_registry(),
    }
}

#[cfg(windows)]
fn read_windows_accent_from_registry() -> Color32 {
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::w;

    type Hkey = *mut c_void;
    const HKEY_CURRENT_USER: Hkey = (-2147483647_i32 as isize) as Hkey;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            hkey: Hkey,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut c_void,
            pcb_data: *mut u32,
        ) -> u32;
    }

    fn read_dwm_dword(value_name: *const u16) -> Option<u32> {
        let mut value = 0_u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: `HKEY_CURRENT_USER` is a predefined root key; `value` and `size` point to
        // initialized stack storage matching `RRF_RT_REG_DWORD`.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\DWM"),
                value_name,
                RRF_RT_REG_DWORD,
                null_mut(),
                (&raw mut value).cast::<c_void>(),
                &raw mut size,
            )
        };
        (status == ERROR_SUCCESS && size == std::mem::size_of::<u32>() as u32).then_some(value)
    }

    if let Some(accent) = read_dwm_dword(w!("AccentColor")) {
        return color_from_abgr_dword(accent);
    }
    if let Some(colorization) = read_dwm_dword(w!("ColorizationColor")) {
        return color_from_argb_dword(colorization);
    }
    FALLBACK_WINDOWS_ACCENT
}

#[cfg(not(windows))]
fn windows_user_accent_color() -> Color32 {
    FALLBACK_WINDOWS_ACCENT
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relative_luminance(color: Color32) -> f32 {
        0.2126 * f32::from(color.r())
            + 0.7152 * f32::from(color.g())
            + 0.0722 * f32::from(color.b())
    }

    #[test]
    fn decodes_windows_dwm_abgr_and_argb_dwords() {
        // AccentColor is stored as 0xAABBGGRR; Windows Blue #0078D4 -> 0xFFD47800.
        assert_eq!(
            color_from_abgr_dword(0xFFD4_7800),
            Color32::from_rgb(0x00, 0x78, 0xD4)
        );
        // ColorizationColor is stored as 0xAARRGGBB.
        assert_eq!(
            color_from_argb_dword(0xC400_78D4),
            Color32::from_rgb(0x00, 0x78, 0xD4)
        );
    }

    #[test]
    fn agent_uses_complementary_hue_and_tools_use_lightened_agent_color() {
        for visuals in [Visuals::light(), Visuals::dark()] {
            for accent in [
                Color32::from_rgb(0, 120, 212),
                Color32::from_rgb(16, 137, 62),
                Color32::from_rgb(232, 17, 35),
                Color32::from_rgb(255, 185, 0),
            ] {
                let palette = AgentChatBubblePalette::from_user_accent(accent, &visuals);
                let user_hue = Hsva::from(palette.user.fill).h;
                let agent_hue = Hsva::from(palette.agent.fill).h;
                let hue_distance = ((agent_hue - user_hue).abs() - 0.5).abs();
                assert!(
                    hue_distance < 0.06,
                    "expected ~180° hue shift for {accent:?}: user={user_hue}, agent={agent_hue}"
                );
                assert_ne!(palette.user.fill, palette.agent.fill);
                assert_ne!(palette.agent.fill, palette.tool.fill);
                assert!(
                    relative_luminance(palette.tool.fill) > relative_luminance(palette.agent.fill),
                    "tool fill {:?} should be lighter than agent fill {:?} (dark={})",
                    palette.tool.fill,
                    palette.agent.fill,
                    visuals.dark_mode
                );
            }
        }
    }

    #[test]
    fn achromatic_user_accent_still_produces_distinct_agent_bubble() {
        let visuals = Visuals::light();
        let gray = Color32::from_rgb(122, 117, 116);
        let palette = AgentChatBubblePalette::from_user_accent(gray, &visuals);
        assert_ne!(palette.user.fill, palette.agent.fill);
        assert!(Hsva::from(palette.agent.fill).s > Hsva::from(palette.user.fill).s);
        assert!(relative_luminance(palette.tool.fill) > relative_luminance(palette.agent.fill));
    }
}
