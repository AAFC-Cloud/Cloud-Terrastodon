use eframe::egui::Context;
use eframe::egui::FontData;
use eframe::egui::FontDefinitions;
use eframe::egui::FontFamily;
use eframe::egui::FontTweak;
use eframe::egui::epaint::TextOptions;
use eframe::egui::epaint::text::FontsImpl;
use eframe::egui::epaint::text::VariationCoords;
#[cfg(windows)]
use std::env;
use std::fs;
use std::panic::AssertUnwindSafe;
use std::panic::catch_unwind;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::OnceLock;
use tracing::debug;

/// The bundled font's copyright notices and SIL Open Font License 1.1.
pub const LICENSE: &str = include_str!("../assets/fonts/allo/OFL.txt");

/// Probe characters required for a host fallback font to qualify for IPA coverage.
const REQUIRED_IPA_PROBES: [char; 12] = [
    'ə',        // U+0259 schwa
    'ʃ',        // U+0283 esh
    'ð',        // U+00F0 eth
    'θ',        // U+03B8 theta
    'ŋ',        // U+014B eng
    'ɜ',        // U+025C reversed open e
    'ɹ',        // U+0279 turned r
    'ʰ',        // U+02B0 modifier letter small h
    '˞',        // U+02DE modifier letter rhotic hook
    '\u{0303}', // combining tilde
    '\u{0334}', // combining tilde overlay (velarized l̴)
    '\u{0361}', // combining double inverted breve (affricate tie bar t͡ʃ)
];

/// Probe characters required for a host fallback font to qualify for Unicode
/// box-drawing coverage (used by CLI diagnostics such as `figue`/`ariadne`).
const REQUIRED_BOX_DRAWING_PROBES: [char; 17] = [
    '╭', '╮', '╯', '╰', '─', '│', '├', '┤', '┬', '┴', '┼', '═', '║', '╔', '╗', '╚', '╝',
];

/// Probe characters required for a host fallback font to cover Portal Shell
/// disclosure chevrons, checkmarks, and geometric icons (`▸`, `▾`, `✓`, `◆`).
const REQUIRED_UI_SYMBOL_PROBES: [char; 8] = ['▾', '▸', '▼', '▶', '◀', '▲', '✓', '◆'];

static HOST_PROPORTIONAL_IPA_FONT: OnceLock<Option<(String, Arc<FontData>)>> = OnceLock::new();
static HOST_MONOSPACE_IPA_FONT: OnceLock<Option<(String, Arc<FontData>)>> = OnceLock::new();
static HOST_BOX_DRAWING_FONT: OnceLock<Option<(String, Arc<FontData>)>> = OnceLock::new();
static HOST_UI_SYMBOL_FONT: OnceLock<Option<(String, Arc<FontData>)>> = OnceLock::new();

/// Build the portal [`FontDefinitions`] with bundled Allo Variable, verified host
/// IPA fallbacks, and egui's default emoji/icon fallbacks.
#[must_use]
pub fn build_font_definitions() -> FontDefinitions {
    let mut definitions = FontDefinitions::default();
    definitions.font_data.insert(
        "Allo Variable".to_owned(),
        Arc::new(
            FontData::from_static(include_bytes!("../assets/fonts/allo/AlloVariable.ttf")).tweak(
                FontTweak {
                    coords: VariationCoords::new([("wght", 400.0), ("opsz", 14.0), ("ROND", 50.0)]),
                    ..Default::default()
                },
            ),
        ),
    );
    definitions
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "Allo Variable".to_owned());
    definitions
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push("Allo Variable".to_owned());

    if let Some((name, data)) = host_proportional_ipa_font() {
        definitions.font_data.insert(name.clone(), Arc::clone(data));
        let family = definitions
            .families
            .entry(FontFamily::Proportional)
            .or_default();
        let insert_index = usize::from(!family.is_empty());
        family.insert(insert_index, name.clone());
    }

    if let Some((name, data)) = host_monospace_ipa_font() {
        definitions.font_data.insert(name.clone(), Arc::clone(data));
        let family = definitions
            .families
            .entry(FontFamily::Monospace)
            .or_default();
        let insert_index = usize::from(!family.is_empty());
        family.insert(insert_index, name.clone());
    }

    if let Some((name, data)) = host_box_drawing_font() {
        insert_before_emoji_fallback(&mut definitions, name, data);
    }

    if let Some((name, data)) = host_ui_symbol_font() {
        insert_before_emoji_fallback(&mut definitions, name, data);
    }

    definitions
}

