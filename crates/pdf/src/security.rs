//! Encrypted PDF files: from the password to the key of the file, and
//! with that key the strings and streams of each object.
//!
//! Most encrypted books are not secret: their publisher only forbade
//! printing or copying, the password to *open* them is empty, and
//! every viewer opens them without a question. A file that does need a
//! password is opened with the one given.
//!
//! This is the "standard security handler" of PDF, all its revisions:
//! RC4 with keys of 40 to 128 bits, and AES with 128 and 256 bits.

use crate::crypt::{md5, rc4, sha256, sha384, sha512, Aes};
use crate::file::File;
use crate::object::{Dict, Object, ObjectId};

/// What the password is filled up with to 32 bytes (old revisions).
const PADDING: [u8; 32] = [
    0x28, 0xbf, 0x4e, 0x5e, 0x4e, 0x75, 0x8a, 0x41, 0x64, 0x00, 0x4e, 0x56, 0xff, 0xfa, 0x01, 0x08, 0x2e,
    0x2e, 0x00, 0xb6, 0xd0, 0x68, 0x3e, 0x80, 0x2f, 0x0c, 0xa9, 0xfe, 0x64, 0x53, 0x69, 0x7a,
];

/// How the strings, or the streams, of a file are encrypted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    /// Not at all.
    Plain,
    Rc4,
    /// AES in CBC mode, with a key for each object.
    Aes,
    /// AES in CBC mode with the key of the file (256 bits).
    AesWhole,
}

/// Why a file could not be unlocked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Locked {
    /// The password is not the right one.
    Password,
    /// The file is encrypted in a way that is not read here.
    Unknown,
}

/// The key of an encrypted file.
pub(crate) struct Security {
    key: Vec<u8>,
    strings: Method,
    streams: Method,
}

impl std::fmt::Debug for Security {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Security").field("strings", &self.strings).field("streams", &self.streams).finish()
    }
}

/// What the `/Encrypt` dictionary says, as far as the key needs it.
struct Lock {
    revision: i64,
    /// Length of the key in bytes.
    length: usize,
    owner: Vec<u8>,
    user: Vec<u8>,
    owner_key: Vec<u8>,
    user_key: Vec<u8>,
    permissions: u32,
    id: Vec<u8>,
    metadata: bool,
}

impl Security {
    /// Unlock a file from its `/Encrypt` dictionary, the first part of
    /// its `/ID` and a password (empty for most books). The password
    /// may be the user's or the owner's.
    pub fn new(file: &File, encrypt: &Dict, id: &[u8], password: &[u8]) -> Result<Self, Locked> {
        if file.value(encrypt, "Filter").as_name() != Some("Standard") {
            return Err(Locked::Unknown);
        }
        let int = |key: &str| file.int(&file.value(encrypt, key));
        let bytes = |key: &str| match file.value(encrypt, key) {
            Object::String(bytes) => bytes.to_vec(),
            _ => Vec::new(),
        };
        let version = int("V").unwrap_or(0);
        let revision = int("R").unwrap_or(2);
        // Which cipher: one for everything in the old versions; named
        // "crypt filters" since version 4.
        let named = |key: &str| -> Option<(Method, Option<i64>)> {
            let name = file.value(encrypt, key);
            let Some(name) = name.as_name().filter(|name| *name != "Identity") else {
                return Some((Method::Plain, None));
            };
            let filters = file.dict(&file.value(encrypt, "CF"))?;
            let filter = file.dict(&file.value(&filters, name))?;
            let method = match file.value(&filter, "CFM").as_name() {
                Some("V2") => Method::Rc4,
                Some("AESV2") => Method::Aes,
                Some("AESV3") => Method::AesWhole,
                Some("None") | None => Method::Plain,
                Some(_) => return None,
            };
            Some((method, file.int(&file.value(&filter, "Length"))))
        };
        let bits = int("Length");
        let (strings, streams, length) = match version {
            1 => (Method::Rc4, Method::Rc4, 5),
            2 | 3 => (Method::Rc4, Method::Rc4, (bits.unwrap_or(40) / 8).clamp(5, 16) as usize),
            4 | 5 => {
                let (strings, of_strings) = named("StrF").ok_or(Locked::Unknown)?;
                let (streams, of_streams) = named("StmF").ok_or(Locked::Unknown)?;
                // The length of a filter is in bytes in some files and
                // in bits in others.
                let of_filter =
                    of_streams.or(of_strings).map(|length| if length < 40 { length * 8 } else { length });
                let length = if version == 5 { 32 } else { bits.or(of_filter).unwrap_or(128) / 8 };
                (strings, streams, length.clamp(5, 32) as usize)
            }
            _ => return Err(Locked::Unknown),
        };
        let lock = Lock {
            revision,
            length,
            owner: bytes("O"),
            user: bytes("U"),
            owner_key: bytes("OE"),
            user_key: bytes("UE"),
            // Written as a signed number; its 32 bits are what counts.
            permissions: int("P").unwrap_or(0) as u32,
            id: id.to_vec(),
            metadata: !matches!(file.value(encrypt, "EncryptMetadata"), Object::Bool(false)),
        };
        let key = match revision {
            2..=4 => lock.old_key(password),
            5 | 6 => lock.new_key(password),
            _ => return Err(Locked::Unknown),
        };
        Ok(Self { key: key.ok_or(Locked::Password)?, strings, streams })
    }

