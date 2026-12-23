//! The names of the packages, read from `npm/names.json`.

use std::fs;
use std::path::Path;

use serde_json::Value;

use super::platform::Platform;

pub struct Names {
    /// The name of the main package.
    pub package: String,
    scope: String,
}

impl Names {
    pub fn read(file: &Path) -> Result<Self, String> {
        let shown = file.display();
        let text = fs::read_to_string(file).map_err(|e| format!("Cannot read {shown}: {e}"))?;
        let value: Value =
            serde_json::from_str(&text).map_err(|e| format!("{shown} is not JSON: {e}"))?;
        let field = |key: &str| match value[key].as_str() {
            Some(text) if !text.is_empty() => Ok(text.to_owned()),
            _ => Err(format!("{shown} has no text `{key}`")),
        };
        Ok(Self {
            package: field("package")?,
            scope: field("platformScope")?,
        })
    }

    pub fn of(&self, platform: Platform) -> String {
        format!("{}/{}", self.scope, platform.name())
    }
}