fn insert_before_emoji_fallback(
    definitions: &mut FontDefinitions,
    name: &str,
    data: &Arc<FontData>,
) {
    definitions
        .font_data
        .entry(name.to_owned())
        .or_insert_with(|| Arc::clone(data));
    for family_key in [FontFamily::Proportional, FontFamily::Monospace] {
        let family = definitions.families.entry(family_key).or_default();
        if !family.iter().any(|existing| existing == name) {
            let emoji_index = family
                .iter()
                .position(|existing| existing.contains("Emoji") || existing.contains("emoji"))
                .unwrap_or(family.len());
            family.insert(emoji_index, name.to_owned());
        }
    }
}

/// Install Allo's variable font while adding host IPA fallbacks and preserving
/// egui's existing glyph fallbacks.
pub fn install(context: &Context) {
    context.set_fonts(build_font_definitions());
}

fn host_proportional_ipa_font() -> Option<&'static (String, Arc<FontData>)> {
    HOST_PROPORTIONAL_IPA_FONT
        .get_or_init(|| {
            load_verified_host_font(&proportional_ipa_candidates(), &REQUIRED_IPA_PROBES)
        })
        .as_ref()
}

fn host_monospace_ipa_font() -> Option<&'static (String, Arc<FontData>)> {
    HOST_MONOSPACE_IPA_FONT
        .get_or_init(|| load_verified_host_font(&monospace_ipa_candidates(), &REQUIRED_IPA_PROBES))
        .as_ref()
}

fn host_box_drawing_font() -> Option<&'static (String, Arc<FontData>)> {
    HOST_BOX_DRAWING_FONT
        .get_or_init(|| {
            if let Some((name, data)) = host_monospace_ipa_font()
                && font_covers_probes(data, &REQUIRED_BOX_DRAWING_PROBES)
            {
                return Some((name.clone(), Arc::clone(data)));
            }
            load_verified_host_font(&box_drawing_candidates(), &REQUIRED_BOX_DRAWING_PROBES)
        })
        .as_ref()
}

fn host_ui_symbol_font() -> Option<&'static (String, Arc<FontData>)> {
    HOST_UI_SYMBOL_FONT
        .get_or_init(|| {
            if let Some((name, data)) = host_box_drawing_font()
                && font_covers_probes(data, &REQUIRED_UI_SYMBOL_PROBES)
            {
                return Some((name.clone(), Arc::clone(data)));
            }
            load_verified_host_font(&ui_symbol_candidates(), &REQUIRED_UI_SYMBOL_PROBES)
        })
        .as_ref()
}

fn load_verified_host_font(
    candidates: &[(String, PathBuf)],
    probes: &[char],
) -> Option<(String, Arc<FontData>)> {
    for (name, path) in candidates {
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        if !has_sfnt_header(&bytes) {
            continue;
        }
        let font_data = Arc::new(FontData::from_owned(bytes));
        if font_covers_probes(&font_data, probes) {
            debug!(
                font = %name,
                path = %path.display(),
                "Registered verified host fallback font"
            );
            return Some((name.clone(), font_data));
        }
    }
    debug!("No matching host fallback font candidate found; using bundled fonts only");
    None
}

