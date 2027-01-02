//! UTS #39 identifier security analysis.
//!
//! Findings are advisory by default. Confusable skeletons are comparison keys
//! only: they must never replace source spelling, identifier identity, or
//! display text. All frontend Unicode property tables are pinned to Unicode
//! 18.0.0 and checked by `unicode_data`; characters unknown to the security
//! profile are not treated as restricted.

use unicode_normalization::UnicodeNormalization;
use unicode_security::{
    is_potential_mixed_script_confusable_char, GeneralSecurityProfile, MixedScript,
    RestrictionLevelDetection, skeleton,
};
pub use unicode_security::RestrictionLevel;

use crate::Span;

/// The Unicode policy data version used by UTS #39 security tables.
pub const SECURITY_UNICODE_VERSION: (u64, u64, u64) = unicode_security::UNICODE_VERSION;

/// Configurable advisory policy for source identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdentifierSecurityConfig {
    pub ascii_only: bool,
    pub check_restricted_characters: bool,
    pub warn_mixed_script: bool,
    pub warn_confusable_skeleton: bool,
    /// Maximum number of findings retained for one identifier, including a truncation marker.
    pub max_issues: usize,
    /// If set, identifiers below this UTS #39 restriction level are errors.
    pub minimum_restriction_level: Option<RestrictionLevel>,
}

impl Default for IdentifierSecurityConfig {
    fn default() -> Self {
        Self {
            ascii_only: false,
            check_restricted_characters: true,
            warn_mixed_script: true,
            warn_confusable_skeleton: true,
            max_issues: 64,
            minimum_restriction_level: None,
        }
    }
}

/// A security issue associated with a byte span in the original identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentifierSecurityIssue {
    pub kind: IdentifierSecurityIssueKind,
    pub span: Span,
    pub character: Option<char>,
}

/// Advisory categories; none silently rewrites or rejects the identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentifierSecurityIssueKind {
    NonAsciiDisallowed,
    RestrictedCharacter,
    MixedScript,
    ConfusableSkeleton,
    TooManyWarnings,
    RestrictionLevel,
}

/// UTS #39 analysis result for one source identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentifierSecurityReport {
    pub issues: Vec<IdentifierSecurityIssue>,
    /// UTS #39 skeleton, for comparison only and never for display or identity.
    pub skeleton: String,
    pub is_single_script: bool,
    pub restriction_level: RestrictionLevel,
    pub security_unicode_version: (u64, u64, u64),
}

/// Analyze an identifier under the default Unicode-aware advisory policy.
pub fn analyze_identifier(identifier: &str) -> IdentifierSecurityReport {
    analyze_identifier_with_config(identifier, IdentifierSecurityConfig::default())
}

