use crate::shell_theme_typography::ShellThemeTypography;
use eframe::egui::Context;
use eframe::egui::FontData;
use eframe::egui::FontDefinitions;
use eframe::egui::FontFamily;
use eframe::egui::FontTweak;
use eframe::egui::Id;
use eframe::egui::Ui;
use eframe::egui::epaint::TextOptions;
use eframe::egui::epaint::text::FontsImpl;
use eframe::egui::epaint::text::VariationCoords;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::panic::AssertUnwindSafe;
use std::panic::catch_unwind;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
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

type ResolvedHostFont = (String, Arc<FontData>);
type AppliedThemeFontKey = (Option<String>, Option<String>, Option<String>);

static HOST_PROPORTIONAL_IPA_FONT: OnceLock<Option<ResolvedHostFont>> = OnceLock::new();
static HOST_MONOSPACE_IPA_FONT: OnceLock<Option<ResolvedHostFont>> = OnceLock::new();
static HOST_BOX_DRAWING_FONT: OnceLock<Option<ResolvedHostFont>> = OnceLock::new();
static HOST_UI_SYMBOL_FONT: OnceLock<Option<ResolvedHostFont>> = OnceLock::new();
static SYSTEM_FONT_INDEX: OnceLock<Vec<(String, PathBuf)>> = OnceLock::new();
static REQUESTED_HOST_FONT_CACHE: OnceLock<Mutex<HashMap<String, Option<ResolvedHostFont>>>> =
    OnceLock::new();

fn applied_theme_fonts_cache_id() -> Id {
    Id::new("portal-typography-theme-fonts-v1")
}

/// Registry name of the optional face installed by the canvas loader.
pub const CANVAS_FALLBACK_FACE: &str = "ct-canvas-cjk";

/// Named family for drawing content. Canvas layout and static exports both
/// measure the Ubuntu Light face bundled with egui, independently of the UI theme.
#[must_use]
pub fn canvas_font_family() -> FontFamily {
    static FAMILY: OnceLock<FontFamily> = OnceLock::new();
    FAMILY
        .get_or_init(|| FontFamily::Name(Arc::from("ct-canvas")))
        .clone()
}

/// Build the portal [`FontDefinitions`] with bundled Allo Variable, verified host
/// IPA fallbacks, and egui's default emoji/icon fallbacks.
#[must_use]
pub fn build_font_definitions() -> FontDefinitions {
    let mut definitions = FontDefinitions::default();
    let mut canvas_faces = definitions
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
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

    if let Some(faces) = definitions.families.get(&FontFamily::Proportional) {
        for face in faces {
            push_unique_face(&mut canvas_faces, face);
        }
    }
    definitions
        .families
        .insert(canvas_font_family(), canvas_faces);
    seed_theme_font_families(&mut definitions);

    definitions
}

/// Build portal [`FontDefinitions`] with optional theme font families layered in front of
/// the bundled Allo Variable / Hack and verified host symbol/IPA/emoji fallback chains.
#[must_use]
pub fn build_font_definitions_for(typography: &ShellThemeTypography) -> FontDefinitions {
    let mut definitions = build_font_definitions();
    apply_theme_typography_to_definitions(&mut definitions, typography);
    definitions
}

