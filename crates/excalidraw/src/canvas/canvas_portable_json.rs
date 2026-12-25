use super::CanvasAsset;
use super::canvas_data_url_span::CanvasDataUrlSpan;
use super::canvas_source_bytes::READ_SIZE;
use super::canvas_source_bytes::read_text;
use crate::excalidraw_scene_view::ExcalidrawSceneView;
use crate::interactive_scene_fields::SceneFieldViews;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::file_map;
use eyre::Context;
use eyre::Result;
use eyre::eyre;
use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fs::File;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Read;
use std::io::Seek;
use std::path::Path;
use teamy_cancellation::CancellationScope;

/// Excalidraw scene or clipboard JSON. Keep ordinary fields intact and
/// retain large inline image strings by byte range in the same open file.
/// Only the original files map may refer back to those ranges.
pub(super) struct CanvasPortableJson<'a> {
    json: Cow<'a, str>,
    source: Option<File>,
    images: HashMap<usize, CanvasDataUrlSpan>,
}

impl<'a> CanvasPortableJson<'a> {
    pub fn memory(text: impl Into<Cow<'a, str>>) -> Self {
        Self {
            json: text.into(),
            source: None,
            images: HashMap::new(),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.json
    }

    pub fn data_url<'s>(
        &self,
        raw: &'s str,
        scope: Option<&CancellationScope>,
    ) -> Result<Cow<'s, str>> {
        if let Some(span) = self
            .json
            .substr_range(raw)
            .and_then(|range| self.images.get(&range.start))
        {
            let file = self
                .source
                .as_ref()
                .ok_or_else(|| eyre!("Missing original drawing"))?;
            return span.read(file, scope).map(Cow::Owned);
        }
        facet_json::from_str_borrowed(raw).wrap_err("Reading image dataURL")
    }
}

impl CanvasPortableJson<'static> {
    pub fn open(path: &Path, scope: Option<&CancellationScope>) -> Result<Self> {
        let mut input = BufReader::with_capacity(READ_SIZE, File::open(path)?);
        let mut images = HashMap::new();
        let mut json = Self::compact(&mut input, scope, |start, original, url| {
            images.insert(start, CanvasDataUrlSpan::new(original, url));
        })?;
        let mut source = input.into_inner();
        if images.is_empty() {
            return Ok(Self::memory(json));
        }
        if !Self::only_file_images(&json, &images) {
            // A large data URL in opaque metadata (or even a JSON key)
            // belongs to its owner. Preserve the complete document.
            drop(json);
            source.rewind()?;
            return Ok(Self::memory(read_text(source, scope)?));
        }
        json.shrink_to_fit();
        Ok(Self {
            json: Cow::Owned(json),
            source: Some(source),
            images,
        })
    }

    /// Folder discovery only needs the discriminator and visible element
    /// count. A data URL can be neither a relevant key nor a boolean flag.
    /// Never publish the compact text or use it as an import here.
    pub fn visible_count(path: &Path, scope: &CancellationScope) -> Result<Option<usize>> {
        let input = BufReader::with_capacity(READ_SIZE, File::open(path)?);
        let json = Self::compact(input, Some(scope), |_, _, _| {})?;
        let view = if path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("json"))
        {
            let json = json.trim_start_matches('\u{feff}').trim_start();
            if !json.starts_with('{') {
                return Ok(None);
            }
            let Some(view) = ExcalidrawSceneView::if_scene(json)? else {
                return Ok(None);
            };
            view
        } else {
            ExcalidrawSceneView::read(&json)?
        };
        Ok(Some(view.elements.iter().filter(|e| !deleted(e)).count()))
    }

    fn compact(
        mut input: impl BufRead,
        scope: Option<&CancellationScope>,
        mut record: impl FnMut(usize, u64, &str),
    ) -> Result<String> {
        let mut json = Vec::new();
        let mut position = 0_u64;
        let mut opening = None;
        loop {
            if let Some(scope) = scope {
                scope.bail_if_cancelled()?;
            }
            // A single string can exceed the entire rest of the scene.
            // Return to the cancellation checkpoint on long token reads.
            let read = input
                .by_ref()
                .take(READ_SIZE as u64)
                .read_until(b'"', &mut json)?;
            if read == 0 {
                break;
            }
            position += read as u64;
            if json.last() != Some(&b'"') {
                continue;
            }
            let quote = json.len() - 1;
            // Only locate string boundaries. Facet validates the strings
            // and parses the object, including escaped field names.
            if json[..quote]
                .iter()
                .rev()
                .take_while(|&&c| c == b'\\')
                .count()
                % 2
                == 1
            {
                continue;
            }
            let Some((start, original)) = opening.take() else {
                opening = Some((quote, position));
                continue;
            };
            if let Some((prefix, url)) = Self::inline_image(&json[start..]) {
                record(start, original, url);
                // Keep both quotes, the entire MIME prefix and comma. An
                // unmatched placeholder can never decode as a valid image.
                let keep = start + prefix.len() + 2;
                json.truncate(keep);
                json.push(b'"');
            }
        }
        Ok(String::from_utf8(json)?)
    }

    // Small images fit in one read buffer. Leave those inline to
    // avoid seeking back for every icon or tiny clipboard attachment.
    fn inline_image(raw: &[u8]) -> Option<(&str, &str)> {
        let scheme = b"data:image/";
        if raw.len() <= READ_SIZE || !raw.get(1..1 + scheme.len())?.eq_ignore_ascii_case(scheme) {
            return None;
        }
        let text = std::str::from_utf8(raw).ok()?;
        let url: &str = facet_json::from_str_borrowed(text).ok()?;
        let (prefix, data) = url.split_once(',')?;
        (url.len() + 2 == raw.len() && !data.is_empty() && CanvasAsset::is_base64_image(prefix))
            .then_some((prefix, url))
    }

    /// Match by position in the borrowed input, never by the text of a
    /// placeholder. A user-supplied string cannot alias another field.
    fn only_file_images(json: &str, images: &HashMap<usize, CanvasDataUrlSpan>) -> bool {
        let Ok(header) = facet_json::from_str_borrowed::<SceneFieldViews<'_>>(
            json.trim_start_matches('\u{feff}'),
        ) else {
            return false;
        };
        let Some(raw) = file_map(&header) else {
            return false;
        };
        let Ok(files) = facet_json::from_str_borrowed::<HashMap<String, SceneFieldViews<'_>>>(raw)
        else {
            return false;
        };
        let positions: HashSet<_> = files
            .values()
            .filter_map(|fields| fields.get("dataURL"))
            .filter_map(|raw| json.substr_range(raw.as_str()))
            .map(|range| range.start)
            .collect();
        images.keys().all(|offset| positions.contains(offset))
    }
}

#[cfg(test)]
#[path = "canvas_portable_json_tests.rs"]
mod tests;