/// Analyze an identifier without mutating its source spelling.
pub fn analyze_identifier_with_config(
    identifier: &str,
    config: IdentifierSecurityConfig,
) -> IdentifierSecurityReport {
    let mut issues = Vec::new();

    for (offset, character) in identifier.char_indices() {
        let span = Span::new(offset, offset + character.len_utf8());
        if config.ascii_only && !character.is_ascii() {
            issues.push(IdentifierSecurityIssue {
                kind: IdentifierSecurityIssueKind::NonAsciiDisallowed,
                span,
                character: Some(character),
            });
            continue;
        }

        if config.check_restricted_characters
            && character.identifier_type().is_some()
            && !character.identifier_allowed()
        {
            issues.push(IdentifierSecurityIssue {
                kind: IdentifierSecurityIssueKind::RestrictedCharacter,
                span,
                character: Some(character),
            });
        }
    }

    let is_single_script = identifier.is_empty() || identifier.is_single_script();
    let restriction_level = identifier.detect_restriction_level();
    if let Some(minimum) = config.minimum_restriction_level {
        if !identifier.check_restriction_level(minimum) {
            issues.push(IdentifierSecurityIssue {
                kind: IdentifierSecurityIssueKind::RestrictionLevel,
                span: Span::new(0, identifier.len()),
                character: None,
            });
        }
    }
    let has_mixed_script_confusable = identifier.chars().any(|character| {
        character.identifier_allowed() && is_potential_mixed_script_confusable_char(character)
    });
    if config.warn_mixed_script
        && !identifier.is_empty()
        && !is_single_script
        && has_mixed_script_confusable
    {
        issues.push(IdentifierSecurityIssue {
            kind: IdentifierSecurityIssueKind::MixedScript,
            span: Span::new(0, identifier.len()),
            character: None,
        });
    }

    let skeleton: String = skeleton(identifier).collect();
    let canonical_decomposition: String = identifier.nfd().collect();
    if config.warn_confusable_skeleton && skeleton != canonical_decomposition {
        issues.push(IdentifierSecurityIssue {
            kind: IdentifierSecurityIssueKind::ConfusableSkeleton,
            span: Span::new(0, identifier.len()),
            character: None,
        });
    }

    issues.sort_by(|left, right| {
        left.span.start
            .cmp(&right.span.start)
            .then(left.span.end.cmp(&right.span.end))
            .then((left.kind as u8).cmp(&(right.kind as u8)))
    });
    let issue_limit = config.max_issues.max(1);
    if issues.len() > issue_limit {
        issues.truncate(issue_limit - 1);
        issues.push(IdentifierSecurityIssue {
            kind: IdentifierSecurityIssueKind::TooManyWarnings,
            span: Span::new(0, identifier.len()),
            character: None,
        });
    }

    IdentifierSecurityReport {
        issues,
        skeleton,
        is_single_script,
        restriction_level,
        security_unicode_version: SECURITY_UNICODE_VERSION,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        IdentifierSecurityConfig, IdentifierSecurityIssueKind, RestrictionLevel, analyze_identifier,
        analyze_identifier_with_config,
    };

    #[test]
    fn plain_latin_identifier_has_no_security_findings() {
        let report = analyze_identifier("variable_name42");
        assert!(report.issues.is_empty());
        assert_eq!(report.skeleton, "variable_name42");
        assert!(report.is_single_script);
    }

    #[test]
    fn mixed_script_and_confusable_identifier_are_advisory_findings() {
        let identifier = "pаypаl"; // UTS #39 mixed-script confusable example.
        let report = analyze_identifier(identifier);
        assert!(report.issues.iter().any(|issue| {
            issue.kind == IdentifierSecurityIssueKind::MixedScript
        }));
        assert!(report.issues.iter().any(|issue| {
            issue.kind == IdentifierSecurityIssueKind::ConfusableSkeleton
        }));
        assert_eq!(report.skeleton, "paypal");
    }

    #[test]
    fn whole_script_confusable_is_detected_without_mislabeling_it_mixed_script() {
        // UTS #39 uses the Cyrillic spelling of "scope" as a whole-script
        // confusable example; the source itself remains single-script.
        let report = analyze_identifier("ѕсоре");
        assert!(report.is_single_script);
        assert_eq!(report.skeleton, "scope");
        assert!(report.issues.iter().any(|issue| {
            issue.kind == IdentifierSecurityIssueKind::ConfusableSkeleton
        }));
        assert!(!report.issues.iter().any(|issue| {
            issue.kind == IdentifierSecurityIssueKind::MixedScript
        }));
    }

    #[test]
    fn restricted_invisible_character_is_reported_at_its_utf8_span() {
        let identifier = "name\u{200B}";
        let report = analyze_identifier(identifier);
        let issue = report
            .issues
            .iter()
            .find(|issue| issue.kind == IdentifierSecurityIssueKind::RestrictedCharacter)
            .expect("default-ignorable character is restricted by UTS39");
        assert_eq!(issue.span.start, 4);
        assert_eq!(issue.span.end, identifier.len());
        assert_eq!(issue.character, Some('\u{200B}'));
    }

    #[test]
    fn configured_minimum_restriction_level_is_enforced_explicitly() {
        let config = IdentifierSecurityConfig {
            minimum_restriction_level: Some(RestrictionLevel::HighlyRestrictive),
            ..IdentifierSecurityConfig::default()
        };
        let report = super::analyze_identifier_with_config("pаypal", config);
        assert!(report.issues.iter().any(|issue| {
            issue.kind == IdentifierSecurityIssueKind::RestrictionLevel
        }));
    }

    #[test]
    fn ascii_only_mode_is_explicit_and_does_not_change_default_policy() {
        let identifier = "café";
        assert!(analyze_identifier(identifier).issues.is_empty());
        let report = analyze_identifier_with_config(
            identifier,
            IdentifierSecurityConfig {
                ascii_only: true,
                ..IdentifierSecurityConfig::default()
            },
        );
        assert!(report.issues.iter().any(|issue| {
            issue.kind == IdentifierSecurityIssueKind::NonAsciiDisallowed
        }));
    }

    #[test]
    fn canonical_decomposition_is_not_mistaken_for_a_confusable() {
        let report = analyze_identifier("café");
        assert!(!report.issues.iter().any(|issue| {
            issue.kind == IdentifierSecurityIssueKind::ConfusableSkeleton
        }));
    }

    #[test]
    fn security_findings_are_bounded_for_adversarial_identifiers() {
        let identifier = "\u{200B}".repeat(1_000);
        let report = analyze_identifier_with_config(
            &identifier,
            IdentifierSecurityConfig {
                max_issues: 4,
                ..IdentifierSecurityConfig::default()
            },
        );
        assert_eq!(report.issues.len(), 4);
        assert_eq!(
            report.issues.last().expect("truncation marker").kind,
            IdentifierSecurityIssueKind::TooManyWarnings
        );
    }

    #[test]
    fn skeleton_is_never_used_as_identifier_display_text() {
        let original = "ℝust";
        let report = analyze_identifier(original);
        assert_eq!(original, "ℝust");
        assert_eq!(report.skeleton, "Rust");
    }
}
