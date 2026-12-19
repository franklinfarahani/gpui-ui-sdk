//! A rustdoc fixture for `tools/check_api.ts`: members named with raw
//! identifiers, and renamed items with and without their upstream alias.

/// Holds members whose upstream names are Rust keywords.
pub mod image {
    /// Upstream `CropImageOptions`, with its `type` member.
    pub struct CropImageOptions {
        /// Upstream `type`.
        pub r#type: Option<String>,
    }

    /// Upstream `cropImage`, with its alias.
    #[doc(alias = "cropImage")]
    pub fn crop_image() {}

    /// Upstream `ImageCrop`, whose `flipX` lacks its alias.
    pub struct ImageCrop {
        /// Upstream `flipX`.
        pub flip_x: bool,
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