/// Update the named `theme-proportional`, `theme-heading`, and `theme-monospace` families inside
/// `definitions` to reflect `typography` while preserving `FontFamily::Proportional`,
/// `FontFamily::Monospace`, bundled symbol/emoji fallbacks, and any host-registered custom families.
pub fn apply_theme_typography_to_definitions(
    definitions: &mut FontDefinitions,
    typography: &ShellThemeTypography,
) {
    let base_proportional = definitions
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let base_monospace = definitions
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let (prop_req, head_req, mono_req) = typography.normalized_font_names();
    let resolved_prop = prop_req
        .as_deref()
        .and_then(|name| resolve_font_into_definitions(definitions, name));
    let resolved_head = head_req
        .as_deref()
        .and_then(|name| resolve_font_into_definitions(definitions, name));
    let resolved_mono = mono_req
        .as_deref()
        .and_then(|name| resolve_font_into_definitions(definitions, name));

    let mut proportional_chain = Vec::with_capacity(base_proportional.len() + 1);
    if let Some(face) = resolved_prop.as_ref() {
        push_unique_face(&mut proportional_chain, face);
    }
    for face in &base_proportional {
        push_unique_face(&mut proportional_chain, face);
    }

    let mut heading_chain = Vec::with_capacity(base_proportional.len() + 2);
    if let Some(face) = resolved_head.as_ref() {
        push_unique_face(&mut heading_chain, face);
    }
    if let Some(face) = resolved_prop.as_ref() {
        push_unique_face(&mut heading_chain, face);
    }
    for face in &base_proportional {
        push_unique_face(&mut heading_chain, face);
    }

    let mut monospace_chain = Vec::with_capacity(base_monospace.len() + 1);
    if let Some(face) = resolved_mono.as_ref() {
        push_unique_face(&mut monospace_chain, face);
    }
    for face in &base_monospace {
        push_unique_face(&mut monospace_chain, face);
    }

    definitions.families.insert(
        ShellThemeTypography::theme_proportional_family(),
        proportional_chain,
    );
    definitions
        .families
        .insert(ShellThemeTypography::theme_heading_family(), heading_chain);
    definitions.families.insert(
        ShellThemeTypography::theme_monospace_family(),
        monospace_chain,
    );
}

/// Synchronize `typography`'s requested font families into `ui.ctx()`'s `FontDefinitions`
/// only when the `(proportional, heading, monospace)` selection has changed (or when the
/// named theme families or a registered canvas fallback link are missing).
///
/// Returns `true` when `Context::set_fonts` was queued for the next pass, or `false` when the
/// cached selection was already active (zero filesystem I/O and zero font rebuild work).
pub fn sync_theme_fonts(ui: &Ui, typography: &ShellThemeTypography) -> bool {
    let desired_key = typography.normalized_font_names();
    let cache_id = applied_theme_fonts_cache_id();
    let cached_key = ui
        .ctx()
        .data(|data| data.get_temp::<AppliedThemeFontKey>(cache_id));
    let (has_theme_families, relink_canvas) = ui.fonts_mut(|fonts| {
        let definitions = fonts.definitions();
        let families = &definitions.families;
        let themed = families.contains_key(&ShellThemeTypography::theme_proportional_family())
            && families.contains_key(&ShellThemeTypography::theme_heading_family())
            && families.contains_key(&ShellThemeTypography::theme_monospace_family());
        let detached = definitions.font_data.contains_key(CANVAS_FALLBACK_FACE)
            && families
                .get(&canvas_font_family())
                .is_some_and(|chain| !chain.iter().any(|face| face == CANVAS_FALLBACK_FACE));
        (themed, detached)
    });

    if cached_key.as_ref() == Some(&desired_key) && has_theme_families && !relink_canvas {
        return false;
    }

    // If no custom fonts are requested and build_font_definitions() already seeded the
    // theme families on startup, record the cache key without triggering a redundant rebuild.
    if cached_key.is_none()
        && desired_key == (None, None, None)
        && has_theme_families
        && !relink_canvas
    {
        ui.ctx()
            .data_mut(|data| data.insert_temp(cache_id, desired_key));
        return false;
    }

    let mut definitions = ui.fonts_mut(|fonts| fonts.definitions().clone());
    // egui applies only the last set_fonts snapshot queued in a pass.
    // Compose the dynamic canvas face and a theme change in that snapshot.
    if relink_canvas && let Some(chain) = definitions.families.get_mut(&canvas_font_family()) {
        push_unique_face(chain, CANVAS_FALLBACK_FACE);
    }
    apply_theme_typography_to_definitions(&mut definitions, typography);
    ui.ctx().set_fonts(definitions);
    ui.ctx()
        .data_mut(|data| data.insert_temp(cache_id, desired_key));
    ui.ctx().request_repaint();
    true
}

