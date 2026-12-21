//! CleanNet patch: OpenType GPOS pair kerning (the `kern` feature).
//!
//! ab_glyph only reads the legacy `kern` table. Segoe UI Variable has no such
//! table and keeps its kerning in GPOS, so without this its text runs ~1.3%
//! wider than a browser sets it.

use owned_ttf_parser::{
    gpos::{PairAdjustment, PositioningSubtable},
    AsFaceRef as _, GlyphId, OwnedFace, Tag,
};

pub struct GposKern {
    face: OwnedFace,
    lookups: Vec<u16>,
}

impl GposKern {
    /// `None` when the face has no GPOS `kern` feature.
    pub fn new(bytes: Vec<u8>, index: u32) -> Option<Self> {
        let face = OwnedFace::from_vec(bytes, index).ok()?;
        let mut lookups: Vec<u16> = {
            let gpos = face.as_face_ref().tables().gpos?;
            gpos.features
                .into_iter()
                .filter(|f| f.tag == Tag::from_bytes(b"kern"))
                .flat_map(|f| f.lookup_indices.into_iter())
                .collect()
        };
        lookups.sort_unstable();
        lookups.dedup();
        (!lookups.is_empty()).then_some(Self { face, lookups })
    }

    /// Advance adjustment for `a` followed by `b`, in design units: each
    /// `kern` lookup contributes its first subtable that covers the pair.
    pub fn pair(&self, a: u16, b: u16) -> i32 {
        let Some(gpos) = self.face.as_face_ref().tables().gpos else {
            return 0;
        };
        let (a, b) = (GlyphId(a), GlyphId(b));
        let mut total = 0;
        for &li in &self.lookups {
            let Some(lookup) = gpos.lookups.get(li) else {
                continue;
            };
            for sub in lookup.subtables.into_iter::<PositioningSubtable<'_>>() {
                let PositioningSubtable::Pair(pair) = sub else {
                    continue;
                };
                let record = match pair {
                    PairAdjustment::Format1 { coverage, sets } => coverage
                        .get(a)
                        .and_then(|i| sets.get(i))
                        .and_then(|set| set.get(b)),
                    PairAdjustment::Format2 {
                        coverage,
                        classes,
                        matrix,
                    } => {
                        if coverage.get(a).is_none() {
                            continue;
                        }
                        matrix.get((classes.0.get(a), classes.1.get(b)))
                    }
                };
                if let Some((first, _)) = record {
                    total += i32::from(first.x_advance);
                    break;
                }
            }
        }
        total
    }
}

