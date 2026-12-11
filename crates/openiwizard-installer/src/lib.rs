//! Direct download + verification + silent install.
//!
//! Safety model:
//! 1. every hop of the redirect chain must be on the app's allowed host list;
//! 2. the file must carry a valid Authenticode signature whose subject contains the
//!    expected publisher (Windows only); otherwise it is deleted and never executed.

use sha2::{Digest, Sha256};
use std::fmt;
use std::io::{Read, Write};
use std::path::Path;
use std::process::Command;
use url::Url;

#[derive(Debug)]
pub enum Error {
    BadUrl(String),
    HostNotAllowed(String),
    TooManyRedirects,
    Http(String),
    TooLarge(u64),
    Io(std::io::Error),
    BadSignature(String),
    Unsupported(&'static str),
    InstallerFailed(i32),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::BadUrl(u) => write!(f, "некоректна адреса: {u}"),
            Error::HostNotAllowed(h) => write!(f, "сервер {h} не входить до офіційних для цієї програми"),
            Error::TooManyRedirects => write!(f, "забагато перенаправлень"),
            Error::Http(e) => write!(f, "помилка мережі: {e}"),
            Error::TooLarge(n) => write!(f, "файл завеликий ({n} байт)"),
            Error::Io(e) => write!(f, "помилка диска: {e}"),
            Error::BadSignature(e) => write!(f, "підпис не пройшов перевірку: {e}"),
            Error::Unsupported(w) => write!(f, "не підтримується тут: {w}"),
            Error::InstallerFailed(c) => write!(f, "інсталятор завершився з кодом {c}"),
        }
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self { Error::Io(e) }
}

pub struct Policy<'a> {
    pub allowed_hosts: &'a [String],
    /// Plain http is refused unless this is set (tests only).
    pub allow_http: bool,
    pub max_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct Downloaded {
    pub final_url: String,
    /// Hosts visited, in order.
    pub hosts: Vec<String>,
    pub bytes: u64,
    pub sha256: String,
}

/// Exact host match, or `*.example.com` suffix match.
pub fn host_allowed(host: &str, allowed: &[String]) -> bool {
    allowed.iter().any(|a| {
        if let Some(suffix) = a.strip_prefix("*.") {
            host.len() > suffix.len() && host.to_ascii_lowercase().ends_with(&format!(".{}", suffix.to_ascii_lowercase()))
        } else {
            host.eq_ignore_ascii_case(a)
        }
    })
}

fn check_url(url: &str, policy: &Policy) -> Result<Url, Error> {
    let u = Url::parse(url).map_err(|_| Error::BadUrl(url.to_string()))?;
    if u.scheme() != "https" && !(policy.allow_http && u.scheme() == "http") {
        return Err(Error::BadUrl(url.to_string()));
    }
    let host = u.host_str().ok_or_else(|| Error::BadUrl(url.to_string()))?;
    if !host_allowed(host, policy.allowed_hosts) {
        return Err(Error::HostNotAllowed(host.to_string()));
    }
    Ok(u)
}

/// Downloads `url` into `out`, following redirects manually so that every hop is checked.
pub fn download_to(
    url: &str,
    out: &mut dyn Write,
    policy: &Policy,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<Downloaded, Error> {
    let agent = ureq::AgentBuilder::new().redirects(0).timeout_connect(std::time::Duration::from_secs(20)).build();
    let mut current = check_url(url, policy)?;
    let mut hosts = vec![current.host_str().unwrap_or("").to_string()];
    for _ in 0..8 {
        let resp = match agent.get(current.as_str()).call() {
            Ok(r) => r,
            Err(ureq::Error::Status(code, r)) if (300..400).contains(&code) => r,
            Err(e) => return Err(Error::Http(e.to_string())),
        };
        if (300..400).contains(&resp.status()) {
            let loc = resp.header("location").ok_or_else(|| Error::Http("redirect without Location".into()))?;
            let next = current.join(loc).map_err(|_| Error::BadUrl(loc.to_string()))?;
            current = check_url(next.as_str(), policy)?;
            hosts.push(current.host_str().unwrap_or("").to_string());
            continue;
        }
        let total = resp.header("content-length").and_then(|v| v.parse::<u64>().ok());
        if let Some(t) = total {
            if t > policy.max_bytes {
                return Err(Error::TooLarge(t));
            }
        }
        let mut reader = resp.into_reader();
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        let mut n_total = 0u64;
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 { break; }
            n_total += n as u64;
            if n_total > policy.max_bytes {
                return Err(Error::TooLarge(n_total));
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])?;
            progress(n_total, total);
        }
        let sha256 = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
        return Ok(Downloaded { final_url: current.to_string(), hosts, bytes: n_total, sha256 });
    }
    Err(Error::TooManyRedirects)
}

