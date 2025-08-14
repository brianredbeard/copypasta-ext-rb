//! OSC 5522 escape sequence to set clipboard contents.
//!
//! This provider can set clipboard contents by outputting a sequence to stdout in supported
//! terminals. It uses kitty's clipboard protocol, OSC 5522, to be exact.
//!
//! Getting clipboard contents is not supported through this context and will error.
//!
//! ## Benefits
//!
//! - Keeps contents in clipboard for the terminal lifetime even after your application exists.
//! - Supports terminals that implement the kitty clipboard protocol.
//!
//! ## Drawbacks
//!
//! - Requires terminal that supports these escape codes.
//! - Doesn't catch errors while setting clipboard contents.
//! - Cannot get clipboard contents.
//!
//! # Examples
//!
//! ```rust,no_run
//! use copypasta_ext::prelude::*;
//! use copypasta_ext::osc5522::Osc5522ClipboardContext;
//!
//! let mut ctx = Osc5522ClipboardContext::new().unwrap();
//! ctx.set_contents("some string".into()).unwrap();
//! ```
//!
//! Use `new_with` to combine with another context such as [`X11ClipboardContext`][X11ClipboardContext] to support getting clipboard contents as well.
//!
//! ```rust,no_run
//! use copypasta_ext::prelude::*;
//! use copypasta_ext::osc5522::Osc5522ClipboardContext;
//! use copypasta_ext::x11_bin::X11BinClipboardContext;
//!
//! let mut ctx = Osc5522ClipboardContext::new_with(X11BinClipboardContext::new().unwrap()).unwrap();
//! println!("{:?}", ctx.get_contents());
//! ctx.set_contents("some string".into()).unwrap();
//! ```
//!
//! [X11ClipboardContext]: https://docs.rs/copypasta/*/copypasta/x11_clipboard/struct.X11ClipboardContext.html

use std::error::Error as StdError;
use std::fmt;
use std::io::Write;

use base64::engine::Engine;

use crate::combined::CombinedClipboardContext;
use crate::display::DisplayServer;
use crate::prelude::*;

/// Platform specific context.
///
/// Alias for `Osc5522ClipboardContext` on supported platforms, aliases to standard
/// `ClipboardContext` provided by `rust-clipboard` on other platforms.
pub type ClipboardContext = Osc5522ClipboardContext;

/// OSC 5522 escape sequence to set clipboard contents.
///
/// See module documentation for more information.
pub struct Osc5522ClipboardContext;

impl Osc5522ClipboardContext {
    pub fn new() -> Result<Self, Box<dyn StdError>> {
        Ok(Self)
    }

    /// Construct combined with another context for getting the clipboard.
    ///
    /// This clipboard context only supports setting the clipboard contents.
    /// You can combine this with the given context to support getting clipboard contents as well
    /// to get the best of both worlds.
    pub fn new_with<G>(get: G) -> Result<CombinedClipboardContext<G, Self>, Box<dyn StdError>>
    where
        G: ClipboardProvider,
    {
        Self::new()?.with(get)
    }

    /// Combine this context with another context for getting the clipboard.
    ///
    /// This clipboard context only supports setting the clipboard contents.
    /// You can combine this with the given context to support getting clipboard contents as well
    /// to get the best of both worlds.
    pub fn with<G>(self, get: G) -> Result<CombinedClipboardContext<G, Self>, Box<dyn StdError>>
    where
        G: ClipboardProvider,
    {
        Ok(CombinedClipboardContext(get, self))
    }
}

fn set_contents_to<W: Write>(writer: &mut W, contents: String) -> std::io::Result<()> {
    // Use OSC 5522 escape sequence to set clipboard through `writer`
    // Start transmission
    write!(writer, "\x1B]5522;type=write\x1B\\")?;

    // Prepare MIME type
    let mime = base64::engine::general_purpose::STANDARD.encode("text/plain");

    // Chunk and send data
    for chunk in contents.as_bytes().chunks(4096) {
        let encoded_chunk = base64::engine::general_purpose::STANDARD.encode(chunk);
        write!(writer, "\x1B]5522;type=wdata:mime={};{}\x1B\\", mime, encoded_chunk)?;
    }

    // End transmission
    write!(writer, "\x1B]5522;type=wdata\x1B\\")?;
    Ok(())
}

impl ClipboardProvider for Osc5522ClipboardContext {
    fn get_contents(&mut self) -> crate::ClipResult<String> {
        Err(Error::Unsupported.into())
    }

    fn set_contents(&mut self, contents: String) -> crate::ClipResult<()> {
        set_contents_to(&mut std::io::stdout(), contents).map_err(Into::into)
    }
}

impl ClipboardProviderExt for Osc5522ClipboardContext {
    fn display_server(&self) -> Option<DisplayServer> {
        Some(DisplayServer::Tty)
    }

    fn has_bin_lifetime(&self) -> bool {
        false
    }
}

/// Represents OSC 5522 clipboard related error.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// Getting clipboard contents is not supported.
    Unsupported,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Unsupported => write!(
                f,
                "Getting clipboard contents is not supported through this context"
            ),
        }
    }
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[test]
    fn get_unsupported() {
        let mut ctx = Osc5522ClipboardContext::new().unwrap();
        let result = ctx.get_contents();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert_eq!(
            err.to_string(),
            "Getting clipboard contents is not supported through this context"
        );
    }

    #[test]
    fn set_empty() {
        let mut writer = Vec::new();
        set_contents_to(&mut writer, "".to_string()).unwrap();
        let expected = "\x1B]5522;type=write\x1B\\\x1B]5522;type=wdata\x1B\\";
        assert_eq!(std::str::from_utf8(&writer).unwrap(), expected);
    }

    #[test]
    fn set_short() {
        let mut writer = Vec::new();
        set_contents_to(&mut writer, "hello".to_string()).unwrap();
        let expected = "\x1B]5522;type=write\x1B\\\x1B]5522;type=wdata:mime=dGV4dC9wbGFpbg==;aGVsbG8=\x1B\\\x1B]5522;type=wdata\x1B\\";
        assert_eq!(std::str::from_utf8(&writer).unwrap(), expected);
    }

    #[test]
    fn set_long() {
        let mut writer = Vec::new();
        let contents = "a".repeat(4097);
        set_contents_to(&mut writer, contents.clone()).unwrap();

        let mime = base64::engine::general_purpose::STANDARD.encode("text/plain");
        let chunk1_b64 =
            base64::engine::general_purpose::STANDARD.encode(&contents.as_bytes()[0..4096]);
        let chunk2_b64 =
            base64::engine::general_purpose::STANDARD.encode(&contents.as_bytes()[4096..]);

        let expected = format!(
            "\x1B]5522;type=write\x1B\\\x1B]5522;type=wdata:mime={};{}\x1B\\\x1B]5522;type=wdata:mime={};{}\x1B\\\x1B]5522;type=wdata\x1B\\",
            mime, chunk1_b64, mime, chunk2_b64
        );
        assert_eq!(std::str::from_utf8(&writer).unwrap(), expected);
    }
}
