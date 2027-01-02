//! Explicit manifest of the Unicode data releases linked by Aflyx.
//!
//! All frontend properties are pinned to Unicode 18.0.0. Compile-time
//! assertions prevent an upstream dependency update from silently mixing
//! Unicode releases across identifiers, normalization, segmentation, width,
//! Script_Extensions and security analysis.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnicodeDataVersions {
    pub xid: (u64, u64, u64),
    pub normalization: (u64, u64, u64),
    pub segmentation: (u64, u64, u64),
    pub display_width: (u64, u64, u64),
    pub script_extensions: (u64, u64, u64),
    pub security_profile: (u64, u64, u64),
}

const fn widen(version: (u8, u8, u8)) -> (u64, u64, u64) {
    (version.0 as u64, version.1 as u64, version.2 as u64)
}

/// Exact versions of every Unicode table used by the frontend.
pub const UNICODE_DATA_VERSIONS: UnicodeDataVersions = UnicodeDataVersions {
    xid: widen(unicode_ident::UNICODE_VERSION),
    normalization: widen(unicode_normalization::UNICODE_VERSION),
    segmentation: unicode_segmentation::UNICODE_VERSION,
    display_width: widen(unicode_width::UNICODE_VERSION),
    script_extensions: unicode_script::UNICODE_VERSION,
    security_profile: unicode_security::UNICODE_VERSION,
};

const _: () = {
    assert!(
        UNICODE_DATA_VERSIONS.xid == (18, 0, 0),
        "XID tables changed: review Unicode policy"
    );
    assert!(
        UNICODE_DATA_VERSIONS.normalization == (18, 0, 0),
        "normalization tables changed"
    );
    assert!(
        UNICODE_DATA_VERSIONS.segmentation == (18, 0, 0),
        "segmentation tables changed"
    );
    assert!(
        UNICODE_DATA_VERSIONS.display_width == (18, 0, 0),
        "width tables changed"
    );
    assert!(
        UNICODE_DATA_VERSIONS.script_extensions == (18, 0, 0),
        "script tables changed"
    );
    assert!(
        UNICODE_DATA_VERSIONS.security_profile == (18, 0, 0),
        "UTS39 tables changed"
    );
};

impl UnicodeDataVersions {
    pub fn is_uniform(self) -> bool {
        self.xid == self.normalization
            && self.xid == self.segmentation
            && self.xid == self.display_width
            && self.xid == self.script_extensions
            && self.xid == self.security_profile
    }

    pub fn describe(self) -> String {
        fn version(value: (u64, u64, u64)) -> String {
            format!("{}.{}.{}", value.0, value.1, value.2)
        }
        format!(
            "XID {}; NFC/NFD {}; segmentation {}; display-width {}; Script_Extensions {}; UTS39 {}",
            version(self.xid),
            version(self.normalization),
            version(self.segmentation),
            version(self.display_width),
            version(self.script_extensions),
            version(self.security_profile),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::UNICODE_DATA_VERSIONS;

    #[test]
    fn unicode_data_versions_match_the_reviewed_lockfile_policy() {
        assert_eq!(UNICODE_DATA_VERSIONS.security_profile, (18, 0, 0));
        assert_eq!(UNICODE_DATA_VERSIONS.script_extensions, (18, 0, 0));
        assert_eq!(UNICODE_DATA_VERSIONS.normalization, (18, 0, 0));
        assert_eq!(UNICODE_DATA_VERSIONS.segmentation, (18, 0, 0));
        assert_eq!(UNICODE_DATA_VERSIONS.display_width, (18, 0, 0));
        assert_eq!(UNICODE_DATA_VERSIONS.xid, (18, 0, 0));
        assert!(UNICODE_DATA_VERSIONS.is_uniform());
    }
}
