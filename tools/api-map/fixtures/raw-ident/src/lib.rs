//! A rustdoc fixture for `tools/check_api.ts`: members named with raw identifiers.

/// Holds members whose upstream names are Rust keywords.
pub mod image {
    /// Upstream `CropImageOptions`, with its `type` member.
    pub struct CropImageOptions {
        /// Upstream `type`.
        pub r#type: Option<String>,
    }
}

/// Holds a `loop` member.
pub mod select {
    /// Upstream `SelectOptions`, with its `loop` member.
    pub struct SelectOptions {
        /// Upstream `loop`.
        pub r#loop: bool,
    }
}