    /// Decrypt a string of object `id`, generation `generation`.
    pub fn string(&self, id: ObjectId, generation: u16, data: &[u8]) -> Vec<u8> {
        self.decrypt(self.strings, id, generation, data)
    }

    /// Decrypt the data of the stream that is object `id`.
    pub fn stream(&self, id: ObjectId, generation: u16, data: Vec<u8>) -> Vec<u8> {
        match self.streams {
            Method::Plain => data,
            method => self.decrypt(method, id, generation, &data),
        }
    }

    fn decrypt(&self, method: Method, id: ObjectId, generation: u16, data: &[u8]) -> Vec<u8> {
        // Each object has a key of its own, made from that of the file
        // and the object's number - but not with AES of 256 bits.
        let own_key = || {
            let mut input = self.key.clone();
            input.extend(&id.to_le_bytes()[..3]);
            input.extend(generation.to_le_bytes());
            if method == Method::Aes {
                input.extend(b"sAlT");
            }
            let mut key = md5(&input).to_vec();
            key.truncate((self.key.len() + 5).min(16));
            key
        };
        let aes = |key: &[u8]| {
            // The first block is the start of the chain; the last ends
            // with as many bytes of padding as their value says.
            let Some((start, rest)) = data.split_first_chunk::<16>() else {
                return Vec::new();
            };
            let Some(aes) = Aes::new(key) else {
                return Vec::new();
            };
            let mut plain = aes.decrypt_chain(*start, rest);
            if let Some(&padding) = plain.last().filter(|&&padding| (1..=16).contains(&padding)) {
                plain.truncate(plain.len().saturating_sub(usize::from(padding)));
            }
            plain
        };
        match method {
            Method::Plain => data.to_vec(),
            Method::Rc4 => rc4(&own_key(), data),
            Method::Aes => aes(&own_key()),
            Method::AesWhole => aes(&self.key),
        }
    }
}

