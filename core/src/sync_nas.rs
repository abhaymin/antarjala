// Local NAS transports for zero-server E2E encrypted sync:
// - FTP / Explicit FTPS (RFC 959 + RFC 4217) — pure Rust, works on all 5 platforms
// - SSH / SFTP — desktop OpenSSH batch client with ephemeral 0700 SSH_ASKPASS on Unix
// - SMB — Windows UNC (`\\host\share`), Linux/macOS mount discovery or `smbclient -A`
// - NFS — cross-platform mount discovery with actionable mount hint when unmounted
//
// Strict validation rejects flag injection, path traversal, shell metacharacters, and unsafe
// peer filenames. Passwords are never placed on process command lines or inside settings.json.

use crate::crypto;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Debug, Default)]
pub struct NasConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub share: String,
    pub path: String,
    pub ssh_key: String,
    pub ftp_tls: bool,
    pub ca_pem: String,
}

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn create(prefix: &str) -> Result<Self, String> {
        let hex: String = crypto::random_bytes(8).iter().map(|b| format!("{b:02x}")).collect();
        let dir = std::env::temp_dir().join(format!("antarjala-{prefix}-{hex}"));
        std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create temp dir: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        Ok(Self(dir))
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn validate_host(host: &str) -> Result<String, String> {
    let h = host.trim();
    if h.is_empty() || h.len() > 255 {
        return Err("Enter a valid NAS hostname or IP address.".into());
    }
    if h.starts_with('-') {
        return Err("Invalid NAS hostname (cannot start with '-').".into());
    }
    let bad = |c: char| {
        c.is_control()
            || c.is_whitespace()
            || matches!(c, '/' | '\\' | ';' | '&' | '|' | '`' | '$' | '\'' | '"' | '<' | '>' | '@' | '#')
    };
    if h.chars().any(bad) {
        return Err("NAS hostname contains invalid characters.".into());
    }
    Ok(h.to_string())
}

pub fn validate_user(user: &str) -> Result<String, String> {
    let u = user.trim();
    if u.starts_with('-') {
        return Err("Invalid username (cannot start with '-').".into());
    }
    let bad = |c: char| c.is_control() || matches!(c, ';' | '&' | '|' | '`' | '$' | '\'' | '"');
    if u.chars().any(bad) {
        return Err("Username contains invalid characters.".into());
    }
    Ok(u.to_string())
}

pub fn validate_remote_path(path: &str) -> Result<String, String> {
    let p = path.trim();
    if p.contains("..") {
        return Err("Remote path cannot contain '..'.".into());
    }
    let bad = |c: char| c.is_control() || matches!(c, ';' | '&' | '|' | '`' | '$' | '\'' | '"');
    if p.chars().any(bad) {
        return Err("Remote path contains invalid characters.".into());
    }
    Ok(p.to_string())
}

pub fn validate_share(share: &str) -> Result<String, String> {
    let s = share.trim();
    if s.is_empty() {
        return Err("Enter an SMB share name or NFS export path.".into());
    }
    if s.starts_with('-') || s.contains("..") {
        return Err("Invalid share or export name.".into());
    }
    let bad = |c: char| c.is_control() || matches!(c, ';' | '&' | '|' | '`' | '$' | '\'' | '"');
    if s.chars().any(bad) {
        return Err("Share or export contains invalid characters.".into());
    }
    Ok(s.to_string())
}

pub fn validate_enc_filename(name: &str) -> bool {
    name.ends_with(".enc")
        && name.len() > 4
        && !name.contains("..")
        && !name.contains('/')
        && !name.contains('\\')
        && name[..name.len() - 4]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Syncs encrypted `<device_id>.enc` blobs against a local directory (shared by Folder, iCloud+, SMB/NFS mounts).
pub fn sync_local_dir(dir: &Path, device_id: &str, payload: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let my_name = format!("{device_id}.enc");
    if !validate_enc_filename(&my_name) {
        return Err("Invalid device ID for sync".into());
    }
    let dev_dir = dir.join("antarjala-sync").join("devices");
    std::fs::create_dir_all(&dev_dir).map_err(|e| format!("Cannot create sync folder: {e}"))?;
    let path = dev_dir.join(&my_name);
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, payload).map_err(|e| format!("Write sync file failed: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Commit sync file failed: {e}"))?;

    let mut peers = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dev_dir) {
        for ent in entries.flatten() {
            let p = ent.path();
            let fname = p.file_name().and_then(|x| x.to_str()).unwrap_or("");
            if fname == my_name || !validate_enc_filename(fname) {
                continue;
            }
            if let Ok(bytes) = std::fs::read(&p) {
                peers.push(bytes);
            }
        }
    }
    Ok(peers)
}

// ---------------------------------------------------------------------------
// Pure-Rust FTP / Explicit FTPS (RFC 959 + RFC 4217)
// ---------------------------------------------------------------------------

