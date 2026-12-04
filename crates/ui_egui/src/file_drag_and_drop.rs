use crate::app::MyApp;
use crate::portal_tab_target::PortalTabTarget;
use eframe::egui::Align2;
use eframe::egui::Color32;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::LayerId;
use eframe::egui::Order;
use eframe::egui::Pos2;
use eframe::egui::TextStyle;
#[cfg(windows)]
use std::time::Duration;
#[cfg(windows)]
use windows_sys::Win32::Foundation::POINT;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

pub(crate) fn file_drop_position(ctx: &Context) -> Option<Pos2> {
    #[cfg(windows)]
    if let Some(position) =
        ctx.data(|data| data.get_temp::<Pos2>(Id::new("native_file_drop_position")))
    {
        return Some(position);
    }
    ctx.input(|input| input.pointer.latest_pos())
}

#[cfg(windows)]
pub(crate) fn track_file_drop_position(ctx: &Context, frame: &eframe::Frame) {
    let id = Id::new("native_file_drop_position");
    ctx.data_mut(|data| data.remove::<Pos2>(id));
    let (hovering, dropped) = ctx.input(|input| {
        (
            !input.raw.hovered_files.is_empty(),
            !input.raw.dropped_files.is_empty(),
        )
    });
    if !hovering && !dropped {
        return;
    }
    // Winit supplies the dropped paths on Windows, but its shell drop handler does not
    // forward the cursor position. Read it directly to route drops among split panes.
    let Some(window) = frame.winit_window() else {
        return;
    };
    let Ok(origin) = window.inner_position() else {
        return;
    };
    let mut cursor = POINT::default();
    // SAFETY: GetCursorPos writes into the valid, stack-owned POINT on success.
    if unsafe { GetCursorPos(&mut cursor) } == 0 {
        return;
    }
    let scale = ctx.pixels_per_point();
    ctx.data_mut(|data| {
        data.insert_temp(
            id,
            Pos2::new(
                (cursor.x - origin.x) as f32 / scale,
                (cursor.y - origin.y) as f32 / scale,
            ),
        );
    });
    if hovering {
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

pub fn ui_file_drag_and_drop(app: &mut MyApp, ctx: &Context) {
    if !ctx.input(|input| input.raw.hovered_files.is_empty()) {
        let painter =
            ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("file_drop_target")));
        let rect = ctx.content_rect();
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha(192));
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Drop to open files or directories",
            TextStyle::Heading.resolve(&ctx.global_style()),
            Color32::WHITE,
        );
    }

    let paths: Vec<_> = ctx.input_mut(|input| {
        input
            .raw
            .dropped_files
            .drain(..)
            .map(|file| file.path().to_owned())
            .collect()
    });
    if paths.is_empty() {
        return;
    }
    for path in paths {
        app.work_dirs_config.work_dirs.insert(path.clone());
        // Keep every path when a user drops several items together.
        let target = PortalTabTarget::LocalPath(path);
        let new_visit = !app.tabs.contains(&target);
        app.tabs.open_kept(target);
        if new_visit {
            app.record_portal_visit();
        }
    }
    app.azure.resource_search.clear();
    app.retain_open_tab_data();
    ctx.request_repaint();
}
