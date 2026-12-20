//! For the plane oracle's tests (Planes, docs/ports/construction-planes.md): the plane file,
//! as tests/oracle holds it or as a test writes it, and the attachments of its cases.
#![allow(dead_code)]

use std::path::Path;

use silico_oracle::features::{self, Attachment, Cases, FeatureCase, PartDesignFeature};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

/// The plane file's cases, as tests/oracle holds it.
pub fn cases() -> Cases {
    features::load_planes(Path::new(CASES)).unwrap().unwrap()
}

/// The plane file's text, as tests/oracle holds it.
pub fn plane_file() -> String {
    std::fs::read_to_string(Path::new(CASES).join(features::PLANES)).unwrap()
}

/// `text` loaded as the plane file of a directory of its own.
pub fn loaded_text(text: &str) -> Result<Option<Cases>, String> {
    let temp = tempfile::Builder::new()
        .prefix("silico-plane-oracle-")
        .tempdir()
        .unwrap();
    std::fs::write(temp.path().join(features::PLANES), text).unwrap();
    features::load_planes(temp.path())
}

/// The attachment of the sketch on a datum in `case`'s model.
pub fn sketch_attachment(case: &mut FeatureCase) -> &mut Attachment {
    let mut found = case.model.iter_mut().filter_map(|f| match f {
        PartDesignFeature::SketchOnDatum { attachment, .. } => Some(attachment),
        _ => None,
    });
    let attachment = found.next().unwrap();
    assert!(found.next().is_none(), "{}", case.name);
    attachment
}

/// The attachment of the datum `id` in `case`'s model.
pub fn datum_attachment<'c>(case: &'c mut FeatureCase, id: &str) -> &'c mut Attachment {
    case.model
        .iter_mut()
        .find_map(|f| match f {
            PartDesignFeature::Datum(d) if d.id == id => Some(&mut d.attachment),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no datum {id}"))
}