enum FtpStream {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl Read for FtpStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            FtpStream::Plain(s) => s.read(buf),
            FtpStream::Tls(s) => s.read(buf),
        }
    }
}

impl Write for FtpStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            FtpStream::Plain(s) => s.write(buf),
            FtpStream::Tls(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            FtpStream::Plain(s) => s.flush(),
            FtpStream::Tls(s) => s.flush(),
        }
    }
}

fn build_tls_config(ca_pem_path: &str) -> Result<Arc<rustls::ClientConfig>, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut roots = rustls::RootCertStore::empty();
    let ca_trim = ca_pem_path.trim();
    if !ca_trim.is_empty() {
        let data = std::fs::read(ca_trim).map_err(|e| format!("Failed to read CA cert: {e}"))?;
        let mut reader = std::io::Cursor::new(&data);
        let certs = rustls_pemfile::certs(&mut reader)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Invalid CA PEM: {e}"))?;
        if certs.is_empty() {
            return Err("CA PEM file contained no certificates".into());
        }
        for c in certs {
            roots.add(c).map_err(|e| format!("Invalid CA certificate: {e}"))?;
        }
    } else {
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    }
    let cfg = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(cfg))
}

struct FtpClient {
    reader: BufReader<FtpStream>,
    host: String,
    tls_cfg: Option<Arc<rustls::ClientConfig>>,
}

impl FtpClient {
    fn connect_tls_safe(host: &str, port: u16, use_tls: bool, ca_pem: &str) -> Result<Self, String> {
        let addr = format!("{host}:{port}")
            .to_socket_addrs()
            .map_err(|e| format!("Cannot resolve FTP host {host}:{port}: {e}"))?
            .next()
            .ok_or_else(|| format!("No address found for {host}:{port}"))?;
        let mut tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(12))
            .map_err(|e| format!("FTP connect failed: {e}"))?;
        let _ = tcp.set_read_timeout(Some(Duration::from_secs(20)));
        let _ = tcp.set_write_timeout(Some(Duration::from_secs(20)));

        let stream = if use_tls {
            // Read greeting & send AUTH TLS on plain socket before wrapping in BufReader.
            let mut br = BufReader::new(tcp);
            let (code, msg) = read_ftp_reply(&mut br)?;
            if !(200..=299).contains(&code) {
                return Err(format!("FTP greeting rejected ({code}): {msg}"));
            }
            br.get_mut().write_all(b"AUTH TLS\r\n").map_err(|e| format!("FTP send: {e}"))?;
            br.get_mut().flush().map_err(|e| format!("FTP flush: {e}"))?;
            let (acode, amsg) = read_ftp_reply(&mut br)?;
            if !(200..=299).contains(&acode) {
                return Err(format!(
                    "FTP server rejected AUTH TLS ({acode}: {amsg}). Turn off 'Require FTPS (TLS)' only on a trusted LAN."
                ));
            }
            let raw_tcp = br.into_inner();
            let tls_cfg = build_tls_config(ca_pem)?;
            let server_name = rustls_pki_types::ServerName::try_from(host.to_string())
                .map_err(|_| format!("Invalid TLS server name: {host}"))?;
            let mut conn = rustls::ClientConnection::new(tls_cfg.clone(), server_name)
                .map_err(|e| format!("FTPS handshake init failed: {e}"))?;
            let mut raw = raw_tcp;
            while conn.is_handshaking() {
                conn.complete_io(&mut raw)
                    .map_err(|e| format!("FTPS TLS handshake failed: {e}"))?;
            }
            let tls = rustls::StreamOwned::new(conn, raw);
            let mut client = FtpClient {
                reader: BufReader::new(FtpStream::Tls(Box::new(tls))),
                host: host.to_string(),
                tls_cfg: Some(tls_cfg),
            };
            let _ = client.cmd("PBSZ 0")?;
            let (pcode, pmsg) = client.cmd("PROT P")?;
            if !(200..=299).contains(&pcode) {
                return Err(format!("FTPS PROT P rejected ({pcode}): {pmsg}"));
            }
            return Ok(client);
        } else {
            FtpStream::Plain({
                let _ = &mut tcp;
                tcp
            })
        };