impl Lock {
    /// The key of the file by the old rules (revisions 2 to 4), if the
    /// password is the user's or the owner's.
    fn old_key(&self, password: &[u8]) -> Option<Vec<u8>> {
        let padded = |password: &[u8]| -> [u8; 32] {
            let mut padded = PADDING;
            let length = password.len().min(32);
            padded[..length].copy_from_slice(&password[..length]);
            padded[length..].copy_from_slice(&PADDING[..32 - length]);
            padded
        };
        let as_user = |password: [u8; 32]| -> Option<Vec<u8>> {
            let mut input = password.to_vec();
            input.extend(self.owner.get(..32)?);
            input.extend(self.permissions.to_le_bytes());
            input.extend(&self.id);
            if self.revision >= 4 && !self.metadata {
                input.extend([0xff; 4]);
            }
            let mut key = md5(&input).to_vec();
            if self.revision >= 3 {
                for _ in 0..50 {
                    key = md5(&key[..self.length]).to_vec();
                }
            }
            key.truncate(self.length);
            // Right if it gives what the file keeps for this check.
            let right = if self.revision == 2 {
                rc4(&key, &PADDING) == self.user.get(..32)?
            } else {
                let mut input = PADDING.to_vec();
                input.extend(&self.id);
                let mut check = md5(&input).to_vec();
                for round in 0..20u8 {
                    let turned: Vec<u8> = key.iter().map(|byte| byte ^ round).collect();
                    check = rc4(&turned, &check);
                }
                check == self.user.get(..16)?
            };
            right.then_some(key)
        };
        as_user(padded(password)).or_else(|| {
            // As the owner's password: it unlocks the user's.
            let mut key = md5(&padded(password)).to_vec();
            if self.revision >= 3 {
                for _ in 0..50 {
                    key = md5(&key).to_vec();
                }
            }
            key.truncate(self.length);
            let mut user = self.owner.get(..32)?.to_vec();
            if self.revision == 2 {
                user = rc4(&key, &user);
            } else {
                for round in (0..20u8).rev() {
                    let turned: Vec<u8> = key.iter().map(|byte| byte ^ round).collect();
                    user = rc4(&turned, &user);
                }
            }
            as_user(user.try_into().ok()?)
        })
    }

    /// The key of the file by the new rules (revisions 5 and 6), if the
    /// password is the user's or the owner's.
    fn new_key(&self, password: &[u8]) -> Option<Vec<u8>> {
        let password = &password[..password.len().min(127)];
        let hash = |salt: &[u8], user: &[u8]| -> [u8; 32] {
            if self.revision == 5 {
                sha256(&[password, salt, user].concat())
            } else {
                hardened(password, salt, user)
            }
        };
        // Both of `/U` and `/O`: a hash of 32 bytes, then two salts of
        // 8 - one to check the password, one to unwrap the key.
        let unwrap = |kept: &[u8], wrapped: &[u8], user: &[u8]| -> Option<Vec<u8>> {
            let (expected, check_salt, key_salt) = (kept.get(..32)?, kept.get(32..40)?, kept.get(40..48)?);
            if hash(check_salt, user) != expected {
                return None;
            }
            let aes = Aes::new(&hash(key_salt, user))?;
            Some(aes.decrypt_chain([0; 16], wrapped.get(..32)?))
        };
        unwrap(&self.user, &self.user_key, &[])
            .or_else(|| unwrap(&self.owner, &self.owner_key, self.user.get(..48)?))
    }
}