fn has_sfnt_header(bytes: &[u8]) -> bool {
    matches!(
        bytes.get(..4),
        Some([0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"typ1" | b"ttcf")
    )
}

fn font_covers_probes(font_data: &Arc<FontData>, probes: &[char]) -> bool {
    let mut definitions = FontDefinitions::empty();
    let probe_font_name = "host-ipa-probe".to_owned();
    definitions
        .font_data
        .insert(probe_font_name.clone(), Arc::clone(font_data));
    definitions
        .families
        .insert(FontFamily::Proportional, vec![probe_font_name]);

    let Ok(mut fonts) = catch_unwind(AssertUnwindSafe(|| {
        FontsImpl::new(TextOptions::default(), definitions)
    })) else {
        return false;
    };

    let mut family = fonts.font(&FontFamily::Proportional);
    let characters = family.characters();
    probes.iter().all(|probe| characters.contains_key(probe))
}

#[cfg(windows)]
fn windows_fonts_dir() -> PathBuf {
    let root = env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    root.join("Fonts")
}

#[cfg(windows)]
fn proportional_ipa_candidates() -> Vec<(String, PathBuf)> {
    let dir = windows_fonts_dir();
    [
        ("segoe-ui", "segoeui.ttf"),
        ("arial", "arial.ttf"),
        ("calibri", "calibri.ttf"),
        ("tahoma", "tahoma.ttf"),
        ("times-new-roman", "times.ttf"),
    ]
    .into_iter()
    .map(|(name, file)| (name.to_owned(), dir.join(file)))
    .collect()
}

#[cfg(windows)]
fn monospace_ipa_candidates() -> Vec<(String, PathBuf)> {
    let dir = windows_fonts_dir();
    [
        ("consolas", "consola.ttf"),
        ("courier-new", "cour.ttf"),
        ("segoe-ui-mono-fallback", "segoeui.ttf"),
    ]
    .into_iter()
    .map(|(name, file)| (name.to_owned(), dir.join(file)))
    .collect()
}

#[cfg(windows)]
fn box_drawing_candidates() -> Vec<(String, PathBuf)> {
    let dir = windows_fonts_dir();
    [
        ("cascadia-mono", "CascadiaMono.ttf"),
        ("cascadia-code", "CascadiaCode.ttf"),
        ("consolas", "consola.ttf"),
        ("segoe-ui-symbol", "seguisym.ttf"),
        ("lucida-console", "lucon.ttf"),
        ("courier-new", "cour.ttf"),
    ]
    .into_iter()
    .map(|(name, file)| (name.to_owned(), dir.join(file)))
    .collect()
}

#[cfg(windows)]
fn ui_symbol_candidates() -> Vec<(String, PathBuf)> {
    let dir = windows_fonts_dir();
    [
        ("segoe-ui-symbol", "seguisym.ttf"),
        ("cascadia-mono", "CascadiaMono.ttf"),
        ("segoe-ui", "segoeui.ttf"),
        ("arial", "arial.ttf"),
    ]
    .into_iter()
    .map(|(name, file)| (name.to_owned(), dir.join(file)))
    .collect()
}

#[cfg(not(windows))]
fn proportional_ipa_candidates() -> Vec<(String, PathBuf)> {
    [
        (
            "dejavu-sans",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ),
        (
            "noto-sans",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        ),
        (
            "arial-unicode",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        ),
    ]
    .into_iter()
    .map(|(name, path)| (name.to_owned(), PathBuf::from(path)))
    .collect()
}

#[cfg(not(windows))]
fn monospace_ipa_candidates() -> Vec<(String, PathBuf)> {
    [
        (
            "dejavu-sans-mono",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        ),
        (
            "noto-sans-mono",
            "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
        ),
        (
            "courier-new",
            "/System/Library/Fonts/Supplemental/Courier New.ttf",
        ),
    ]
    .into_iter()
    .map(|(name, path)| (name.to_owned(), PathBuf::from(path)))
    .collect()
}

#[cfg(not(windows))]
fn box_drawing_candidates() -> Vec<(String, PathBuf)> {
    monospace_ipa_candidates()
}

#[cfg(not(windows))]
fn ui_symbol_candidates() -> Vec<(String, PathBuf)> {
    [
        (
            "dejavu-sans",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ),
        (
            "noto-sans-symbols2",
            "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
        ),
        (
            "noto-sans-symbols",
            "/usr/share/fonts/truetype/noto/NotoSansSymbols-Regular.ttf",
        ),
        ("apple-symbols", "/System/Library/Fonts/Apple Symbols.ttf"),
        (
            "arial-unicode",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        ),
    ]
    .into_iter()
    .map(|(name, path)| (name.to_owned(), PathBuf::from(path)))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;
    use eframe::egui::FontId;
    use eframe::egui::RawInput;
    use eframe::egui::RichText;

    const PHONETIC_XEUS_IPA_INVENTORY: &[char] = &[
        'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r',
        's', 't', 'u', 'v', 'w', 'x', 'y', 'z', 'æ', 'ð', 'ø', 'ħ', 'ŋ', 'œ', 'ǀ', 'ǁ', 'ǃ', 'ɐ',
        'ɑ', 'ɒ', 'ɓ', 'ɔ', 'ɕ', 'ɖ', 'ɗ', 'ɘ', 'ə', 'ɛ', 'ɜ', 'ɞ', 'ɟ', 'ɠ', 'ɡ', 'ɢ', 'ɣ', 'ɤ',
        'ɥ', 'ɦ', 'ɧ', 'ɨ', 'ɪ', 'ɬ', 'ɭ', 'ɮ', 'ɯ', 'ɰ', 'ɱ', 'ɲ', 'ɳ', 'ɴ', 'ɵ', 'ɶ', 'ɸ', 'ɹ',
        'ɻ', 'ɽ', 'ɾ', 'ʀ', 'ʁ', 'ʂ', 'ʃ', 'ʄ', 'ʈ', 'ʉ', 'ʊ', 'ʋ', 'ʌ', 'ʍ', 'ʎ', 'ʏ', 'ʐ', 'ʑ',
        'ʒ', 'ʔ', 'ʕ', 'ʙ', 'ʝ', 'ʰ', 'ʲ', 'ʷ', 'ʼ', 'ˀ', 'ˈ', 'ˌ', 'ː', '˞', 'ˠ', 'ˤ', '\u{0303}',
        '\u{0306}', '\u{0308}', '\u{031D}', '\u{031E}', '\u{0320}', '\u{0324}', '\u{0325}',
        '\u{0327}', '\u{0329}', '\u{032A}', '\u{032F}', '\u{0330}', '\u{0334}', '\u{033A}',
        '\u{033B}', '\u{0361}', 'β', 'θ', 'χ', '/', '·', '…',
    ];

    const REAL_DICTATION_IPA_SAMPLES: &[&str] = &[
        "/fɹɜ˞itʃpɹɑdʒɛktɪ̃nsaɪdðətʰĩmtĩmænɔɹɡənəzeɪʃən/",
        "/lɪstðəpʰaɪplaɪnzænd/",
        "/wɜ˞kaɪtəmzændɹɪpɑzətɔɹiz/",
        "/tʰʃɛkwəntʰu/",
        "/soʊðəæpmɪsɪzɑdioʊpɪkəzɪtweɪtsfɹɜ˞ðəmɑdəl̴ztʰupiloʊdɪd/",
        "/hwɛ̃n/",
        "/kʰæptʃɜ˞ɪ̃ŋ/",
        "/vɪʒəwəl̴i/",
        "/ðəfənɛtɪk/",
        concat!("ʈ͡ʂ t͡ʃʰ d͡ʑ t͡sʲː l̴ ɜ˞ ǃʰ ǁʰ ŋ̰ c", "\u{0327}", "ː"),
    ];

    #[test]
    fn bundled_variable_font_renders_branding_and_navigation_symbols_without_a_window() {
        let context = Context::default();
        install(&context);
        let mut output = context.run_ui(RawInput::default(), |ui| {
            ui.fonts_mut(|fonts| {
                assert!(fonts.has_glyphs(&FontId::proportional(17.0), "Cloud Terrastodon"));
                let missing: Vec<_> = "←→↑↓↔↕↖↗↘↙⇐⇒⇔↩↵↻↺«»▼▶◀▲"
                    .chars()
                    .filter(|character| !fonts.has_glyph(&FontId::proportional(14.0), *character))
                    .collect();
                assert!(missing.is_empty(), "Missing navigation glyphs: {missing:?}");
            });
            ui.label(
                RichText::new("Cloud Terrastodon")
                    .color(Color32::WHITE)
                    .size(17.0)
                    .variation("wght", 600.0)
                    .variation("opsz", 17.0),
            );
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn font_chains_keep_primary_faces_and_cover_full_phonetic_xeus_ipa_inventory() {
        let definitions = build_font_definitions();
        assert_eq!(
            definitions
                .families
                .get(&FontFamily::Proportional)
                .and_then(|faces| faces.first())
                .map(String::as_str),
            Some("Allo Variable"),
            "Allo Variable should remain the primary proportional UI font"
        );
        assert_eq!(
            definitions
                .families
                .get(&FontFamily::Monospace)
                .and_then(|faces| faces.first())
                .map(String::as_str),
            Some("Hack"),
            "Hack should remain the primary monospace font"
        );

        let mut fonts = FontsImpl::new(TextOptions::default(), definitions);
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            if cfg!(windows) {
                let mut font = fonts.font(&family);
                let characters = font.characters();
                let missing: Vec<String> = PHONETIC_XEUS_IPA_INVENTORY
                    .iter()
                    .copied()
                    .filter(|character| !characters.contains_key(character))
                    .map(|character| format!("U+{:04X} ({character})", character as u32))
                    .collect();
                assert!(
                    missing.is_empty(),
                    "font family {family:?} is missing IPA glyphs: {missing:?}"
                );
            }
        }
    }

    #[test]
    fn egui_shapes_real_ipa_samples_without_missing_glyph_boxes() {
        let context = Context::default();
        install(&context);

        let mut output = context.run_ui(RawInput::default(), |ui| {
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                let font_id = FontId::new(14.0, family.clone());
                let replacement_uv = ui.fonts_mut(|fonts| {
                    let galley = fonts.layout_no_wrap(
                        "\u{E123}".to_owned(),
                        font_id.clone(),
                        Color32::WHITE,
                    );
                    let glyph = &galley.rows[0].row.glyphs[0];
                    (glyph.uv_rect.min, glyph.uv_rect.max)
                });
                assert_ne!(
                    replacement_uv.0, replacement_uv.1,
                    "unmapped Private Use Area probe should allocate a visible replacement box"
                );

                for &sample in REAL_DICTATION_IPA_SAMPLES {
                    let galley = ui.fonts_mut(|fonts| {
                        fonts.layout_no_wrap(sample.to_owned(), font_id.clone(), Color32::WHITE)
                    });
                    assert!(
                        !galley.rows.is_empty() && galley.size().x > 0.0,
                        "sample `{sample}` should lay out to visible glyphs"
                    );
                    for placed_row in &galley.rows {
                        for glyph in &placed_row.row.glyphs {
                            assert_ne!(
                                glyph.chr, '\u{FFFD}',
                                "sample `{sample}` produced a Unicode replacement character"
                            );
                            if cfg!(windows) {
                                assert_ne!(
                                    (glyph.uv_rect.min, glyph.uv_rect.max),
                                    replacement_uv,
                                    "sample `{sample}` rendered missing-glyph box for {:?} (U+{:04X}) in {family:?}",
                                    glyph.chr,
                                    glyph.chr as u32
                                );
                            }
                        }
                    }
                }

                let box_sample = "╭╮╯╰─│├┤┬┴┼═║╔╗╚╝";
                let box_galley = ui.fonts_mut(|fonts| {
                    fonts.layout_no_wrap(box_sample.to_owned(), font_id.clone(), Color32::WHITE)
                });
                for placed_row in &box_galley.rows {
                    for glyph in &placed_row.row.glyphs {
                        assert_ne!(
                            glyph.chr, '\u{FFFD}',
                            "box-drawing sample produced replacement char"
                        );
                        if cfg!(windows) {
                            assert_ne!(
                                (glyph.uv_rect.min, glyph.uv_rect.max),
                                replacement_uv,
                                "box-drawing glyph {:?} (U+{:04X}) rendered missing-glyph box in {family:?}",
                                glyph.chr,
                                glyph.chr as u32
                            );
                        }
                    }
                }
                let ui_symbol_sample = "←→↑↓↔↕↖↗↘↙⇐⇒⇔↩↵↻↺«»▼▶◀▲▾▸✓◆−·…";
                let ui_galley = ui.fonts_mut(|fonts| {
                    fonts.layout_no_wrap(ui_symbol_sample.to_owned(), font_id.clone(), Color32::WHITE)
                });
                for placed_row in &ui_galley.rows {
                    for glyph in &placed_row.row.glyphs {
                        assert_ne!(
                            glyph.chr, '\u{FFFD}',
                            "UI symbol sample produced replacement char"
                        );
                        if cfg!(windows) {
                            assert_ne!(
                                (glyph.uv_rect.min, glyph.uv_rect.max),
                                replacement_uv,
                                "UI symbol glyph {:?} (U+{:04X}) rendered missing-glyph box in {family:?}",
                                glyph.chr,
                                glyph.chr as u32
                            );
                        }
                    }
                }
            }
        });
        output.textures_delta.clear();
    }
}
