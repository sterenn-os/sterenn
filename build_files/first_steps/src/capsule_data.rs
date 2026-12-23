// Capsule of the day: the capsules, in their order, built into the program
// from capsule/capsules.tsv (made with capsule/make.py, which also cuts the
// pictures). A later edition may add capsules at the end of the list: the
// total is always read from it.

use crate::i18n::{fill, tr};
use std::path::PathBuf;
use std::sync::OnceLock;

/// The pictures, 1920 x 1080 (also the wallpaper's file), and their small
/// copies in thumbs/, 270 x 180. Not with the wallpapers: COSMIC Settings
/// must not list capsules the person has not received.
pub const DIR: &str = "/usr/share/sterenn/capsule";

const DATA: &str = include_str!("../capsule/capsules.tsv");

/// The most characters of a title and of a text, in any language
pub const TITLE_MOST: usize = 32;
pub const TEXT_MOST: usize = 230;

#[derive(Debug)]
pub struct Capsule {
    pub slug: &'static str,
    /// As the source asks for it, never translated
    pub credit: &'static str,
    /// Shared under CC BY 4.0 (ESA's): its license follows the credit
    pub cc_by: bool,
    /// In English, the key of its translations
    pub title: &'static str,
    pub text: &'static str,
}

fn parse(data: &'static str) -> Vec<Capsule> {
    let mut lines = data.lines();
    let keys: Vec<&str> = lines.next().unwrap_or_default().split('\t').collect();
    let at = |name: &str| keys.iter().position(|key| *key == name);
    let (Some(slug), Some(licence), Some(credit), Some(title), Some(text)) = (
        at("slug"),
        at("licence"),
        at("credit"),
        at("title"),
        at("text"),
    ) else {
        return Vec::new();
    };
    lines
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| {
            let fields: Vec<&'static str> = line.split('\t').collect();
            Some(Capsule {
                slug: fields.get(slug)?,
                credit: fields.get(credit)?,
                cc_by: fields.get(licence)?.starts_with("CC BY 4.0"),
                title: fields.get(title)?,
                text: fields.get(text)?,
            })
        })
        .collect()
}

/// Every capsule, in the order they arrive
pub fn all() -> &'static [Capsule] {
    static ALL: OnceLock<Vec<Capsule>> = OnceLock::new();
    ALL.get_or_init(|| parse(DATA))
}

impl Capsule {
    pub fn picture(&self) -> PathBuf {
        PathBuf::from(DIR).join(format!("{}.jpg", self.slug))
    }

    pub fn thumb(&self) -> PathBuf {
        PathBuf::from(DIR)
            .join("thumbs")
            .join(format!("{}.jpg", self.slug))
    }

    /// "Picture: NASA/JPL-Caltech." The credit as the source words it, one
    /// full stop at its end, and the license for ESA's
    pub fn credit_line(&self) -> String {
        let mut line = fill(tr("Picture: {}"), self.credit);
        if !self.credit.ends_with('.') {
            line.push('.');
        }
        if self.cc_by {
            line.push_str(" CC BY 4.0.");
        }
        line
    }
}

/// The size of a JPEG picture, read from its frame header
pub fn jpeg_size(bytes: &[u8]) -> Option<(u16, u16)> {
    if bytes.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut at = 2;
    while at + 9 < bytes.len() {
        if bytes[at] != 0xFF {
            return None;
        }
        let marker = bytes[at + 1];
        let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        // Start of frame (baseline, progressive...), not DHT, JPG or DAC
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let height = u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]);
            let width = u16::from_be_bytes([bytes[at + 7], bytes[at + 8]]);
            return Some((width, height));
        }
        at += 2 + length;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list() {
        let all = all();
        assert!(all.len() >= 60);
        assert_eq!(all[0].slug, "cosmic-cliffs");
        let mut slugs: Vec<&str> = all.iter().map(|capsule| capsule.slug).collect();
        slugs.sort_unstable();
        slugs.dedup();
        assert_eq!(slugs.len(), all.len(), "a slug twice");
        for capsule in all {
            assert!(capsule.title.chars().count() <= 26, "{}", capsule.slug);
            assert!(capsule.text.chars().count() <= 190, "{}", capsule.slug);
        }
        assert_eq!(all.iter().filter(|capsule| capsule.cc_by).count(), 16);
        // The numbers of the file are the order
        let numbers: Vec<usize> = DATA
            .lines()
            .skip(1)
            .filter_map(|line| line.split('\t').next()?.parse().ok())
            .collect();
        assert_eq!(numbers, (1..=all.len()).collect::<Vec<_>>());
    }

    #[test]
    fn credit_lines() {
        let nasa = Capsule {
            slug: "x",
            credit: "NASA/JPL-Caltech",
            cc_by: false,
            title: "",
            text: "",
        };
        assert_eq!(nasa.credit_line(), "Picture: NASA/JPL-Caltech.");
        let esa = Capsule {
            credit: "ESA/Hubble & NASA, A. Riess et al.",
            cc_by: true,
            ..nasa
        };
        assert_eq!(
            esa.credit_line(),
            "Picture: ESA/Hubble & NASA, A. Riess et al. CC BY 4.0."
        );
    }

    #[test]
    fn jpeg_sizes() {
        // The start of a progressive JPEG: its JFIF block, then its frame
        let mut picture = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        picture.extend_from_slice(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
        picture.extend_from_slice(&[0xFF, 0xC2, 0x00, 0x11, 0x08, 0x04, 0x38, 0x07, 0x80, 0x03]);
        picture.extend_from_slice(&[0; 9]);
        assert_eq!(jpeg_size(&picture), Some((1920, 1080)));
        assert_eq!(jpeg_size(b"not a picture"), None);
    }
}
