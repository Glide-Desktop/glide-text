use std::path::Path;
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Encoding {
    #[default]
    Utf8,
    Utf16Le,
    Utf16Be,
    Latin1,
}

impl Encoding {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::Latin1 => "ISO-8859-1",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ending {
    #[default]
    Lf,
    CrLf,
}

impl Ending {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
        }
    }

    const fn bytes(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub text: String,
    pub encoding: Encoding,
    pub bom: bool,
    pub ending: Ending,
    pub mixed: bool,
    pub suspect: bool,
    pub disk: Option<SystemTime>,
}

impl Decoded {
    pub(crate) fn plain(text: String) -> Self {
        Self {
            text,
            encoding: Encoding::Utf8,
            bom: false,
            ending: Ending::Lf,
            mixed: false,
            suspect: false,
            disk: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    Binary,
    Corrupt,
    Large(u64),
    Io(String),
}

pub const MAX_BYTES: u64 = 64 * 1024 * 1024;

pub(super) fn utf16(bytes: &[u8], little: bool) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let units = bytes.chunks_exact(2).map(|pair| {
        if little { u16::from_le_bytes([pair[0], pair[1]]) } else { u16::from_be_bytes([pair[0], pair[1]]) }
    });
    char::decode_utf16(units).collect::<Result<String, _>>().ok()
}

fn latin1(bytes: &[u8]) -> (String, Encoding, bool) {
    (bytes.iter().map(|&byte| char::from(byte)).collect(), Encoding::Latin1, false)
}

pub(super) const DAMAGE_LIMIT: usize = 8;

#[must_use]
pub fn damaged_utf8(bytes: &[u8]) -> bool {
    let mut rest = bytes;
    let (mut broken, mut wide) = (0usize, 0usize);
    loop {
        let (valid, after) = match std::str::from_utf8(rest) {
            Ok(valid) => (valid, None),
            Err(error) => {
                let (valid, after) = rest.split_at(error.valid_up_to());
                let skip = error.error_len().unwrap_or(after.len());
                (std::str::from_utf8(valid).unwrap_or_default(), Some(&after[skip..]))
            }
        };
        wide += valid.chars().filter(|c| !c.is_ascii()).count();
        let Some(after) = after else { break };
        broken += 1;
        if broken > DAMAGE_LIMIT {
            return false;
        }
        rest = after;
    }
    broken > 0 && wide >= broken
}

fn normalise(text: &str) -> (String, Ending, bool) {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    let lone = text.matches('\r').count() - crlf;
    let ending = if crlf > lf { Ending::CrLf } else { Ending::Lf };
    let mixed = [crlf, lf, lone].iter().filter(|count| **count > 0).count() > 1;
    let text = if text.contains('\r') { text.replace("\r\n", "\n").replace('\r', "\n") } else { text.to_string() };
    (text, ending, mixed)
}

pub fn decode(bytes: &[u8]) -> Result<Decoded, LoadError> {
    let (text, encoding, bom) = if let Some(rest) = bytes.strip_prefix(b"\xef\xbb\xbf") {
        match std::str::from_utf8(rest) {
            Ok(text) => (text.to_string(), Encoding::Utf8, true),
            Err(_) => latin1(bytes),
        }
    } else if let Some(rest) = bytes.strip_prefix(b"\xff\xfe") {
        (utf16(rest, true).ok_or(LoadError::Corrupt)?, Encoding::Utf16Le, true)
    } else if let Some(rest) = bytes.strip_prefix(b"\xfe\xff") {
        (utf16(rest, false).ok_or(LoadError::Corrupt)?, Encoding::Utf16Be, true)
    } else if bytes[..bytes.len().min(8192)].contains(&0) {
        return Err(LoadError::Binary);
    } else {
        match std::str::from_utf8(bytes) {
            Ok(text) => (text.to_string(), Encoding::Utf8, false),
            Err(_) => (bytes.iter().map(|&byte| char::from(byte)).collect(), Encoding::Latin1, false),
        }
    };
    let suspect = encoding == Encoding::Latin1 && damaged_utf8(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes));
    let (text, ending, mixed) = normalise(&text);
    Ok(Decoded { text, encoding, bom, ending, mixed, suspect, disk: None })
}

#[must_use]
pub fn encode(text: &str, encoding: Encoding, bom: bool, ending: Ending) -> Vec<u8> {
    let text = if ending == Ending::Lf { text.to_string() } else { text.replace('\n', ending.bytes()) };
    match encoding {
        Encoding::Utf8 => {
            let mut bytes = if bom { b"\xef\xbb\xbf".to_vec() } else { Vec::new() };
            bytes.extend_from_slice(text.as_bytes());
            bytes
        }
        Encoding::Utf16Le | Encoding::Utf16Be => {
            let little = encoding == Encoding::Utf16Le;
            let mut bytes = if little { vec![0xff, 0xfe] } else { vec![0xfe, 0xff] };
            for unit in text.encode_utf16() {
                bytes.extend_from_slice(&if little { unit.to_le_bytes() } else { unit.to_be_bytes() });
            }
            bytes
        }
        Encoding::Latin1 => text.chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect(),
    }
}

#[must_use]
pub fn fits(text: &str, encoding: Encoding) -> bool {
    encoding != Encoding::Latin1 || text.chars().all(|c| u32::from(c) < 256)
}

pub fn read(path: &Path) -> Result<Decoded, LoadError> {
    use std::io::Read;
    let failed = |error: std::io::Error| LoadError::Io(error.to_string());
    let mut file = std::fs::File::open(path).map_err(failed)?;
    let meta = file.metadata().map_err(failed)?;
    if meta.len() > MAX_BYTES {
        return Err(LoadError::Large(meta.len()));
    }
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0));
    file.read_to_end(&mut bytes).map_err(failed)?;
    Ok(Decoded { disk: meta.modified().ok(), ..decode(&bytes)? })
}

pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<SystemTime> {
    use std::os::unix::fs::FileExt;
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Err(error) = glide_config::write_atomic(&target, bytes, 0o644) {
        if error.kind() != std::io::ErrorKind::PermissionDenied && error.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(error);
        }
        let file = std::fs::OpenOptions::new().write(true).open(&target)?;
        let old = file.metadata()?.len();
        let head = bytes.len().min(usize::try_from(old).unwrap_or(usize::MAX));
        // Grow past the old end first so ENOSPC strikes before any original byte is touched, then roll back to it.
        if let Err(error) = file.write_all_at(&bytes[head..], head as u64) {
            let _ = file.set_len(old);
            return Err(error);
        }
        file.write_all_at(&bytes[..head], 0)?;
        file.set_len(bytes.len() as u64)?;
        file.sync_all()?;
    }
    modified(&target).ok_or_else(|| std::io::Error::other("the saved file vanished"))
}

#[must_use]
pub fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}