        let mut client = FtpClient {
            reader: BufReader::new(stream),
            host: host.to_string(),
            tls_cfg: None,
        };
        let (code, msg) = client.read_reply()?;
        if !(200..=299).contains(&code) {
            return Err(format!("FTP greeting rejected ({code}): {msg}"));
        }
        Ok(client)
    }

    fn read_reply(&mut self) -> Result<(u16, String), String> {
        read_ftp_reply(&mut self.reader)
    }

    fn cmd(&mut self, line: &str) -> Result<(u16, String), String> {
        let out = format!("{line}\r\n");
        self.reader.get_mut().write_all(out.as_bytes()).map_err(|e| format!("FTP send failed: {e}"))?;
        self.reader.get_mut().flush().map_err(|e| format!("FTP flush failed: {e}"))?;
        self.read_reply()
    }

    fn ensure_dir(&mut self, seg: &str) -> Result<(), String> {
        let (code, _) = self.cmd(&format!("CWD {seg}"))?;
        if (200..=299).contains(&code) {
            return Ok(());
        }
        let _ = self.cmd(&format!("MKD {seg}"));
        let (c2, m2) = self.cmd(&format!("CWD {seg}"))?;
        if !(200..=299).contains(&c2) {
            return Err(format!("FTP cannot enter directory '{seg}' ({c2}: {m2})"));
        }
        Ok(())
    }

    fn open_data(&mut self) -> Result<FtpStream, String> {
        let (code, msg) = self.cmd("EPSV")?;
        let data_port = if (200..=299).contains(&code) {
            parse_epsv_port(&msg).ok_or_else(|| format!("Invalid EPSV reply: {msg}"))?
        } else {
            let (pcode, pmsg) = self.cmd("PASV")?;
            if !(200..=299).contains(&pcode) {
                return Err(format!("FTP PASV failed ({pcode}): {pmsg}"));
            }
            parse_pasv_port(&pmsg).ok_or_else(|| format!("Invalid PASV reply: {pmsg}"))?
        };
        let addr = format!("{}:{data_port}", self.host)
            .to_socket_addrs()
            .map_err(|e| format!("FTP data resolve failed: {e}"))?
            .next()
            .ok_or("No FTP data address")?;
        let mut tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(12))
            .map_err(|e| format!("FTP data connect failed: {e}"))?;
        let _ = tcp.set_read_timeout(Some(Duration::from_secs(20)));
        let _ = tcp.set_write_timeout(Some(Duration::from_secs(20)));
        if let Some(cfg) = &self.tls_cfg {
            let sn = rustls_pki_types::ServerName::try_from(self.host.clone())
                .map_err(|_| "Invalid FTPS server name".to_string())?;
            let mut conn = rustls::ClientConnection::new(cfg.clone(), sn)
                .map_err(|e| format!("FTPS data TLS init failed: {e}"))?;
            while conn.is_handshaking() {
                conn.complete_io(&mut tcp)
                    .map_err(|e| format!("FTPS data TLS handshake failed: {e}"))?;
            }
            Ok(FtpStream::Tls(Box::new(rustls::StreamOwned::new(conn, tcp))))
        } else {
            Ok(FtpStream::Plain(tcp))
        }
    }

    fn store(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        let mut ds = self.open_data()?;
        let (code, msg) = self.cmd(&format!("STOR {name}"))?;
        if !(100..=199).contains(&code) && !(200..=299).contains(&code) {
            return Err(format!("FTP STOR rejected ({code}): {msg}"));
        }
        ds.write_all(data).map_err(|e| format!("FTP upload write failed: {e}"))?;
        ds.flush().ok();
        drop(ds);
        let (end_code, end_msg) = self.read_reply()?;
        if !(200..=299).contains(&end_code) {
            return Err(format!("FTP upload incomplete ({end_code}): {end_msg}"));
        }
        Ok(())
    }

    fn nlst(&mut self) -> Result<Vec<String>, String> {
        let mut ds = self.open_data()?;
        let (code, msg) = self.cmd("NLST")?;
        if code == 550 || code == 450 {
            return Ok(vec![]);
        }
        if !(100..=199).contains(&code) && !(200..=299).contains(&code) {
            return Err(format!("FTP NLST rejected ({code}): {msg}"));
        }
        let mut listing = String::new();
        ds.read_to_string(&mut listing).ok();
        drop(ds);
        let _ = self.read_reply();
        Ok(listing
            .lines()
            .map(|l| l.trim().rsplit('/').next().unwrap_or("").to_string())
            .filter(|n| !n.is_empty())
            .collect())
    }

    fn retr(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let mut ds = self.open_data()?;
        let (code, msg) = self.cmd(&format!("RETR {name}"))?;
        if !(100..=199).contains(&code) && !(200..=299).contains(&code) {
            return Err(format!("FTP RETR rejected ({code}): {msg}"));
        }
        let mut buf = Vec::new();
        ds.read_to_end(&mut buf).map_err(|e| format!("FTP download failed: {e}"))?;
        drop(ds);
        let _ = self.read_reply();
        Ok(buf)
    }
}