/// Checks the Authenticode signature (Windows). Returns the signer subject on success.
pub fn check_signature(path: &Path, publisher: &str) -> Result<String, Error> {
    #[cfg(windows)]
    {
        let p = path.to_string_lossy().replace('\'', "''");
        let script = format!(
            "$s = Get-AuthenticodeSignature -LiteralPath '{p}'; Write-Output $s.Status; if ($s.SignerCertificate) {{ Write-Output $s.SignerCertificate.Subject }}"
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
            .output()?;
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let mut lines = text.lines();
        let status = lines.next().unwrap_or("").trim().to_string();
        let subject = lines.next().unwrap_or("").trim().to_string();
        evaluate_signature(&status, &subject, publisher)
    }
    #[cfg(not(windows))]
    {
        let _ = (path, publisher);
        Err(Error::Unsupported("перевірка підпису Authenticode є лише у Windows"))
    }
}

/// Pure decision logic, separated so it can be tested everywhere.
pub fn evaluate_signature(status: &str, subject: &str, publisher: &str) -> Result<String, Error> {
    if status != "Valid" {
        return Err(Error::BadSignature(format!("статус підпису: {}", if status.is_empty() { "невідомий" } else { status })));
    }
    if publisher.trim().is_empty() || !subject.to_lowercase().contains(&publisher.to_lowercase()) {
        return Err(Error::BadSignature(format!("видавець у підписі «{subject}» не містить «{publisher}»")));
    }
    Ok(subject.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Exe,
    Msi,
}

/// Runs the installer silently and waits for it. 0 and 3010 (reboot needed) count as success.
/// On Windows it is started elevated (UAC prompt) because installers usually need admin rights
/// and a plain child process would fail with "requires elevation" (error 740).
pub fn run_installer(kind: Kind, path: &Path, silent_args: &[String], ok_codes: &[i32]) -> Result<(), Error> {
    let (program, args): (String, Vec<String>) = match kind {
        Kind::Exe => (path.to_string_lossy().into_owned(), silent_args.to_vec()),
        Kind::Msi => {
            let mut a = vec!["/i".to_string(), path.to_string_lossy().into_owned(), "/qn".into(), "/norestart".into()];
            a.extend(silent_args.iter().cloned());
            ("msiexec".to_string(), a)
        }
    };
    let code = run_elevated(&program, &args)?;
    match code {
        Some(0) | Some(3010) => Ok(()),
        Some(c) if ok_codes.contains(&c) => Ok(()),
        Some(c) => Err(Error::InstallerFailed(c)),
        None => Err(Error::InstallerFailed(-1)),
    }
}

#[cfg(windows)]
fn run_elevated(program: &str, args: &[String]) -> Result<Option<i32>, Error> {
    let q = |x: &str| format!("'{}'", x.replace('\'', "''"));
    let arglist = if args.is_empty() { String::new() } else { format!(" -ArgumentList {}", args.iter().map(|a| q(a)).collect::<Vec<_>>().join(",")) };
    let script = format!("$p = Start-Process -FilePath {} -Verb RunAs -Wait -PassThru{}; exit $p.ExitCode", q(program), arglist);
    let st = Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script]).status()?;
    Ok(st.code())
}

