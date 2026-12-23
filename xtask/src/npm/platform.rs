//! The platforms that have a package.

/// One platform. Its name, `<os>-<cpu>`, is that of Node's `process.platform`
/// and `process.arch`, and of npm's `os` and `cpu`.
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Platform {
    #[value(name = "darwin-arm64")]
    DarwinArm64,
    #[value(name = "darwin-x64")]
    DarwinX64,
    #[value(name = "linux-x64")]
    LinuxX64,
    #[value(name = "linux-arm64")]
    LinuxArm64,
    #[value(name = "win32-x64")]
    Win32X64,
}

impl Platform {
    pub const ALL: [Self; 5] = [
        Self::DarwinArm64,
        Self::DarwinX64,
        Self::LinuxX64,
        Self::LinuxArm64,
        Self::Win32X64,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::DarwinArm64 => "darwin-arm64",
            Self::DarwinX64 => "darwin-x64",
            Self::LinuxX64 => "linux-x64",
            Self::LinuxArm64 => "linux-arm64",
            Self::Win32X64 => "win32-x64",
        }
    }

    pub fn os(self) -> &'static str {
        match self {
            Self::DarwinArm64 | Self::DarwinX64 => "darwin",
            Self::LinuxX64 | Self::LinuxArm64 => "linux",
            Self::Win32X64 => "win32",
        }
    }

    pub fn cpu(self) -> &'static str {
        match self {
            Self::DarwinArm64 | Self::LinuxArm64 => "arm64",
            Self::DarwinX64 | Self::LinuxX64 | Self::Win32X64 => "x64",
        }
    }

    pub fn binary(self) -> &'static str {
        match self {
            Self::Win32X64 => "bigjson.exe",
            _ => "bigjson",
        }
    }
}
