//! A decoder for JPEG that decodes nothing.
//!
//! GPUI and the library for its icons can show photographs. The editor has none: it
//! draws diagrams, curves and bodies itself, its icons are drawings of lines, and no
//! file that it opens is a picture. The real decoder would be 0.18 MB more to load for
//! everybody who opens the page. This has the functions that those libraries call, and
//! each of them says that there is no picture.

pub extern crate zune_core;

use std::marker::PhantomData;

use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;

/// Why there is no picture.
pub mod errors {
    use std::fmt;

    /// What a decoder can say. Only [`FormatStatic`](Self::FormatStatic) happens here;
    /// callers name the others.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum DecodeErrors {
        /// The picture is of a kind that is not known.
        Unsupported(&'static str),
        /// The picture is too large.
        LargeDimensions(usize),
        /// Something else, in words.
        FormatStatic(&'static str),
    }

    impl fmt::Display for DecodeErrors {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Self::Unsupported(why) | Self::FormatStatic(why) => f.write_str(why),
                Self::LargeDimensions(size) => write!(f, "a picture of {size} is too large"),
            }
        }
    }

    impl std::error::Error for DecodeErrors {}
}

use errors::DecodeErrors;

const NONE: DecodeErrors = DecodeErrors::FormatStatic("this program shows no JPEG pictures");

/// The size of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageInfo {
    /// Its width in pixels.
    pub width: u16,
    /// Its height in pixels.
    pub height: u16,
}

/// A decoder that never has a picture.
#[derive(Debug)]
pub struct JpegDecoder<T> {
    options: DecoderOptions,
    source: PhantomData<T>,
}

impl<T> JpegDecoder<T> {
    /// A decoder with the usual options.
    pub fn new(source: T) -> Self {
        Self::new_with_options(source, DecoderOptions::default())
    }

    /// A decoder, which does not look at what it is given.
    pub fn new_with_options(_source: T, options: DecoderOptions) -> Self {
        Self { options, source: PhantomData }
    }

    /// The options that it was given.
    #[must_use]
    pub const fn options(&self) -> &DecoderOptions {
        &self.options
    }

    /// Takes other options.
    pub fn set_options(&mut self, options: DecoderOptions) {
        self.options = options;
    }

    /// Says that there is no picture.
    ///
    /// # Errors
    ///
    /// Always.
    pub const fn decode_headers(&mut self) -> Result<(), DecodeErrors> {
        Err(NONE)
    }

    /// Says that there is no picture.
    ///
    /// # Errors
    ///
    /// Always.
    pub const fn decode(&mut self) -> Result<Vec<u8>, DecodeErrors> {
        Err(NONE)
    }

    /// Says that there is no picture.
    ///
    /// # Errors
    ///
    /// Always.
    pub const fn decode_into(&mut self, _place: &mut [u8]) -> Result<(), DecodeErrors> {
        Err(NONE)
    }
}

/// What is known of a picture: nothing.
macro_rules! nothing {
    ($($name:ident: $kind:ty),*) => {
        impl<T> JpegDecoder<T> {
            $(
                /// Nothing, as there is no picture.
                #[must_use]
                pub const fn $name(&self) -> Option<$kind> {
                    None
                }
            )*
        }
    };
}

nothing! {
    info: ImageInfo,
    dimensions: (usize, usize),
    input_colorspace: ColorSpace,
    output_colorspace: ColorSpace,
    icc_profile: Vec<u8>,
    exif: &Vec<u8>,
    xmp: &Vec<u8>,
    iptc: &Vec<u8>
}
