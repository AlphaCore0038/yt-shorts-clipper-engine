use serde::{Deserialize, Serialize};
use std::path::Path;

/// Result of validating a source media file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationResult {
    pub path: String,
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// Validate a source media file before associating it with a project.
pub fn validate<P: AsRef<Path>>(path: P) -> ValidationResult {
    let path_str = path.as_ref().to_string_lossy().to_string();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    // Check file exists
    if !path.as_ref().exists() {
        errors.push(format!("File does not exist: {path_str}"));
        return ValidationResult {
            path: path_str,
            valid: false,
            errors,
            warnings,
        };
    }

    // Check it's a file (not a directory)
    if !path.as_ref().is_file() {
        errors.push(format!("Path is not a file: {path_str}"));
        return ValidationResult {
            path: path_str,
            valid: false,
            errors,
            warnings,
        };
    }

    // Check file size > 0
    let metadata = match path.as_ref().metadata() {
        Ok(m) => m,
        Err(e) => {
            errors.push(format!("Cannot read file metadata: {e}"));
            return ValidationResult {
                path: path_str,
                valid: false,
                errors,
                warnings,
            };
        }
    };

    if metadata.len() == 0 {
        errors.push(format!("File is empty: {path_str}"));
        return ValidationResult {
            path: path_str,
            valid: false,
            errors,
            warnings,
        };
    }

    // Warn about large files (> 4GB)
    if metadata.len() > 4_294_967_296 {
        warnings.push("File is larger than 4GB; processing may be slow".to_string());
    }

    // Try to probe with ffprobe
    match crate::media::probe::probe(path) {
        Ok(probe) => {
            if !probe.has_video {
                errors.push("No video stream found in file".to_string());
            }
            if probe.duration.is_none() || probe.duration.unwrap_or(0.0) <= 0.0 {
                warnings.push("Could not determine media duration".to_string());
            }
            if probe.width.is_none() || probe.height.is_none() {
                warnings.push("Could not determine video dimensions".to_string());
            }
        }
        Err(e) => {
            errors.push(format!("FFprobe failed: {e}"));
        }
    }

    ValidationResult {
        path: path_str,
        valid: errors.is_empty(),
        errors,
        warnings,
    }
}

/// Validate that a path has a supported video extension.
pub fn has_supported_extension<P: AsRef<Path>>(path: P) -> bool {
    let ext = path
        .as_ref()
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    matches!(
        ext.to_lowercase().as_str(),
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "m4v"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_has_supported_extension_mp4() {
        assert!(has_supported_extension("test.mp4"));
        assert!(has_supported_extension("test.MP4"));
        assert!(has_supported_extension("test.m4v"));
    }

    #[test]
    fn test_has_supported_extension_mkv() {
        assert!(has_supported_extension("test.mkv"));
        assert!(has_supported_extension("test.MKV"));
    }

    #[test]
    fn test_has_supported_extension_mov() {
        assert!(has_supported_extension("test.mov"));
        assert!(has_supported_extension("test.MOV"));
    }

    #[test]
    fn test_has_supported_extension_unsupported() {
        assert!(!has_supported_extension("test.txt"));
        assert!(!has_supported_extension("test.jpg"));
        assert!(!has_supported_extension("test.mp3"));
        assert!(!has_supported_extension("test"));
    }

    #[test]
    fn test_validate_nonexistent_file() {
        let result = validate("/nonexistent/path/to/file.mp4");
        assert!(!result.valid);
        assert!(!result.errors.is_empty());
        assert!(result.errors.iter().any(|e| e.contains("does not exist")));
    }

    #[test]
    fn test_validate_empty_file() {
        use std::io::Write;
        let temp_file = std::env::temp_dir().join("clipper_test_empty.mp4");
        {
            let mut f = std::fs::File::create(&temp_file).unwrap();
            f.write_all(b"").unwrap();
        }
        let result = validate(&temp_file);
        assert!(!result.valid);
        assert!(result.errors.iter().any(|e| e.contains("empty")));
        let _ = std::fs::remove_file(&temp_file);
    }

    #[test]
    fn test_validation_result_serialization() {
        let result = ValidationResult {
            path: "test.mp4".to_string(),
            valid: true,
            errors: vec![],
            warnings: vec!["Test warning".to_string()],
        };
        let json = serde_json::to_string(&result).unwrap();
        let deserialized: ValidationResult = serde_json::from_str(&json).unwrap();
        assert_eq!(result.valid, deserialized.valid);
        assert_eq!(result.warnings, deserialized.warnings);
    }
}