/// Check whether `requested` resolves to either an already-installed font in `definitions`
/// or a valid host system font (using the process-wide font cache).
#[must_use]
pub fn is_font_family_available(requested: &str, definitions: &FontDefinitions) -> bool {
    let trimmed = requested.trim();
    if trimmed.is_empty() {
        return true;
    }
    find_existing_font_key(definitions, trimmed).is_some()
        || resolve_cached_system_font(trimmed).is_some()
}

fn seed_theme_font_families(definitions: &mut FontDefinitions) {
    let proportional = definitions
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let monospace = definitions
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    definitions
        .families
        .entry(ShellThemeTypography::theme_proportional_family())
        .or_insert_with(|| proportional.clone());
    definitions
        .families
        .entry(ShellThemeTypography::theme_heading_family())
        .or_insert(proportional);
    definitions
        .families
        .entry(ShellThemeTypography::theme_monospace_family())
        .or_insert(monospace);
}

fn push_unique_face(chain: &mut Vec<String>, face: &str) {
    if !chain.iter().any(|existing| existing == face) {
        chain.push(face.to_owned());
    }
}

fn resolve_font_into_definitions(
    definitions: &mut FontDefinitions,
    requested: &str,
) -> Option<String> {
    if let Some(existing_key) = find_existing_font_key(definitions, requested) {
        return Some(existing_key);
    }
    let (font_key, font_data) = resolve_cached_system_font(requested)?;
    definitions
        .font_data
        .entry(font_key.clone())
        .or_insert(font_data);
    Some(font_key)
}

fn find_existing_font_key(definitions: &FontDefinitions, requested: &str) -> Option<String> {
    let needle = normalize_font_token(requested);
    if needle.is_empty() {
        return None;
    }
    if let Some(key) = definitions
        .font_data
        .keys()
        .find(|key| normalize_font_token(key) == needle)
    {
        return Some(key.clone());
    }
    // Support short bundled aliases like "Allo" or "Ubuntu".
    let alias = match needle.as_str() {
        "allo" | "allovariable" => Some("Allo Variable"),
        "ubuntu" | "ubuntulight" => Some("Ubuntu-Light"),
        "hack" => Some("Hack"),
        _ => None,
    }?;
    definitions
        .font_data
        .contains_key(alias)
        .then(|| alias.to_owned())
}

fn normalize_font_token(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

fn resolve_cached_system_font(requested: &str) -> Option<(String, Arc<FontData>)> {
    let normalized = normalize_font_token(requested);
    if normalized.is_empty() {
        return None;
    }
    let cache = REQUESTED_HOST_FONT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let guard = cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(cached) = guard.get(&normalized) {
            return cached.clone();
        }
    }
    let loaded = load_requested_system_font(requested, &normalized);
    let mut guard = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.insert(normalized, loaded.clone());
    loaded
}

fn load_requested_system_font(
    requested: &str,
    normalized: &str,
) -> Option<(String, Arc<FontData>)> {
    let mut candidate_paths = well_known_system_font_paths(normalized);
    let index = system_font_file_index();
    let trimmed_lower = requested.trim().to_ascii_lowercase();
    for (stem_token, path) in index {
        let filename_matches = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case(&trimmed_lower));
        let stem_matches = stem_token == normalized
            || stem_token == &format!("{normalized}regular")
            || stem_token == &format!("{normalized}nerdfontregular")
            || stem_token == &format!("{normalized}nerdfontmonoregular");
        if (filename_matches || stem_matches) && !candidate_paths.contains(path) {
            candidate_paths.push(path.clone());
        }
    }

    for path in candidate_paths {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        if !has_sfnt_header(&bytes) {
            continue;
        }
        let font_data = Arc::new(FontData::from_owned(bytes));
        if font_loads_cleanly(&font_data) {
            let key = format!("theme-font:{normalized}");
            debug!(
                requested = %requested,
                path = %path.display(),
                "Resolved theme font family from host system fonts"
            );
            return Some((key, font_data));
        }
    }
    debug!(
        requested = %requested,
        "Theme font family not found on host; falling back to bundled fonts"
    );
    None
}

