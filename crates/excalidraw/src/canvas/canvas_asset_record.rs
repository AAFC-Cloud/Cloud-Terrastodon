use super::CanvasAssetDigest;
use super::canvas_record::CanvasRecord;
use facet::Facet;

/// On-disk revision schema, including revisions written before opaque
/// data URLs moved out of metadata. CanvasAsset validates the combination
/// of these fields before exposing an original to readers.
#[derive(Facet)]
pub(super) struct CanvasAssetRecord {
    pub metadata: CanvasRecord,
    pub prefix: Option<String>,
    pub digest: Option<CanvasAssetDigest>,
    #[facet(default)]
    pub opaque_data_url: Option<CanvasAssetDigest>,
    #[facet(default)]
    pub raster_size: Option<[u32; 2]>,
}
