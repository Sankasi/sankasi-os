//! The WebDAV client: PROPFIND, GET (with Range), PUT, MOVE, DELETE and the quota properties (RFC 4331).

use crate::util::*;
use std::io::Read;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resource {
    /// Server-relative name segments joined by `/`, without the account's base path; "" is the root.
    pub rel: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime: u64,
    pub etag: String,
}

#[derive(Debug)]
pub enum DavError {
    /// 401 / 403: the server did not accept the credentials.
    Auth,
    NotFound,
    /// 412: the file changed on the server since the etag we hold.
    PreconditionFailed,
    Status(u16),
    Network(String),
    Parse(String),
}

impl DavError {
    pub fn message(&self) -> String {
        match self {
            DavError::Auth => "The server did not accept the user name or app password.".into(),
            DavError::NotFound => "Not found on the server.".into(),
            DavError::PreconditionFailed => "The file changed on the server.".into(),
            DavError::Status(c) => format!("The server answered {c}."),
            DavError::Network(e) => format!("Could not reach the server: {e}"),
            DavError::Parse(e) => format!("The server's answer could not be read: {e}"),
        }
    }
}

pub enum Listing {
    /// 304: the cached listing is current.
    NotModified,
    Fresh { etag: String, resources: Vec<Resource> },
}

pub struct Quota {
    pub used: u64,
    pub available: u64,
}

pub struct Client {
    base: String,
    base_path: String,
    auth: String,
    agent: ureq::Agent,
}

// the credentials never appear in debug output or logs
impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client").field("base", &self.base).field("auth", &"<redacted>").finish()
    }
}

const PROPFIND_BODY: &str = r#"<?xml version="1.0"?><d:propfind xmlns:d="DAV:"><d:prop><d:getcontentlength/><d:getlastmodified/><d:getetag/><d:resourcetype/></d:prop></d:propfind>"#;
const QUOTA_BODY: &str = r#"<?xml version="1.0"?><d:propfind xmlns:d="DAV:"><d:prop><d:quota-available-bytes/><d:quota-used-bytes/></d:prop></d:propfind>"#;

fn map_err(e: ureq::Error) -> DavError {
    match e {
        ureq::Error::Status(401, _) | ureq::Error::Status(403, _) => DavError::Auth,
        ureq::Error::Status(404, _) => DavError::NotFound,
        ureq::Error::Status(412, _) => DavError::PreconditionFailed,
        ureq::Error::Status(c, _) => DavError::Status(c),
        ureq::Error::Transport(t) => DavError::Network(t.to_string()),
    }
}