fn font_loads_cleanly(font_data: &Arc<FontData>) -> bool {
    let mut definitions = FontDefinitions::empty();
    let probe_font_name = "theme-font-probe".to_owned();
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
    !family.characters().is_empty()
}

fn system_font_file_index() -> &'static [(String, PathBuf)] {
    SYSTEM_FONT_INDEX
        .get_or_init(|| {
            let mut entries = Vec::new();
            for dir in system_font_directories() {
                collect_font_files_in(&dir, 2, &mut entries);
            }
            entries
        })
        .as_slice()
}

fn collect_font_files_in(dir: &Path, remaining_depth: usize, out: &mut Vec<(String, PathBuf)>) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if remaining_depth > 0 {
                collect_font_files_in(&path, remaining_depth - 1, out);
            }
            continue;
        }
        let Some(ext) = path.extension().and_then(|value| value.to_str()) else {
            continue;
        };
        if !(ext.eq_ignore_ascii_case("ttf")
            || ext.eq_ignore_ascii_case("otf")
            || ext.eq_ignore_ascii_case("ttc"))
        {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|value| value.to_str()) {
            let token = normalize_font_token(stem);
            if !token.is_empty() {
                out.push((token, path));
            }
        }
    }
}

#[cfg(windows)]
fn system_font_directories() -> Vec<PathBuf> {
    let mut dirs = vec![windows_fonts_dir()];
    if let Some(local_app_data) = env::var_os("LOCALAPPDATA")
        && !local_app_data.is_empty()
    {
        dirs.push(
            PathBuf::from(local_app_data)
                .join("Microsoft")
                .join("Windows")
                .join("Fonts"),
        );
    }
    dirs
}

#[cfg(not(windows))]
fn system_font_directories() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
        PathBuf::from("/System/Library/Fonts"),
        PathBuf::from("/Library/Fonts"),
    ];
    if let Some(home) = env::var_os("HOME")
        && !home.is_empty()
    {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local/share/fonts"));
        dirs.push(home.join(".fonts"));
        dirs.push(home.join("Library/Fonts"));
    }
    dirs
}

#[cfg(windows)]
fn well_known_system_font_paths(normalized: &str) -> Vec<PathBuf> {
    let files: &[&str] = match normalized {
        "segoeui" => &["segoeui.ttf", "SegUIVar.ttf"],
        "segoeuisemibold" => &["seguisb.ttf"],
        "segoeuibold" => &["segoeuib.ttf"],
        "segoeuilight" => &["segoeuil.ttf"],
        "segoeuisemilight" => &["segoeuisl.ttf"],
        "segoeuivariable" => &["SegUIVar.ttf", "segoeui.ttf"],
        "consolas" => &["consola.ttf"],
        "cascadiacode" => &["CascadiaCode.ttf"],
        "cascadiamono" => &["CascadiaMono.ttf"],
        "couriernew" => &["cour.ttf"],
        "lucidaconsole" => &["lucon.ttf"],
        "arial" => &["arial.ttf"],
        "calibri" => &["calibri.ttf"],
        "cambria" => &["cambria.ttc"],
        "georgia" => &["georgia.ttf"],
        "tahoma" => &["tahoma.ttf"],
        "verdana" => &["verdana.ttf"],
        "trebuchetms" => &["trebuc.ttf"],
        "timesnewroman" => &["times.ttf"],
        "bahnschrift" => &["bahnschrift.ttf"],
        "aptos" => &["Aptos.ttf", "segoeui.ttf"],
        _ => &[],
    };
    let dirs = system_font_directories();
    let mut paths = Vec::new();
    for file in files {
        for dir in &dirs {
            paths.push(dir.join(file));
        }
    }
    paths
}

