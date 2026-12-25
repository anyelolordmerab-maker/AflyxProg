//! Aflyx-owned target descriptions. Profiles describe an ABI; they do not
//! imply that code generation or linking for that target is implemented.

use std::collections::HashSet;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Architecture {
    X86_64,
    Aarch64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperatingSystem {
    Linux,
    Android,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectFormat {
    Elf64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CallingConvention {
    SystemV64,
    Aapcs64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Endianness {
    Little,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DataLayout {
    pub pointer_bits: u8,
    pub pointer_alignment_bytes: u8,
    pub stack_alignment_bytes: u16,
    pub endianness: Endianness,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetSpec {
    pub triple: String,
    pub architecture: Architecture,
    pub operating_system: OperatingSystem,
    pub object_format: ObjectFormat,
    pub calling_convention: CallingConvention,
    pub data_layout: DataLayout,
    pub cpu_features: Vec<String>,
    pub android_api_level: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetError {
    UnsupportedAndroidApi(u32),
    InconsistentTarget,
    InvalidDataLayout,
    InvalidCpuFeature(String),
    DuplicateCpuFeature(String),
}

impl fmt::Display for TargetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedAndroidApi(level) => write!(
                f,
                "Android AArch64 requires API level 21 or newer; got {level}"
            ),
            Self::InconsistentTarget => f.write_str(
                "target triple, OS, architecture, object format or ABI are inconsistent",
            ),
            Self::InvalidDataLayout => f.write_str("target data layout is invalid"),
            Self::InvalidCpuFeature(feature) => write!(f, "invalid CPU feature: {feature:?}"),
            Self::DuplicateCpuFeature(feature) => write!(f, "duplicate CPU feature: {feature}"),
        }
    }
}
impl std::error::Error for TargetError {}

impl TargetSpec {
    pub fn linux_x86_64() -> Self {
        Self {
            triple: "x86_64-unknown-linux-gnu".into(),
            architecture: Architecture::X86_64,
            operating_system: OperatingSystem::Linux,
            object_format: ObjectFormat::Elf64,
            calling_convention: CallingConvention::SystemV64,
            data_layout: DataLayout {
                pointer_bits: 64,
                pointer_alignment_bytes: 8,
                stack_alignment_bytes: 16,
                endianness: Endianness::Little,
            },
            cpu_features: Vec::new(),
            android_api_level: None,
        }
    }

    pub fn android_aarch64(api_level: u32) -> Result<Self, TargetError> {
        if api_level < 21 {
            return Err(TargetError::UnsupportedAndroidApi(api_level));
        }
        let target = Self {
            triple: "aarch64-linux-android".into(),
            architecture: Architecture::Aarch64,
            operating_system: OperatingSystem::Android,
            object_format: ObjectFormat::Elf64,
            calling_convention: CallingConvention::Aapcs64,
            data_layout: DataLayout {
                pointer_bits: 64,
                pointer_alignment_bytes: 8,
                stack_alignment_bytes: 16,
                endianness: Endianness::Little,
            },
            cpu_features: Vec::new(),
            android_api_level: Some(api_level),
        };
        target.validate()?;
        Ok(target)
    }

    pub fn validate(&self) -> Result<(), TargetError> {
        let layout = self.data_layout;
        if layout.pointer_bits != 64
            || !layout.pointer_alignment_bytes.is_power_of_two()
            || !layout.stack_alignment_bytes.is_power_of_two()
            || layout.stack_alignment_bytes < 16
            || layout.endianness != Endianness::Little
        {
            return Err(TargetError::InvalidDataLayout);
        }
        let mut features = HashSet::new();
        for feature in &self.cpu_features {
            if feature.trim().is_empty() {
                return Err(TargetError::InvalidCpuFeature(feature.clone()));
            }
            if !features.insert(feature) {
                return Err(TargetError::DuplicateCpuFeature(feature.clone()));
            }
        }
        let consistent = match (
            self.architecture,
            self.operating_system,
            self.calling_convention,
        ) {
            (Architecture::X86_64, OperatingSystem::Linux, CallingConvention::SystemV64) => {
                self.triple == "x86_64-unknown-linux-gnu" && self.android_api_level.is_none()
            }
            (Architecture::Aarch64, OperatingSystem::Android, CallingConvention::Aapcs64) => {
                self.triple == "aarch64-linux-android"
                    && self.android_api_level.is_some_and(|level| level >= 21)
            }
            _ => false,
        };
        if !consistent || self.object_format != ObjectFormat::Elf64 {
            return Err(TargetError::InconsistentTarget);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_x86_64_profile_is_valid() {
        let target = TargetSpec::linux_x86_64();
        assert_eq!(target.validate(), Ok(()));
        assert_eq!(target.calling_convention, CallingConvention::SystemV64);
    }

    #[test]
    fn android_aarch64_requires_api_21() {
        assert_eq!(
            TargetSpec::android_aarch64(20),
            Err(TargetError::UnsupportedAndroidApi(20))
        );
        let target = TargetSpec::android_aarch64(21).expect("API 21 is the AArch64 minimum");
        assert_eq!(target.validate(), Ok(()));
        assert_eq!(target.calling_convention, CallingConvention::Aapcs64);
    }

    #[test]
    fn inconsistent_triple_is_rejected() {
        let mut target = TargetSpec::linux_x86_64();
        target.triple = "aarch64-linux-android".into();
        assert_eq!(target.validate(), Err(TargetError::InconsistentTarget));
    }

    #[test]
    fn invalid_alignment_is_rejected() {
        let mut target = TargetSpec::linux_x86_64();
        target.data_layout.stack_alignment_bytes = 12;
        assert_eq!(target.validate(), Err(TargetError::InvalidDataLayout));
    }

    #[test]
    fn empty_and_duplicate_cpu_features_are_rejected() {
        let mut target = TargetSpec::linux_x86_64();
        target.cpu_features = vec![" ".into()];
        assert!(matches!(
            target.validate(),
            Err(TargetError::InvalidCpuFeature(_))
        ));
        target.cpu_features = vec!["sse2".into(), "sse2".into()];
        assert!(matches!(
            target.validate(),
            Err(TargetError::DuplicateCpuFeature(_))
        ));
    }
}