fn read_ftp_reply<R: BufRead>(reader: &mut R) -> Result<(u16, String), String> {
    let mut first = String::new();
    let n = reader.read_line(&mut first).map_err(|e| format!("FTP read failed: {e}"))?;
    if n == 0 {
        return Err("FTP connection closed unexpectedly".into());
    }
    let trimmed = first.trim_end_matches(['\r', '\n']);
    if trimmed.len() < 3 {
        return Err(format!("Invalid FTP reply: {trimmed}"));
    }
    let code: u16 = trimmed[..3].parse().map_err(|_| format!("Invalid FTP reply code: {trimmed}"))?;
    let mut msg = trimmed.get(4..).unwrap_or("").to_string();
    if trimmed.as_bytes().get(3) == Some(&b'-') {
        let end_prefix = format!("{code} ");
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            let lt = line.trim_end_matches(['\r', '\n']);
            if lt.starts_with(&end_prefix) {
                msg = lt.get(4..).unwrap_or("").to_string();
                break;
            }
        }
    }
    Ok((code, msg))
}

fn parse_epsv_port(msg: &str) -> Option<u16> {
    let start = msg.find("|||")? + 3;
    let rest = &msg[start..];
    let end = rest.find('|')?;
    rest[..end].parse().ok()
}

fn parse_pasv_port(msg: &str) -> Option<u16> {
    let start = msg.find('(')? + 1;
    let end = msg[start..].find(')')? + start;
    let nums: Vec<u16> = msg[start..end].split(',').filter_map(|s| s.trim().parse().ok()).collect();
    if nums.len() != 6 {
        return None;
    }
    Some(nums[4] * 256 + nums[5])
}

pub fn sync_ftp(cfg: &NasConfig, device_id: &str, payload: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let host = validate_host(&cfg.host)?;
    let user = if cfg.user.trim().is_empty() { "anonymous".to_string() } else { validate_user(&cfg.user)? };
    let path = validate_remote_path(&cfg.path)?;
    let port = if cfg.port == 0 { 21 } else { cfg.port };
    let my_name = format!("{device_id}.enc");
    if !validate_enc_filename(&my_name) {
        return Err("Invalid device ID for sync".into());
    }

    let mut ftp = FtpClient::connect_tls_safe(&host, port, cfg.ftp_tls, &cfg.ca_pem)?;
    let (uc, um) = ftp.cmd(&format!("USER {user}"))?;
    if uc == 331 {
        let pass = if cfg.password.is_empty() { "antarjala@local" } else { cfg.password.as_str() };
        let (pc, pm) = ftp.cmd(&format!("PASS {pass}"))?;
        if !(200..=299).contains(&pc) {
            return Err(format!("FTP login failed ({pc}): {pm}"));
        }
    } else if !(200..=299).contains(&uc) {
        return Err(format!("FTP USER rejected ({uc}): {um}"));
    }

    let _ = ftp.cmd("TYPE I");
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        ftp.ensure_dir(seg)?;
    }
    ftp.ensure_dir("antarjala-sync")?;
    ftp.ensure_dir("devices")?;

    let tmp_name = format!("{device_id}.tmp");
    if ftp.store(&tmp_name, payload).is_ok() {
        let _ = ftp.cmd(&format!("RNFR {tmp_name}"));
        let (rc, _) = ftp.cmd(&format!("RNTO {my_name}"))?;
        if !(200..=299).contains(&rc) {
            let _ = ftp.cmd(&format!("DELE {tmp_name}"));
            ftp.store(&my_name, payload)?;
        }
    } else {
        ftp.store(&my_name, payload)?;
    }

    let mut peers = Vec::new();
    for fname in ftp.nlst()? {
        if fname == my_name || !validate_enc_filename(&fname) {
            continue;
        }
        if let Ok(bytes) = ftp.retr(&fname) {
            peers.push(bytes);
        }
    }
    let _ = ftp.cmd("QUIT");
    Ok(peers)
}

// ---------------------------------------------------------------------------
// SSH / SFTP (desktop OpenSSH batch client)
// ---------------------------------------------------------------------------