#[cfg(not(windows))]
fn well_known_system_font_paths(normalized: &str) -> Vec<PathBuf> {
    let candidates: &[&str] = match normalized {
        "dejavusans" => &["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"],
        "dejavusansbold" => &["/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"],
        "dejavusansmono" => &["/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"],
        "notosans" => &["/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"],
        "notosansmono" => &["/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf"],
        "liberationsans" => &["/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"],
        "liberationmono" => &["/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf"],
        "arial" => &["/System/Library/Fonts/Supplemental/Arial.ttf"],
        "couriernew" => &["/System/Library/Fonts/Supplemental/Courier New.ttf"],
        "menlo" => &["/System/Library/Fonts/Menlo.ttc"],
        "helvetica" => &["/System/Library/Fonts/Helvetica.ttc"],
        _ => &[],
    };
    candidates.iter().map(PathBuf::from).collect()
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
        let canvas = &definitions.families[&canvas_font_family()];
        assert_eq!(canvas.first().map(String::as_str), Some("Ubuntu-Light"));
        for face in &definitions.families[&FontFamily::Proportional] {
            assert_eq!(canvas.iter().filter(|entry| *entry == face).count(), 1);
        }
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

    #[test]
    fn theme_font_definitions_preserve_fallbacks_host_families_and_gracefully_fallback() {
        let mut definitions = build_font_definitions();
        let host_family = FontFamily::Name(Arc::from("HostCustomHeading"));
        definitions
            .families
            .insert(host_family.clone(), vec!["Allo Variable".to_owned()]);

        let missing = ShellThemeTypography {
            proportional_font: Some("DefinitelyMissingFont9000".to_owned()),
            heading_font: Some("AlsoMissingHeading9000".to_owned()),
            monospace_font: Some("MissingMono9000".to_owned()),
            ..ShellThemeTypography::default()
        };
        apply_theme_typography_to_definitions(&mut definitions, &missing);
        assert_eq!(
            definitions.families.get(&host_family).map(Vec::as_slice),
            Some(&["Allo Variable".to_owned()][..]),
            "host-registered custom font families must be preserved"
        );
        assert_eq!(
            definitions
                .families
                .get(&ShellThemeTypography::theme_proportional_family())
                .and_then(|faces| faces.first())
                .map(String::as_str),
            Some("Allo Variable"),
            "unavailable proportional font must fall back to Allo Variable"
        );
        assert_eq!(
            definitions
                .families
                .get(&ShellThemeTypography::theme_monospace_family())
                .and_then(|faces| faces.first())
                .map(String::as_str),
            Some("Hack"),
            "unavailable monospace font must fall back to Hack"
        );
        assert!(
            definitions
                .families
                .get(&ShellThemeTypography::theme_proportional_family())
                .is_some_and(|faces| faces
                    .iter()
                    .any(|face| face.contains("Emoji") || face.contains("emoji"))),
            "emoji fallback must stay in theme-proportional chain"
        );

        // Requesting a bundled font by name resolves without touching disk.
        let bundled = ShellThemeTypography {
            proportional_font: Some("Hack".to_owned()),
            heading_font: None,
            monospace_font: Some("Allo Variable".to_owned()),
            ..ShellThemeTypography::default()
        };
        apply_theme_typography_to_definitions(&mut definitions, &bundled);
        assert_eq!(
            definitions
                .families
                .get(&ShellThemeTypography::theme_proportional_family())
                .and_then(|faces| faces.first())
                .map(String::as_str),
            Some("Hack")
        );
        assert_eq!(
            definitions
                .families
                .get(&ShellThemeTypography::theme_heading_family())
                .and_then(|faces| faces.first())
                .map(String::as_str),
            Some("Hack"),
            "heading should inherit proportional_font when heading_font is unset"
        );
        assert_eq!(
            definitions
                .families
                .get(&ShellThemeTypography::theme_monospace_family())
                .and_then(|faces| faces.first())
                .map(String::as_str),
            Some("Allo Variable")
        );

        // On Windows, Teamy Slate resolves Segoe UI / Segoe UI Semibold / Consolas (reusing
        // already-loaded host fallback entries when present) while keeping bundled UI symbols
        // and emoji fallbacks behind them.
        if cfg!(windows) {
            let slate = ShellThemeTypography::teamy_slate();
            let slate_defs = build_font_definitions_for(&slate);
            let prop_first = slate_defs
                .families
                .get(&ShellThemeTypography::theme_proportional_family())
                .and_then(|faces| faces.first())
                .map(String::as_str);
            assert!(
                matches!(prop_first, Some("segoe-ui" | "theme-font:segoeui")),
                "expected Segoe UI primary face, got {prop_first:?}"
            );
            assert_eq!(
                slate_defs
                    .families
                    .get(&ShellThemeTypography::theme_heading_family())
                    .and_then(|faces| faces.first())
                    .map(String::as_str),
                Some("theme-font:segoeuisemibold")
            );
            let mono_first = slate_defs
                .families
                .get(&ShellThemeTypography::theme_monospace_family())
                .and_then(|faces| faces.first())
                .map(String::as_str);
            assert!(
                matches!(mono_first, Some("consolas" | "theme-font:consolas")),
                "expected Consolas primary face, got {mono_first:?}"
            );
            let mut fonts = FontsImpl::new(TextOptions::default(), slate_defs);
            for family in [
                ShellThemeTypography::theme_proportional_family(),
                ShellThemeTypography::theme_heading_family(),
                ShellThemeTypography::theme_monospace_family(),
            ] {
                let mut font = fonts.font(&family);
                let chars = font.characters();
                for probe in ['A', '▸', '▾', '✓', '◆'] {
                    assert!(
                        chars.contains_key(&probe),
                        "{family:?} lost fallback glyph {probe:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn heading_change_and_canvas_relink_share_the_next_pass_without_a_system_font() {
        let context = Context::default();
        let mut initial = build_font_definitions();
        let heading = ShellThemeTypography::theme_heading_family();
        let canvas = canvas_font_family();
        // The editor test exercises actual glyphs on supported hosts. Here,
        // register a bundled face under the same key on every platform.
        let fallback = initial.font_data["Ubuntu-Light"].clone();
        initial
            .font_data
            .insert(CANVAS_FALLBACK_FACE.into(), fallback);
        assert_ne!(initial.families[&heading][0], "Hack");
        let mut expected = initial.families[&canvas].clone();
        expected.push(CANVAS_FALLBACK_FACE.into());
        context.set_fonts(initial);
        let changed = ShellThemeTypography {
            heading_font: Some("Hack".into()),
            ..Default::default()
        };
        let mut output = context.run_ui(RawInput::default(), |ui| {
            assert!(sync_theme_fonts(ui, &changed));
        });
        output.textures_delta.clear();
        let mut output = context.run_ui(RawInput::default(), |ui| {
            ui.fonts_mut(|fonts| {
                let families = &fonts.definitions().families;
                assert_eq!(families[&heading][0], "Hack");
                assert_eq!(families[&canvas], expected);
            });
            assert!(!sync_theme_fonts(ui, &changed));
        });
        output.textures_delta.clear();
    }

    #[test]
    fn sync_theme_fonts_caches_by_family_tuple_and_only_rebuilds_on_change() {
        let context = Context::default();
        install(&context);
        let default_typography = ShellThemeTypography::default();
        let slate_typography = ShellThemeTypography::teamy_slate();

        let run = |typography: &ShellThemeTypography| -> bool {
            let mut rebuilt = false;
            let mut output = context.run_ui(RawInput::default(), |ui| {
                rebuilt = sync_theme_fonts(ui, typography);
                typography.apply_to_ui_style(ui);
                ui.heading("Heading");
                ui.label("Body");
                ui.monospace("Code");
            });
            output.textures_delta.clear();
            rebuilt
        };

        // Startup build_font_definitions() already matches default (None, None, None).
        assert!(!run(&default_typography));
        assert!(!run(&default_typography));
        // Switching to Teamy Slate triggers exactly one rebuild, then hits cache.
        assert!(run(&slate_typography));
        assert!(!run(&slate_typography));
        // Changing only numeric font sizes does not rebuild FontDefinitions.
        let bigger_slate = ShellThemeTypography {
            body_size: 18.0,
            ..slate_typography
        };
        assert!(!run(&bigger_slate));
        // Switching back to default rebuilds once, then hits cache.
        assert!(run(&default_typography));
        assert!(!run(&default_typography));
    }
}