impl Client {
    pub fn new(url: &str, user: &str, password: &str) -> Client {
        let url = url.trim_end_matches('/').to_string();
        let base_path = url.splitn(4, '/').nth(3).map(|p| format!("/{p}")).unwrap_or_default();
        let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(5)).timeout_read(Duration::from_secs(30)).redirects(0).build();
        Client { base: url, base_path, auth: basic_auth(user, password), agent }
    }

    fn url(&self, rel: &str) -> String {
        format!("{}/{}", self.base, pct_encode_path(rel.trim_matches('/')))
    }

    fn req(&self, method: &str, rel: &str) -> ureq::Request {
        self.agent.request(method, &self.url(rel)).set("Authorization", &self.auth)
    }

    /// PROPFIND `rel` (Depth 1 for a folder, 0 for one file). `if_none_match` is the listing etag we hold.
    pub fn propfind(&self, rel: &str, depth: u8, if_none_match: Option<&str>) -> Result<Listing, DavError> {
        let mut r = self.req("PROPFIND", rel).set("Depth", &depth.to_string()).set("Content-Type", "application/xml");
        if let Some(e) = if_none_match {
            r = r.set("If-None-Match", e);
        }
        let resp = r.send_string(PROPFIND_BODY).map_err(map_err)?;
        if resp.status() == 304 {
            return Ok(Listing::NotModified);
        }
        // the listing's own tag is kept exactly as sent (quotes included) so it can go back in If-None-Match
        let etag = resp.header("ETag").unwrap_or("").to_string();
        let body = resp.into_string().map_err(|e| DavError::Network(e.to_string()))?;
        let resources = self.parse_multistatus(&body, rel)?;
        Ok(Listing::Fresh { etag, resources })
    }

    fn parse_multistatus(&self, body: &str, asked: &str) -> Result<Vec<Resource>, DavError> {
        let doc = roxmltree::Document::parse(body).map_err(|e| DavError::Parse(e.to_string()))?;
        let asked = asked.trim_matches('/');
        let mut out = Vec::new();
        for resp in doc.descendants().filter(|n| n.tag_name().name() == "response") {
            let text = |name: &str| resp.descendants().find(|n| n.tag_name().name() == name).and_then(|n| n.text()).map(|t| t.trim().to_string());
            let Some(href) = text("href") else { continue };
            let path = pct_decode(&path_of_href(&href));
            let rel = path.strip_prefix(&self.base_path).unwrap_or(&path).trim_matches('/').to_string();
            let is_dir = resp.descendants().any(|n| n.tag_name().name() == "collection");
            let size = text("getcontentlength").and_then(|s| s.parse().ok()).unwrap_or(0);
            let mtime = text("getlastmodified").and_then(|s| parse_http_date(&s)).unwrap_or(0);
            let etag = text("getetag").unwrap_or_default().trim_matches('"').to_string();
            let name = rel.rsplit('/').next().unwrap_or("").to_string();
            out.push(Resource { rel, name, is_dir, size, mtime, etag });
        }
        // a folder listing is its children; a single file's is that file
        let _ = asked;
        Ok(out)
    }

    /// GET from `offset` (a Range request when it is not 0). Returns the status, the entity tag and the total length.
    pub fn get(&self, rel: &str, offset: u64) -> Result<GetResponse, DavError> {
        let mut r = self.req("GET", rel);
        if offset > 0 {
            r = r.set("Range", &format!("bytes={offset}-"));
        }
        let resp = r.call().map_err(map_err)?;
        let status = resp.status();
        let etag = resp.header("ETag").unwrap_or("").trim_matches('"').to_string();
        let len: u64 = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
        let total = if status == 206 {
            resp.header("Content-Range").and_then(|c| c.rsplit('/').next()).and_then(|t| t.parse().ok()).unwrap_or(offset + len)
        } else {
            len
        };
        Ok(GetResponse { status, etag, total, reader: Box::new(resp.into_reader()) })
    }

    pub fn put(&self, rel: &str, data: &[u8], if_match: Option<&str>) -> Result<String, DavError> {
        let mut r = self.req("PUT", rel);
        if let Some(e) = if_match {
            r = r.set("If-Match", &format!("\"{e}\""));
        }
        let resp = r.send_bytes(data).map_err(map_err)?;
        Ok(resp.header("ETag").unwrap_or("").trim_matches('"').to_string())
    }

    pub fn delete(&self, rel: &str) -> Result<(), DavError> {
        self.req("DELETE", rel).call().map(|_| ()).map_err(map_err)
    }

    pub fn mkcol(&self, rel: &str) -> Result<(), DavError> {
        self.req("MKCOL", rel).call().map(|_| ()).map_err(map_err)
    }

    pub fn move_to(&self, from: &str, to: &str) -> Result<(), DavError> {
        self.req("MOVE", from).set("Destination", &self.url(to)).set("Overwrite", "F").call().map(|_| ()).map_err(map_err)
    }

    /// The account's quota (RFC 4331 quota-available-bytes and quota-used-bytes on the root).
    pub fn quota(&self) -> Result<Quota, DavError> {
        let resp = self.req("PROPFIND", "").set("Depth", "0").set("Content-Type", "application/xml").send_string(QUOTA_BODY).map_err(map_err)?;
        let body = resp.into_string().map_err(|e| DavError::Network(e.to_string()))?;
        let doc = roxmltree::Document::parse(&body).map_err(|e| DavError::Parse(e.to_string()))?;
        let num = |name: &str| doc.descendants().find(|n| n.tag_name().name() == name).and_then(|n| n.text()).and_then(|t| t.trim().parse::<u64>().ok());
        match (num("quota-used-bytes"), num("quota-available-bytes")) {
            (Some(used), Some(available)) => Ok(Quota { used, available }),
            _ => Err(DavError::Parse("the server reports no quota".into())),
        }
    }
}

fn path_of_href(href: &str) -> String {
    match href.find("://") {
        Some(i) => href[i + 3..].find('/').map(|j| href[i + 3 + j..].to_string()).unwrap_or_default(),
        None => href.to_string(),
    }
}

pub struct GetResponse {
    pub status: u16,
    pub etag: String,
    /// The whole file's length.
    pub total: u64,
    pub reader: Box<dyn Read + Send>,
}
