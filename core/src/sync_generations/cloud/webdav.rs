//! HTTPS WebDAV, restricted to a user-selected existing collection.
//! No implicit collection creation, DELETE, plaintext HTTP or redirect following.
use super::{agent, bounded_text, check_status, dropbox_path, random_name, read_sealed, CloudError};
use crate::sync_generations::{engine::Store, sealed::SealedBlob, Manifest};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use roxmltree::{Document, Node};
use url::Url;

pub struct WebDav {
    base: Url,
    // Intentionally no Debug/Serialize. Persistence belongs in the credential store.
    authorization: String,
}

impl WebDav {
    pub fn new(endpoint: &str, username: &str, password: &str) -> Result<Self, CloudError> {
        if endpoint.len() > 8192 || !bounded_text(username, 1024) || username.contains(':')
            || !bounded_text(password, 4096) {
            return Err(CloudError::Invalid);
        }
        let mut base = Url::parse(endpoint).map_err(|_| CloudError::Invalid)?;
        if base.scheme() != "https" || base.host_str().is_none() || !base.username().is_empty()
            || base.password().is_some() || base.query().is_some() || base.fragment().is_some() {
            return Err(CloudError::Invalid);
        }
        // Append only a separator; do not round-trip an already escaped path.
        if !base.path().ends_with('/') {
            let raw = format!("{}/", base.as_str());
            base = Url::parse(&raw).map_err(|_| CloudError::Invalid)?;
        }
        Ok(Self { base, authorization: format!("Basic {}", STANDARD.encode(format!("{username}:{password}"))) })
    }

    fn object_url(&self, id: &str) -> Result<Url, CloudError> {
        let path = dropbox_path(id)?;
        self.base.join(path.trim_start_matches('/')).map_err(|_| CloudError::Invalid)
    }