/// The hash of revision 6: SHA-256, and then at least 64 rounds that
/// each encrypt a long text with AES and hash the result with SHA-256,
/// SHA-384 or SHA-512, as the result itself decides.
fn hardened(password: &[u8], salt: &[u8], user: &[u8]) -> [u8; 32] {
    let mut key = sha256(&[password, salt, user].concat()).to_vec();
    let mut round = 0;
    loop {
        let once = [password, &key, user].concat();
        let text = once.repeat(64);
        let (aes_key, start) = (&key[..16], &key[16..32]);
        let Some(aes) = Aes::new(aes_key) else {
            break;
        };
        let coded = aes.encrypt_chain(start.try_into().unwrap_or([0; 16]), &text);
        let sum: u32 = coded.iter().take(16).map(|&byte| u32::from(byte)).sum();
        key = match sum % 3 {
            0 => sha256(&coded).to_vec(),
            1 => sha384(&coded).to_vec(),
            _ => sha512(&coded).to_vec(),
        };
        round += 1;
        let last = coded.last().copied().map_or(0, u32::from);
        if round >= 64 && round >= last + 32 {
            break;
        }
    }
    std::array::from_fn(|i| key.get(i).copied().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use cogitata_model::BookError;

    use super::*;

    /// One small file (a page with a line drawn on it, a title and two
    /// keywords), encrypted by qpdf in each way. The owner's password
    /// is "owner" in all; the user's is empty or "secret".
    const FILES: [(&str, &[u8], &str); 6] = [
        ("RC4, 40 bits", include_bytes!("testdata/rc4-40.pdf"), ""),
        ("RC4, 128 bits", include_bytes!("testdata/rc4-128.pdf"), ""),
        ("AES, 128 bits", include_bytes!("testdata/aes-128-secret.pdf"), "secret"),
        ("AES, 256 bits, in object streams", include_bytes!("testdata/aes-256-packed.pdf"), ""),
        ("AES, 256 bits", include_bytes!("testdata/aes-256-secret.pdf"), "secret"),
        ("AES, 256 bits, revision 5", include_bytes!("testdata/aes-256-r5-secret.pdf"), "secret"),
    ];

    /// The title, the second keyword and the content of the page.
    fn read(file: &File) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let string = |object: Object| match file.resolve(&object) {
            Object::String(bytes) => bytes.to_vec(),
            other => panic!("{other:?}"),
        };
        let info = file.dict(file.trailer.get("Info").unwrap()).unwrap();
        let keywords = file.value(&info, "Keywords");
        let pages = file.dict(file.root().unwrap().get("Pages").unwrap()).unwrap();
        let page = file.dict(&file.value(&pages, "Kids").as_array().unwrap()[0]).unwrap();
        let content = file.stream(page.get("Contents").unwrap()).unwrap();
        (string(file.value(&info, "Title")), string(keywords.as_array().unwrap()[1].clone()), content)
    }

    #[test]
    fn locked_files_open_with_the_users_password_or_the_owners() {
        for (name, data, password) in FILES {
            for password in [password, "owner"] {
                let file = File::load_with(data.to_vec(), password.as_bytes())
                    .unwrap_or_else(|error| panic!("{name} with {password:?}: {error}"));
                let (title, keyword, content) = read(&file);
                assert_eq!(title, b"A locked book", "{name}");
                assert_eq!(keyword, b"two", "{name}");
                assert_eq!(content, b"0 0 m 100 100 l S % the content of the page", "{name}");
            }
        }
    }

    #[test]
    fn a_wrong_password_is_refused_and_says_what_is_needed() {
        for (name, data, password) in FILES {
            let wrong = File::load_with(data.to_vec(), b"not this");
            let Err(BookError::Unsupported(message)) = wrong else { panic!("{name}") };
            assert!(message.contains("does not open"), "{name}: {message}");
            if !password.is_empty() {
                let none = File::load(data.to_vec());
                let Err(BookError::Unsupported(message)) = none else { panic!("{name}") };
                assert!(message.contains("--password"), "{name}: {message}");
            }
        }
    }

    #[test]
    fn a_locked_file_with_a_broken_table_is_unlocked_all_the_same() {
        for (name, data, password) in FILES {
            // The table is not where the file says: the objects are
            // looked for, and the key is worked out from what is found.
            let text = data.to_vec();
            let at = text.windows(9).rposition(|window| window == b"startxref").unwrap();
            let mut broken = text[..at].to_vec();
            broken.extend(b"startxref\n7\n%%EOF\n");
            let file = File::load_with(broken, password.as_bytes())
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(read(&file).0, b"A locked book", "{name}");
        }
    }

    #[test]
    fn damaged_encryption_does_no_harm() {
        // Every byte of the part that describes the encryption, changed
        // in turn: the file opens or is refused, nothing else.
        let (_, data, _) = FILES[4];
        let from = data.windows(8).position(|window| window == b"/Encrypt").unwrap_or(0);
        for at in (from.saturating_sub(600)..data.len()).step_by(11) {
            let mut damaged = data.to_vec();
            damaged[at] ^= 0x55;
            if let Ok(file) = File::load_with(damaged, b"secret") {
                let _ = file.root().map(|root| file.value(&root, "Pages"));
            }
        }
    }

    #[test]
    fn the_hash_of_revision_6_is_as_long_as_it_must_be() {
        // Not a known answer (the files above are that): it ends, and
        // it depends on each of its three inputs.
        let hash = hardened(b"password", b"saltsalt", b"");
        assert_ne!(hash, hardened(b"passwore", b"saltsalt", b""));
        assert_ne!(hash, hardened(b"password", b"saltsalu", b""));
        assert_ne!(hash, hardened(b"password", b"saltsalt", b"u"));
    }
}
