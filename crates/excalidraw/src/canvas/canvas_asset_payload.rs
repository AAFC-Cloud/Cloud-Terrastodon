use super::CanvasAssetDigest;
use facet::Facet;

/// Either decoded image bytes with their original data URL prefix, or a
/// complete opaque URL. Only the first form is eligible for rendering.
#[derive(Clone, Debug, Facet, PartialEq)]
#[repr(u8)]
pub(super) enum CanvasAssetPayload {
    Base64 {
        prefix: String,
        digest: CanvasAssetDigest,
    },
    OpaqueDataUrl(CanvasAssetDigest),
}
