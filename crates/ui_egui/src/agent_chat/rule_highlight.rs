use cloud_terrastodon_shell::ShellSyntax;
use eframe::egui::Color32;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eframe::egui::text::LayoutJob;
use eframe::egui::text::TextFormat;

pub(super) fn rule_highlight(ui: &Ui, source: &str) -> LayoutJob {
    let font = TextStyle::Monospace.resolve(ui.style());
    let mut job = LayoutJob::default();
    let dark = ui.visuals().dark_mode;
    ShellSyntax::visit(source, &mut |kind, spelling| {
        let color = match kind {
            ShellSyntax::Keyword => {
                if dark {
                    Color32::from_rgb(221, 162, 255)
                } else {
                    Color32::from_rgb(115, 28, 148)
                }
            }
            ShellSyntax::Variable => {
                if dark {
                    Color32::from_rgb(145, 207, 255)
                } else {
                    Color32::from_rgb(0, 85, 157)
                }
            }
            ShellSyntax::Command => {
                if dark {
                    Color32::from_rgb(98, 215, 194)
                } else {
                    Color32::from_rgb(0, 107, 107)
                }
            }
            ShellSyntax::Literal => {
                if dark {
                    Color32::from_rgb(236, 185, 149)
                } else {
                    Color32::from_rgb(156, 66, 14)
                }
            }
            ShellSyntax::Operator | ShellSyntax::Option => {
                if dark {
                    Color32::from_rgb(227, 207, 126)
                } else {
                    Color32::from_rgb(125, 91, 0)
                }
            }
            ShellSyntax::Delimiter => ui.visuals().strong_text_color(),
            ShellSyntax::Plain => ui.visuals().text_color(),
        };
        job.append(spelling, 0., TextFormat::simple(font.clone(), color));
    });
    job
}