pub fn sync_sftp(cfg: &NasConfig, device_id: &str, payload: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (cfg, device_id, payload);
        return Err("SSH/SFTP requires desktop OpenSSH. On mobile, use FTPS, WebDAV, or Cloud sync (Google Drive, OneDrive, iCloud+, Dropbox).".into());
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use std::process::{Command, Stdio};
        let host = validate_host(&cfg.host)?;
        let user = validate_user(&cfg.user)?;
        let path = validate_remote_path(&cfg.path)?;
        let port = if cfg.port == 0 { 22 } else { cfg.port };
        let my_name = format!("{device_id}.enc");
        if !validate_enc_filename(&my_name) {
            return Err("Invalid device ID for sync".into());
        }

        let tmp = TempDirGuard::create("sftp")?;
        let local_my = tmp.path().join(&my_name);
        std::fs::write(&local_my, payload).map_err(|e| format!("Write temp SFTP file: {e}"))?;

        let remote_root = if path.trim_matches('/').is_empty() {
            "antarjala-sync/devices".to_string()
        } else {
            format!("{}/antarjala-sync/devices", path.trim_end_matches('/'))
        };

        let mut base_args = vec![
            "-o".to_string(),
            "StrictHostKeyChecking=accept-new".to_string(),
            "-o".to_string(),
            "ConnectTimeout=12".to_string(),
            "-P".to_string(),
            port.to_string(),
        ];
        if !cfg.ssh_key.trim().is_empty() {
            base_args.push("-i".into());
            base_args.push(cfg.ssh_key.trim().to_string());
        }
        let target = if user.is_empty() { host.clone() } else { format!("{user}@{host}") };

        let apply_auth = |cmd: &mut Command, pass: &str, tmp_dir: &Path| -> Result<(), String> {
            #[cfg(unix)]
            if !pass.is_empty() {
                use std::os::unix::fs::PermissionsExt;
                let ask = tmp_dir.join("askpass.sh");
                let escaped = pass.replace('\'', "'\"'\"'");
                let script = format!("#!/bin/sh\nprintf '%s\\n' '{escaped}'\n");
                std::fs::write(&ask, script).map_err(|e| format!("Write askpass: {e}"))?;
                let _ = std::fs::set_permissions(&ask, std::fs::Permissions::from_mode(0o700));
                cmd.env("SSH_ASKPASS", &ask)
                    .env("SSH_ASKPASS_REQUIRE", "force")
                    .env("DISPLAY", "antarjala:0");
                return Ok(());
            }
            let _ = (pass, tmp_dir);
            cmd.arg("-o").arg("BatchMode=yes");
            Ok(())
        };

        // Step 1: Ensure remote dirs, upload our snapshot, and list directory.
        let mut batch1 = String::new();
        for seg_path in remote_dir_steps(&remote_root) {
            batch1.push_str(&format!("-mkdir \"{seg_path}\"\n"));
        }
        batch1.push_str(&format!("cd \"{remote_root}\"\n"));
        batch1.push_str(&format!("put \"{}\" \"{my_name}\"\n", local_my.display()));
        batch1.push_str("ls -1\n");
        let b1_path = tmp.path().join("batch1.sftp");
        std::fs::write(&b1_path, &batch1).map_err(|e| format!("Write SFTP batch: {e}"))?;

        let mut c1 = Command::new("sftp");
        c1.args(&base_args).arg("-b").arg(&b1_path).arg(&target).stdin(Stdio::null());
        apply_auth(&mut c1, &cfg.password, tmp.path())?;
        let out1 = c1
            .output()
            .map_err(|e| format!("Could not run sftp (is OpenSSH installed?): {e}"))?;
        if !out1.status.success() {
            let err = String::from_utf8_lossy(&out1.stderr);
            return Err(format!("SFTP sync failed: {}", err.trim()));
        }

        let stdout = String::from_utf8_lossy(&out1.stdout);
        let peer_files: Vec<String> = stdout
            .lines()
            .filter_map(|l| l.trim().rsplit('/').next())
            .filter(|n| *n != my_name && validate_enc_filename(n))
            .map(str::to_string)
            .collect();
        if peer_files.is_empty() {
            return Ok(vec![]);
        }

        // Step 2: Download peer snapshots into temp dir.
        let mut batch2 = format!("cd \"{remote_root}\"\n");
        for f in &peer_files {
            batch2.push_str(&format!("get \"{f}\" \"{}\"\n", tmp.path().join(f).display()));
        }
        let b2_path = tmp.path().join("batch2.sftp");
        std::fs::write(&b2_path, &batch2).map_err(|e| format!("Write SFTP download batch: {e}"))?;

        let mut c2 = Command::new("sftp");
        c2.args(&base_args).arg("-b").arg(&b2_path).arg(&target).stdin(Stdio::null());
        apply_auth(&mut c2, &cfg.password, tmp.path())?;
        let _ = c2.output();

        let mut peers = Vec::new();
        for f in peer_files {
            if let Ok(bytes) = std::fs::read(tmp.path().join(&f)) {
                peers.push(bytes);
            }
        }
        Ok(peers)
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn remote_dir_steps(remote_root: &str) -> Vec<String> {
    let leading = remote_root.starts_with('/');
    let mut cur = String::new();
    let mut out = Vec::new();
    for seg in remote_root.split('/').filter(|s| !s.is_empty()) {
        if cur.is_empty() {
            if leading {
                cur = format!("/{seg}");
            } else {
                cur = seg.to_string();
            }
        } else {
            cur.push('/');
            cur.push_str(seg);
        }
        out.push(cur.clone());
    }
    out
}

// ---------------------------------------------------------------------------
// SMB (Windows UNC, Linux/macOS mount discovery or smbclient -A)
// ---------------------------------------------------------------------------

pub fn sync_smb(cfg: &NasConfig, device_id: &str, payload: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let host = validate_host(&cfg.host)?;
    let share = validate_share(&cfg.share)?;
    let sub = validate_remote_path(&cfg.path)?;

    // Explicit existing local mount path always wins.
    if !sub.is_empty() && Path::new(&sub).is_dir() {
        return sync_local_dir(Path::new(&sub), device_id, payload);
    }

    #[cfg(target_os = "windows")]
    {
        use std::process::{Command, Stdio};
        let unc = format!(r"\\{host}\{share}");
        let target = if sub.trim_matches(['/', '\\']).is_empty() {
            PathBuf::from(&unc)
        } else {
            PathBuf::from(&unc).join(sub.trim_matches(['/', '\\']).replace('/', r"\"))
        };
        if !target.is_dir() && !cfg.user.is_empty() {
            let mut cmd = Command::new("net");
            cmd.args(["use", &unc, &format!("/user:{}", validate_user(&cfg.user)?)])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if let Ok(mut child) = cmd.spawn() {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(cfg.password.as_bytes());
                    let _ = stdin.write_all(b"\r\n");
                }
                let _ = child.wait();
            }
        }
        return sync_local_dir(&target, device_id, payload);
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Some(mounted) = discover_smb_mount(&host, &share) {
            let dir = if sub.trim_matches('/').is_empty() {
                mounted
            } else {
                mounted.join(sub.trim_matches('/'))
            };
            return sync_local_dir(&dir, device_id, payload);
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            return Err("SMB requires a mounted share on mobile. Use WebDAV, FTPS, or Cloud sync instead.".into());
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            use std::process::Command;
            let user = validate_user(&cfg.user)?;
            let my_name = format!("{device_id}.enc");
            if !validate_enc_filename(&my_name) {
                return Err("Invalid device ID for sync".into());
            }
            let tmp = TempDirGuard::create("smb")?;
            let auth_file = tmp.path().join("smb.auth");
            let auth_body = format!("username = {user}\npassword = {}\n", cfg.password);
            std::fs::write(&auth_file, auth_body).map_err(|e| format!("Write SMB auth file: {e}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&auth_file, std::fs::Permissions::from_mode(0o600));
            }
            let local_my = tmp.path().join(&my_name);
            std::fs::write(&local_my, payload).map_err(|e| format!("Write temp SMB file: {e}"))?;
            let unc = format!("//{host}/{share}");
            let remote_dir = if sub.trim_matches('/').is_empty() {
                "antarjala-sync/devices".to_string()
            } else {
                format!("{}/antarjala-sync/devices", sub.trim_matches('/'))
            };
            let mut mkdir_cmds = String::new();
            for step in remote_dir_steps(&remote_dir) {
                mkdir_cmds.push_str(&format!("mkdir \"{step}\"; "));
            }
            let cmd_str = format!(
                "{mkdir_cmds}cd \"{remote_dir}\"; put \"{}\" \"{my_name}\"; ls",
                local_my.display()
            );
            let out = Command::new("smbclient")
                .arg(&unc)
                .arg("-A")
                .arg(&auth_file)
                .arg("-c")
                .arg(&cmd_str)
                .output()
                .map_err(|e| {
                    format!("SMB share //{host}/{share} is not mounted and smbclient is unavailable ({e}). Mount it first or install smbclient.")
                })?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr);
                return Err(format!("SMB sync failed: {}", err.trim()));
            }
            let listing = String::from_utf8_lossy(&out.stdout);
            let peer_files: Vec<String> = listing
                .lines()
                .filter_map(|l| l.split_whitespace().next())
                .filter(|n| *n != my_name && validate_enc_filename(n))
                .map(str::to_string)
                .collect();
            let mut peers = Vec::new();
            if !peer_files.is_empty() {
                let mut dl_cmd = format!("lcd \"{}\"; cd \"{remote_dir}\"; ", tmp.path().display());
                for f in &peer_files {
                    dl_cmd.push_str(&format!("get \"{f}\"; "));
                }
                let _ = Command::new("smbclient")
                    .arg(&unc)
                    .arg("-A")
                    .arg(&auth_file)
                    .arg("-c")
                    .arg(&dl_cmd)
                    .output();
                for f in peer_files {
                    if let Ok(bytes) = std::fs::read(tmp.path().join(&f)) {
                        peers.push(bytes);
                    }
                }
            }
            Ok(peers)
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn discover_smb_mount(host: &str, share: &str) -> Option<PathBuf> {
    let h_lc = host.to_ascii_lowercase();
    let s_lc = share.to_ascii_lowercase();
    #[cfg(target_os = "macos")]
    {
        let p = PathBuf::from("/Volumes").join(share);
        if p.is_dir() {
            return Some(p);
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(uid) = std::env::var("UID").or_else(|_| std::process::Command::new("id").arg("-u").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())) {
            let gvfs = PathBuf::from(format!("/run/user/{uid}/gvfs"));
            if let Ok(entries) = std::fs::read_dir(gvfs) {
                for ent in entries.flatten() {
                    let name = ent.file_name().to_string_lossy().to_ascii_lowercase();
                    if name.contains(&format!("server={h_lc}")) && name.contains(&format!("share={s_lc}")) {
                        return Some(ent.path());
                    }
                }
            }
        }
        if let Ok(mounts) = std::fs::read_to_string("/proc/mounts") {
            let want = format!("//{h_lc}/{s_lc}");
            for line in mounts.lines() {
                let mut cols = line.split_whitespace();
                let (Some(src), Some(mp), Some(fs)) = (cols.next(), cols.next(), cols.next()) else { continue };
                if fs == "cifs" && src.to_ascii_lowercase().trim_end_matches('/') == want {
                    return Some(PathBuf::from(unescape_mount_path(mp)));
                }
            }
        }
    }
    let _ = (h_lc, s_lc);
    None
}

// ---------------------------------------------------------------------------
// NFS (mount discovery + atomic local file sync)
// ---------------------------------------------------------------------------

pub fn unescape_mount_path(s: &str) -> String {
    s.replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

/// Parses Linux `/proc/mounts` lines to find an existing NFS/NFS4 mount matching `host:export`.
pub fn find_nfs_mount_in_proc(mounts: &str, host: &str, export: &str) -> Option<PathBuf> {
    let h_lc = host.trim().to_ascii_lowercase();
    let e_norm = export.trim().trim_end_matches('/').to_ascii_lowercase();
    for line in mounts.lines() {
        let mut cols = line.split_whitespace();
        let (Some(src), Some(mp), Some(fs)) = (cols.next(), cols.next(), cols.next()) else { continue };
        if !matches!(fs, "nfs" | "nfs4") {
            continue;
        }
        let Some((sh, se)) = src.split_once(':') else { continue };
        let sh_lc = sh.trim().to_ascii_lowercase();
        let se_norm = se.trim().trim_end_matches('/').to_ascii_lowercase();
        if sh_lc == h_lc && (e_norm.is_empty() || se_norm == e_norm) {
            return Some(PathBuf::from(unescape_mount_path(mp)));
        }
    }
    None
}

pub fn sync_nfs(cfg: &NasConfig, device_id: &str, payload: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let sub = validate_remote_path(&cfg.path)?;
    if !sub.is_empty() && Path::new(&sub).is_dir() {
        return sync_local_dir(Path::new(&sub), device_id, payload);
    }
    let host = validate_host(&cfg.host)?;
    let export = validate_share(&cfg.share)?;

    #[cfg(target_os = "linux")]
    {
        if let Ok(mounts) = std::fs::read_to_string("/proc/mounts") {
            if let Some(mp) = find_nfs_mount_in_proc(&mounts, &host, &export) {
                return sync_local_dir(&mp, device_id, payload);
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("mount").args(["-t", "nfs"]).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            let want = format!("{}:{}", host.to_ascii_lowercase(), export.trim_end_matches('/').to_ascii_lowercase());
            for line in text.lines() {
                if let Some((src, rest)) = line.split_once(" on ") {
                    if src.trim().trim_end_matches('/').to_ascii_lowercase() == want {
                        if let Some((mp, _)) = rest.split_once(" (") {
                            return sync_local_dir(Path::new(mp.trim()), device_id, payload);
                        }
                    }
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        let unc = format!(r"\\{host}\{}", export.trim_start_matches('/').replace('/', r"\"));
        if Path::new(&unc).is_dir() {
            return sync_local_dir(Path::new(&unc), device_id, payload);
        }
    }
    Err(format!(
        "NFS share {host}:{export} is not mounted. Mount it first (e.g. `sudo mount -t nfs {host}:{export} /mnt/nas`) or enter the local mount path."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::net::TcpListener;
    use std::sync::Mutex;

    #[test]
    fn nas_input_validation_blocks_injection() {
        assert!(validate_host("-oProxyCommand=id").is_err());
        assert!(validate_host("nas.local;rm -rf /").is_err());
        assert!(validate_host("nas.local").is_ok());
        assert!(validate_host("192.168.1.20").is_ok());

        assert!(validate_user("-u").is_err());
        assert!(validate_user("alice`id`").is_err());
        assert!(validate_user("alice").is_ok());

        assert!(validate_remote_path("../etc/passwd").is_err());
        assert!(validate_remote_path("/sync;id").is_err());
        assert!(validate_remote_path("/volume1/sync").is_ok());

        assert!(validate_share("-share").is_err());
        assert!(validate_share("../root").is_err());
        assert!(validate_share("backups").is_ok());

        assert!(!validate_enc_filename("../x.enc"));
        assert!(!validate_enc_filename("a/b.enc"));
        assert!(!validate_enc_filename("notes.txt"));
        assert!(validate_enc_filename("dev_01-ab.enc"));
    }

    #[test]
    fn nfs_proc_mounts_parser_handles_trailing_slash_and_spaces() {
        let mounts = "\
tmpfs /run tmpfs rw 0 0\n\
nas.local:/volume1/browser/ /mnt/my\\040nas nfs4 rw,relatime 0 0\n\
other:/data /mnt/other nfs rw 0 0\n";
        let got = find_nfs_mount_in_proc(mounts, "nas.local", "/volume1/browser").unwrap();
        assert_eq!(got, PathBuf::from("/mnt/my nas"));
        assert!(find_nfs_mount_in_proc(mounts, "missing.local", "/data").is_none());
    }

    #[test]
    fn ftp_loopback_roundtrip() {
        let files: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::new(Mutex::new(HashMap::new()));
        files.lock().unwrap().insert("peer1.enc".into(), b"PEER_FTP_CIPHER".to_vec());
        let files_bg = files.clone();

        let ctrl = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = ctrl.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut s, _) = ctrl.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let _ = s.write_all(b"220 Mock FTP ready\r\n");
            let mut pending_data: Option<TcpListener> = None;
            let mut rename_from: Option<String> = None;
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                let t = line.trim();
                let (cmd, arg) = t.split_once(' ').unwrap_or((t, ""));
                match cmd.to_ascii_uppercase().as_str() {
                    "USER" => { let _ = s.write_all(b"331 Password required\r\n"); }
                    "PASS" => { let _ = s.write_all(b"230 Logged in\r\n"); }
                    "TYPE" => { let _ = s.write_all(b"200 Binary mode\r\n"); }
                    "CWD" | "MKD" => { let _ = s.write_all(b"250 OK\r\n"); }
                    "EPSV" => {
                        let dl = TcpListener::bind("127.0.0.1:0").unwrap();
                        let dp = dl.local_addr().unwrap().port();
                        pending_data = Some(dl);
                        let _ = s.write_all(format!("229 Entering Extended Passive Mode (|||{dp}|)\r\n").as_bytes());
                    }
                    "STOR" => {
                        let _ = s.write_all(b"150 Opening data\r\n");
                        if let Some(dl) = pending_data.take() {
                            let (mut ds, _) = dl.accept().unwrap();
                            let mut buf = Vec::new();
                            let _ = ds.read_to_end(&mut buf);
                            files_bg.lock().unwrap().insert(arg.to_string(), buf);
                        }
                        let _ = s.write_all(b"226 Transfer complete\r\n");
                    }
                    "RNFR" => {
                        rename_from = Some(arg.to_string());
                        let _ = s.write_all(b"350 Ready\r\n");
                    }
                    "RNTO" => {
                        if let Some(from) = rename_from.take() {
                            let mut m = files_bg.lock().unwrap();
                            if let Some(v) = m.remove(&from) {
                                m.insert(arg.to_string(), v);
                            }
                        }
                        let _ = s.write_all(b"250 Renamed\r\n");
                    }
                    "NLST" => {
                        let _ = s.write_all(b"150 Listing\r\n");
                        if let Some(dl) = pending_data.take() {
                            let (mut ds, _) = dl.accept().unwrap();
                            for k in files_bg.lock().unwrap().keys() {
                                let _ = ds.write_all(format!("{k}\r\n").as_bytes());
                            }
                        }
                        let _ = s.write_all(b"226 List complete\r\n");
                    }
                    "RETR" => {
                        let _ = s.write_all(b"150 Sending file\r\n");
                        if let Some(dl) = pending_data.take() {
                            let (mut ds, _) = dl.accept().unwrap();
                            if let Some(v) = files_bg.lock().unwrap().get(arg) {
                                let _ = ds.write_all(v);
                            }
                        }
                        let _ = s.write_all(b"226 Transfer complete\r\n");
                    }
                    "QUIT" => {
                        let _ = s.write_all(b"221 Bye\r\n");
                        break;
                    }
                    _ => { let _ = s.write_all(b"500 Unknown\r\n"); }
                }
            }
        });

        let cfg = NasConfig {
            host: "127.0.0.1".into(),
            port,
            user: "tester".into(),
            password: "secret".into(),
            ftp_tls: false,
            ..Default::default()
        };
        let peers = sync_ftp(&cfg, "dev_a", b"MY_FTP_CIPHER").unwrap();
        assert_eq!(peers, vec![b"PEER_FTP_CIPHER".to_vec()]);
        assert_eq!(files.lock().unwrap().get("dev_a.enc").map(Vec::as_slice), Some(&b"MY_FTP_CIPHER"[..]));
        let _ = handle.join();
    }
}