#[cfg(not(windows))]
fn run_elevated(program: &str, args: &[String]) -> Result<Option<i32>, Error> {
    Ok(Command::new(program).args(args).status()?.code())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    fn serve(routes: Vec<(&'static str, String)>) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut line = String::new();
                BufReader::new(s.try_clone().unwrap()).read_line(&mut line).unwrap();
                let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
                let resp = routes.iter().find(|(p, _)| *p == path).map(|(_, r)| r.clone())
                    .unwrap_or_else(|| "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into());
                s.write_all(resp.as_bytes()).unwrap();
            }
        });
        port
    }

    fn ok(body: &str) -> String {
        format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }
    fn redirect(to: &str) -> String {
        format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
    }
    fn policy(hosts: &[String]) -> Policy<'_> {
        Policy { allowed_hosts: hosts, allow_http: true, max_bytes: 1 << 20 }
    }

    #[test]
    fn host_matching() {
        let a = vec!["mozilla.org".to_string(), "*.cdn.example".to_string()];
        assert!(host_allowed("mozilla.org", &a));
        assert!(host_allowed("MOZILLA.org", &a));
        assert!(!host_allowed("evil-mozilla.org", &a));
        assert!(!host_allowed("sub.mozilla.org", &a));
        assert!(host_allowed("a.cdn.example", &a));
        assert!(!host_allowed("cdn.example", &a));
        assert!(!host_allowed("xcdn.example", &a));
    }

    #[test]
    fn downloads_through_allowed_redirect_and_hashes() {
        let port = serve(vec![("/start", redirect("/file")), ("/file", ok("hello"))]);
        let hosts = vec!["127.0.0.1".to_string()];
        let mut buf = Vec::new();
        let d = download_to(&format!("http://127.0.0.1:{port}/start"), &mut buf, &policy(&hosts), &mut |_, _| {}).unwrap();
        assert_eq!(buf, b"hello");
        assert_eq!(d.bytes, 5);
        assert_eq!(d.sha256, "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824");
        assert_eq!(d.hosts.len(), 2);
    }

    #[test]
    fn refuses_redirect_to_foreign_host() {
        let port = serve(vec![("/start", String::new())]);
        // redirect to "localhost", which is not in the allow list (only 127.0.0.1 is)
        let routes = vec![("/start", redirect(&format!("http://localhost:{port}/x")))];
        let port2 = serve(routes);
        let hosts = vec!["127.0.0.1".to_string()];
        let mut buf = Vec::new();
        let err = download_to(&format!("http://127.0.0.1:{port2}/start"), &mut buf, &policy(&hosts), &mut |_, _| {}).unwrap_err();
        assert!(matches!(&err, Error::HostNotAllowed(h) if h == "localhost"), "{err:?}");
        assert!(buf.is_empty());
    }

    #[test]
    fn refuses_plain_http_by_default_and_size_cap() {
        let hosts = vec!["127.0.0.1".to_string()];
        let strict = Policy { allowed_hosts: &hosts, allow_http: false, max_bytes: 10 };
        let mut buf = Vec::new();
        assert!(matches!(download_to("http://127.0.0.1:1/x", &mut buf, &strict, &mut |_, _| {}), Err(Error::BadUrl(_))));

        let port = serve(vec![("/big", ok("0123456789ABCDEF"))]);
        let small = Policy { allowed_hosts: &hosts, allow_http: true, max_bytes: 10 };
        let err = download_to(&format!("http://127.0.0.1:{port}/big"), &mut buf, &small, &mut |_, _| {}).unwrap_err();
        assert!(matches!(err, Error::TooLarge(_)), "{err:?}");
    }

    #[test]
    fn redirect_loop_is_stopped() {
        let port = serve(vec![("/a", "".into())]);
        let loop_routes = vec![("/a", redirect("/a"))];
        let _ = port;
        let port2 = serve(loop_routes);
        let hosts = vec!["127.0.0.1".to_string()];
        let mut buf = Vec::new();
        let err = download_to(&format!("http://127.0.0.1:{port2}/a"), &mut buf, &policy(&hosts), &mut |_, _| {}).unwrap_err();
        assert!(matches!(err, Error::TooManyRedirects));
    }

    #[test]
    fn signature_decision() {
        assert!(evaluate_signature("Valid", "CN=Mozilla Corporation, O=Mozilla Corporation, C=US", "mozilla corporation").is_ok());
        assert!(evaluate_signature("NotSigned", "", "Mozilla").is_err());
        assert!(evaluate_signature("HashMismatch", "CN=Mozilla Corporation", "Mozilla").is_err());
        assert!(evaluate_signature("Valid", "CN=Somebody Else", "Mozilla").is_err());
        assert!(evaluate_signature("Valid", "CN=Mozilla", "").is_err());
    }
}