    pub fn list(&self) -> Result<Vec<String>, CloudError> {
        let request = ureq::http::Request::builder()
            .method("PROPFIND").uri(self.base.as_str())
            .header("Depth", "1").header("Authorization", self.authorization.as_str())
            .header("Content-Type", "application/xml; charset=utf-8")
            .body(br#"<d:propfind xmlns:d="DAV:"><d:prop><d:resourcetype/></d:prop></d:propfind>"#.as_slice())
            .map_err(|_| CloudError::Invalid)?;
        let mut response = agent().run(request).map_err(|_| CloudError::Network)?;
        if response.status().as_u16() != 207 {
            check_status(response.status().as_u16())?;
            return Err(CloudError::Remote);
        }
        let bytes = response.body_mut().with_config().limit(2 * 1024 * 1024)
            .read_to_vec().map_err(|_| CloudError::Payload)?;
        let xml = std::str::from_utf8(&bytes).map_err(|_| CloudError::Payload)?;
        parse_listing(&self.base, xml)
    }

    pub fn publish(&self, blob: &SealedBlob) -> Result<String, CloudError> {
        let name = random_name()?;
        let id = name.strip_suffix(".sync").ok_or(CloudError::Invalid)?;
        let url = self.object_url(id)?;
        let response = agent().put(url.as_str()).header("Authorization", self.authorization.as_str())
            .header("Content-Type", "application/octet-stream")
            .header("If-None-Match", "*")
            .send(blob.as_bytes()).map_err(|_| CloudError::Network)?;
        // Creation must return 201, not a success code indicating an update.
        if response.status().as_u16() != 201 {
            check_status(response.status().as_u16())?;
            return Err(CloudError::Remote);
        }
        Ok(id.to_owned())
    }

    pub fn read(&self, id: &str, key: &[u8; 32]) -> Result<Manifest, CloudError> {
        let url = self.object_url(id)?;
        let response = agent().get(url.as_str()).header("Authorization", self.authorization.as_str())
            .call().map_err(|_| CloudError::Network)?;
        read_sealed(response, key)
    }
}

fn dav(node: Node<'_, '_>, name: &str) -> bool {
    node.is_element() && node.tag_name().namespace() == Some("DAV:") && node.tag_name().name() == name
}

fn resource_collection(response: Node<'_, '_>) -> Result<bool, CloudError> {
    for propstat in response.children().filter(|n| dav(*n, "propstat")) {
        let status = propstat.children().find(|n| dav(*n, "status"))
            .and_then(|n| n.text()).and_then(|s| s.split_whitespace().nth(1));
        if status != Some("200") { continue; }
        if let Some(kind) = propstat.children().find(|n| dav(*n, "prop"))
            .and_then(|n| n.children().find(|p| dav(*p, "resourcetype"))) {
            return Ok(kind.children().any(|n| dav(n, "collection")));
        }
    }
    Err(CloudError::Payload)
}

fn parse_listing(base: &Url, xml: &str) -> Result<Vec<String>, CloudError> {
    // roxmltree's default parser rejects DTDs.
    let document = Document::parse(xml).map_err(|_| CloudError::Payload)?;
    let root = document.root_element();
    if !dav(root, "multistatus") { return Err(CloudError::Payload); }
    let mut ids = std::collections::BTreeSet::new();
    let mut root_seen = false;
    let mut count = 0usize;
    for response in root.children().filter(|n| dav(*n, "response")) {
        count += 1;
        if count > 20_000 { return Err(CloudError::Payload); }
        let href = response.children().find(|n| dav(*n, "href")).and_then(|n| n.text()).ok_or(CloudError::Payload)?;
        let url = base.join(href).map_err(|_| CloudError::Payload)?;
        if url.origin() != base.origin() || !url.username().is_empty() || url.password().is_some()
            || url.query().is_some() || url.fragment().is_some() {
            return Err(CloudError::Payload);
        }
        if url.path().trim_end_matches('/') == base.path().trim_end_matches('/') {
            if !resource_collection(response)? { return Err(CloudError::Payload); }
            root_seen = true;
            continue;
        }
        let tail = url.path().strip_prefix(base.path()).ok_or(CloudError::Payload)?;
        let Some(id) = tail.strip_suffix(".sync") else { continue; };
        if dropbox_path(id).is_err() { continue; }
        if resource_collection(response)? { return Err(CloudError::Payload); }
        // Reject ambiguous encodings: names generated by this app are canonical ASCII.
        if base.join(tail).map_err(|_| CloudError::Payload)? != url { return Err(CloudError::Payload); }
        ids.insert(id.to_owned());
        if ids.len() > 10_000 { return Err(CloudError::Payload); }
    }
    if !root_seen { return Err(CloudError::Payload); }
    Ok(ids.into_iter().collect())
}

impl Store for WebDav {
    type Error = CloudError;
    fn list(&self) -> Result<Vec<String>, CloudError> { WebDav::list(self) }
    fn read(&self, id: &str, key: &[u8; 32]) -> Result<Manifest, CloudError> { WebDav::read(self, id, key) }
    fn publish(&self, blob: &SealedBlob) -> Result<String, CloudError> { WebDav::publish(self, blob) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoint_validation() {
        assert!(WebDav::new("http://nas.local/sync", "user", "pw").is_err());
        assert!(WebDav::new("https://user@nas.local/sync", "user", "pw").is_err());
        let dav = WebDav::new("https://nas.local:5006/sync", "user", "pw").unwrap();
        assert!(dav.object_url("../private").is_err());
        assert_eq!(dav.base.as_str(), "https://nas.local:5006/sync/");
    }
    #[test]
    fn listing_checks_collection_and_origin() {
        let base = Url::parse("https://nas.local/sync/").unwrap();
        let id = "a".repeat(64);
        let xml = format!(r#"<d:multistatus xmlns:d="DAV:">
            <d:response><d:href>/sync/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
            <d:response><d:href>/sync/{id}.sync</d:href><d:propstat><d:prop><d:resourcetype/></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
            </d:multistatus>"#);
        assert_eq!(parse_listing(&base, &xml).unwrap(), vec![id]);
        assert!(parse_listing(&base, &xml.replace("/sync/", "https://evil.test/sync/")).is_err());
        assert!(parse_listing(&base, &xml.replace("200 OK", "403 Forbidden")).is_err());
    }
}
