use eframe::egui::Color32;
use eframe::egui::CornerRadius;
use eframe::egui::Stroke;

/// Surface fill, border, heading color, and corner shape for one chat bubble role.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct AgentChatBubbleStyle {
    pub fill: Color32,
    pub stroke: Stroke,
    pub label: Color32,
    pub corner_radius: CornerRadius,
}
