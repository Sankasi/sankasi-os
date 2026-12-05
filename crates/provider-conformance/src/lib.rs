//! BL1914: the provider adapter conformance suite. Any provider adapter (local disk, SFTP, SMB, a cloud drive, a fake) is run
//! through [`run`], which checks list, stat, read, write, rename and trash, and that the adapter's [`Capabilities`] tell the
//! truth: an operation it reports as unsupported returns [`ProviderError::Unsupported`] and changes nothing, never half
//! succeeds, and an operation it reports as supported works.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderError {
    /// The provider does not do this; nothing was changed.
    Unsupported,
    NotFound,
    Other(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub read: bool,
    pub write: bool,
    pub rename: bool,
    pub trash: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

/// Paths are provider-relative strings with `/` separators.
pub trait ProviderAdapter {
    fn capabilities(&self) -> Capabilities;
    fn list(&self, dir: &str) -> Result<Vec<Entry>, ProviderError>;
    fn stat(&self, path: &str) -> Result<Entry, ProviderError>;
    fn read(&self, path: &str) -> Result<Vec<u8>, ProviderError>;
    fn write(&self, path: &str, data: &[u8]) -> Result<(), ProviderError>;
    fn rename(&self, from: &str, to: &str) -> Result<(), ProviderError>;
    fn trash(&self, path: &str) -> Result<(), ProviderError>;
}

/// What the provider already holds: `dir` contains `file` with `contents`, and the adapter may write new names under `dir`.
pub struct Fixture {
    pub dir: String,
    pub file: String,
    pub contents: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub check: &'static str,
    pub why: String,
}

fn names(a: &dyn ProviderAdapter, dir: &str) -> Vec<String> {
    let mut v: Vec<String> = a.list(dir).map(|l| l.into_iter().map(|e| e.name).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Run every check; an empty result means the adapter conforms.
pub fn run(a: &dyn ProviderAdapter, fx: &Fixture) -> Vec<Failure> {
    let mut f: Vec<Failure> = Vec::new();
    let mut fail = |check: &'static str, why: String| f.push(Failure { check, why });
    let caps = a.capabilities();
    let path = format!("{}/{}", fx.dir, fx.file);

    // list and stat
    match a.list(&fx.dir) {
        Ok(l) if l.iter().any(|e| e.name == fx.file) => {}
        other => fail("list", format!("the folder should list {}: {other:?}", fx.file)),
    }
    match a.stat(&path) {
        Ok(e) if e.size == fx.contents.len() as u64 && !e.is_dir => {}
        other => fail("stat", format!("stat of {path} should give its size {}: {other:?}", fx.contents.len())),
    }
    if a.stat(&format!("{}/__missing__", fx.dir)) != Err(ProviderError::NotFound) {
        fail("stat", "a missing file must be NotFound".into());
    }

    // read
    match (caps.read, a.read(&path)) {
        (true, Ok(d)) if d == fx.contents => {}
        (true, other) => fail("read", format!("read is reported supported but gave {other:?}")),
        (false, Err(ProviderError::Unsupported)) => {}
        (false, other) => fail("read", format!("read is reported unsupported but gave {other:?}")),
    }

    // write
    let new = format!("{}/written.bin", fx.dir);
    let before = names(a, &fx.dir);
    match (caps.write, a.write(&new, b"conformance")) {
        (true, Ok(())) => {
            if a.read(&new).ok().as_deref() != Some(&b"conformance"[..]) {
                fail("write", "what was written reads back differently".into());
            }
        }
        (true, other) => fail("write", format!("write is reported supported but gave {other:?}")),
        (false, Err(ProviderError::Unsupported)) => {
            if names(a, &fx.dir) != before {
                fail("write", "an unsupported write changed the folder".into());
            }
        }
        (false, other) => fail("write", format!("write is reported unsupported but gave {other:?}")),
    }

    // rename
    let renamed = format!("{}/renamed.bin", fx.dir);
    let before = names(a, &fx.dir);
    match (caps.rename, a.rename(&path, &renamed)) {
        (true, Ok(())) => {
            let now = names(a, &fx.dir);
            if now.contains(&fx.file) || !now.contains(&"renamed.bin".to_string()) {
                fail("rename", format!("after rename the folder lists {now:?}"));
            }
            let _ = a.rename(&renamed, &path); // put it back for the next checks
        }
        (true, other) => fail("rename", format!("rename is reported supported but gave {other:?}")),
        (false, Err(ProviderError::Unsupported)) => {
            if names(a, &fx.dir) != before {
                fail("rename", "an unsupported rename changed the folder".into());
            }
        }
        (false, other) => fail("rename", format!("rename is reported unsupported but gave {other:?}")),
    }

    // trash
    let before = names(a, &fx.dir);
    match (caps.trash, a.trash(&path)) {
        (true, Ok(())) => {
            if names(a, &fx.dir).contains(&fx.file) {
                fail("trash", "a trashed file is still listed".into());
            }
        }
        (true, other) => fail("trash", format!("trash is reported supported but gave {other:?}")),
        (false, Err(ProviderError::Unsupported)) => {
            if names(a, &fx.dir) != before {
                fail("trash", "an unsupported trash changed the folder".into());
            }
            if a.read(&path).ok().as_deref().is_some_and(|d| d != &fx.contents[..]) {
                fail("trash", "an unsupported trash damaged the file".into());
            }
        }
        (false, other) => fail("trash", format!("trash is reported unsupported but gave {other:?}")),
    }
    f
}
