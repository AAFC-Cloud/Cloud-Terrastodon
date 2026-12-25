use super::CanvasAsset;
use super::canvas_data_url_span::CanvasDataUrlSpan;
use crate::interactive_scene_fields::SceneFieldViews;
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

    pub fn data_url<'s>(&self, raw: &'s str) -> Result<Cow<'s, str>> {
        if let Some(span) = self
            .json
            .substr_range(raw)
            .and_then(|range| self.images.get(&range.start))
        {
            let file = self
                .source
                .as_ref()
                .ok_or_else(|| eyre!("Missing original drawing"))?;
            return span.read(file).map(Cow::Owned);
        }
        facet_json::from_str_borrowed(raw).wrap_err("Reading image dataURL")
    }
}

impl CanvasPortableJson<'static> {
    // Small images already fit in a read buffer. Leave those inline to
    // avoid seeking back for every icon or tiny clipboard attachment.
    const BUFFER: usize = 64 * 1024;

    pub fn open(path: &Path, scope: Option<&CancellationScope>) -> Result<Self> {
        let mut input = BufReader::with_capacity(Self::BUFFER, File::open(path)?);
        let mut json = Vec::new();
        let mut images = HashMap::new();
        let mut position = 0_u64;
        let mut opening = None;
        loop {
            if let Some(scope) = scope {
                scope.bail_if_cancelled()?;
            }
            let read = input.read_until(b'"', &mut json)?;
            if read == 0 || json.last() != Some(&b'"') {
                break;
            }
            position += read as u64;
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
                images.insert(start, CanvasDataUrlSpan::new(original, url));
                // Keep both quotes, the entire MIME prefix and comma. An
                // unmatched placeholder can never decode as a valid image.
                let keep = start + prefix.len() + 2;
                json.truncate(keep);
                json.push(b'"');
            }
        }
        let mut source = input.into_inner();
        let json = String::from_utf8(json)?;
        if images.is_empty() {
            return Ok(Self::memory(json));
        }
        if !Self::only_file_images(&json, &images) {
            // A large data URL in opaque metadata (or even a JSON key)
            // belongs to its owner. Preserve the complete document.
            drop(json);
            source.rewind()?;
            let mut original = String::new();
            source.read_to_string(&mut original)?;
            return Ok(Self::memory(original));
        }
        Ok(Self {
            json: Cow::Owned(json),
            source: Some(source),
            images,
        })
    }

    fn inline_image(raw: &[u8]) -> Option<(&str, &str)> {
        let scheme = b"data:image/";
        if raw.len() <= Self::BUFFER || !raw.get(1..1 + scheme.len())?.eq_ignore_ascii_case(scheme)
        {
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
