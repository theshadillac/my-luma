use super::*;
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
};

/// A tar archive holding `files` (name, bytes), gzip-compressed, as an .ipk carries them.
fn tar_gz(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut tar = Vec::new();
    for (name, bytes) in files {
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..108].copy_from_slice(b"0000644\0");
        header[124..136].copy_from_slice(format!("{:011o}\0", bytes.len()).as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0");
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        header[148..156].copy_from_slice(b"        ");
        let sum: u32 = header.iter().map(|&b| u32::from(b)).sum();
        header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        tar.extend_from_slice(&header);
        tar.extend_from_slice(bytes);
        tar.resize(tar.len().div_ceil(512) * 512, 0);
    }
    tar.resize(tar.len() + 1024, 0);
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&tar).unwrap();
    gz.finish().unwrap()
}

/// An ar archive of `members`, with GNU-style names when `gnu` is set.
fn ar(members: &[(&str, Vec<u8>)], gnu: bool) -> Vec<u8> {
    let mut out = b"!<arch>\n".to_vec();
    for (name, bytes) in members {
        let name = if gnu {
            format!("{name}/")
        } else {
            (*name).to_owned()
        };
        out.extend_from_slice(
            format!(
                "{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
                0,
                0,
                0,
                100644,
                bytes.len()
            )
            .as_bytes(),
        );
        out.extend_from_slice(bytes);
        if bytes.len() % 2 == 1 {
            out.push(b'\n');
        }
    }
    out
}

fn ipk(id: &str, version: &str, name: &str) -> Vec<u8> {
    let control = format!(
        "Package: {id}\nVersion: {version}\nSection: misc\nArchitecture: arm\nDescription: {name}\n"
    );
    ar(
        &[
            ("debian-binary", b"2.0\n".to_vec()),
            (
                "control.tar.gz",
                tar_gz(&[("./control", control.as_bytes())]),
            ),
            ("data.tar.gz", tar_gz(&[])),
        ],
        false,
    )
}

fn sha256(bytes: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn staging() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "luma-app-manager-test-{}-{}",
        std::process::id(),
        random_token().unwrap()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn an_ipk_is_known_by_its_control_file() {
    let dir = staging();
    let bytes = ipk("com.example.player", "1.4.2", "Example Player");
    let path = dir.join("one.ipk");
    fs::write(&path, &bytes).unwrap();
    let package = inspect(&path).unwrap();
    assert_eq!(
        package,
        Package {
            id: "com.example.player".into(),
            version: "1.4.2".into(),
            name: "Example Player".into(),
            size: bytes.len() as u64,
            sha256: sha256(&bytes),
        }
    );
    // GNU ar writes member names with a trailing slash; ./control or control both count.
    let control = b"Package: com.example.gnu\nVersion: 2.0.0\n";
    let gnu = ar(
        &[
            ("debian-binary", b"2.0\n".to_vec()),
            ("control.tar.gz", tar_gz(&[("control", control)])),
        ],
        true,
    );
    fs::write(&path, &gnu).unwrap();
    let package = inspect(&path).unwrap();
    assert_eq!(package.id, "com.example.gnu");
    assert_eq!(package.name, "com.example.gnu", "no Description: the id");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn what_is_not_an_installable_ipk_is_refused() {
    let dir = staging();
    let path = dir.join("bad.ipk");
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("not an archive", b"<html>Not found</html>".to_vec()),
        (
            "no control",
            ar(&[("debian-binary", b"2.0\n".to_vec())], false),
        ),
        (
            "no package",
            ar(
                &[(
                    "control.tar.gz",
                    tar_gz(&[("./control", b"Version: 1.0.0\n")]),
                )],
                false,
            ),
        ),
        (
            "bad id",
            ar(
                &[(
                    "control.tar.gz",
                    tar_gz(&[("./control", b"Package: ../../etc\nVersion: 1\n")]),
                )],
                false,
            ),
        ),
        (
            "control not gzip",
            ar(&[("control.tar.gz", b"plain".to_vec())], false),
        ),
        (
            "member past the end",
            b"!<arch>\ncontrol.tar.gz  0           0     0     100644  999999    `\nxx".to_vec(),
        ),
    ];
    for (case, bytes) in cases {
        fs::write(&path, bytes).unwrap();
        assert!(inspect(&path).is_err(), "{case}");
    }
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn lume_homebrew_channel_and_lgs_own_apps_are_never_touched_from_the_phone() {
    for id in [
        "com.theshadillac.lume",
        "org.webosbrew.hbchannel",
        "com.webos.app.browser",
        "com.palm.app.settings",
        "com.lge.app.example",
        "custom.lamp",
        "../x",
    ] {
        assert!(!can_manage(id), "{id}");
    }
    for id in ["netflix", "com.theshadillac.plynuvio", "org.example.app"] {
        assert!(can_manage(id), "{id}");
    }
}

/// One request to a session, returning the status line and the JSON body.
fn call(session: &Session, method: &str, route: &str, kind: &str, body: &[u8]) -> (String, Value) {
    let parts: Vec<_> = session.url.split('/').collect();
    let mut socket = TcpStream::connect(parts[2]).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        socket,
        "{method} /{}/{route} HTTP/1.1\r\nHost: {}\r\nX-Luma-Token: {}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\r\n",
        parts[3],
        parts[2],
        parts[3],
        body.len()
    )
    .unwrap();
    socket.write_all(body).unwrap();
    let mut response = Vec::new();
    socket.read_to_end(&mut response).unwrap();
    let response = String::from_utf8_lossy(&response).into_owned();
    let status = response.lines().next().unwrap_or_default().to_owned();
    let body = response.split("\r\n\r\n").nth(1).unwrap_or_default();
    (status, serde_json::from_str(body).unwrap_or(Value::Null))
}

fn json(session: &Session, route: &str, body: Value) -> (String, Value) {
    call(
        session,
        "POST",
        route,
        "application/json",
        body.to_string().as_bytes(),
    )
}

fn listed(id: &str, title: &str, removable: bool) -> Listed {
    Listed {
        id: id.into(),
        title: title.into(),
        version: "1.0.0".into(),
        hidden: false,
        removable,
    }
}

/// Plays Homebrew Channel: downloads the staged copy from its loopback address and checks it.
fn fake_install(
    package: &Package,
    url: &str,
    phase: &mut dyn FnMut(crate::app_updates::Phase),
) -> Result<(), String> {
    phase(crate::app_updates::Phase::Downloading(0));
    let (address, path) = url
        .strip_prefix("http://127.0.0.1:")
        .map(|rest| rest.split_once('/').unwrap())
        .expect("served on loopback only");
    let mut socket = TcpStream::connect(format!("127.0.0.1:{address}")).unwrap();
    write!(
        socket,
        "GET /{path} HTTP/1.1\r\nHost: 127.0.0.1:{address}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = Vec::new();
    socket.read_to_end(&mut response).unwrap();
    if !response.starts_with(b"HTTP/1.1 200") {
        return Err("download failed".into());
    }
    let split = response.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    phase(crate::app_updates::Phase::Verifying);
    if sha256(&response[split + 4..]) != package.sha256 {
        return Err("Invalid file checksum".into());
    }
    phase(crate::app_updates::Phase::Installing);
    Ok(())
}

fn next_session(service: &Service) -> Session {
    loop {
        match service
            .receiver
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
        {
            Event::Session(generation, Ok(session)) => {
                assert_eq!(generation, service.generation());
                return session;
            }
            Event::Session(_, Err(error)) => panic!("{error}"),
            _ => {}
        }
    }
}

fn next_action(service: &Service) -> Action {
    loop {
        match service
            .receiver
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
        {
            Event::Action(action) => return action,
            Event::Ended(_) => panic!("Session ended"),
            _ => {}
        }
    }
}

#[test]
fn the_phone_sees_the_tvs_apps_and_its_actions_go_back_to_the_launcher() {
    let dir = staging();
    let mut service = Service::new(true, dir.clone(), fake_install).unwrap();
    service.set_apps(vec![
        listed("netflix", "Netflix", true),
        listed("com.webos.app.browser", "Web Browser", false),
    ]);
    service.set_active(true);
    let session = next_session(&service);
    let (status, page) = call(&session, "GET", "", "text/plain", b"");
    assert!(status.contains("200"), "{status}");
    assert_eq!(page, Value::Null, "the page is HTML");
    let (_, listing) = call(&session, "GET", "apps.json", "text/plain", b"");
    assert_eq!(listing["apps"][0]["id"], "netflix");
    assert_eq!(listing["apps"][1]["removable"], false);
    assert_eq!(listing["install"]["state"], "idle");
    let (status, _) = json(&session, "hide", serde_json::json!({"id": "netflix"}));
    assert!(status.contains("200"), "{status}");
    assert_eq!(next_action(&service), Action::Hide("netflix".into(), true));
    json(&session, "show", serde_json::json!({"id": "netflix"}));
    assert_eq!(next_action(&service), Action::Hide("netflix".into(), false));
    json(&session, "open", serde_json::json!({"id": "netflix"}));
    assert_eq!(next_action(&service), Action::Open("netflix".into()));
    json(&session, "uninstall", serde_json::json!({"id": "netflix"}));
    assert_eq!(next_action(&service), Action::Uninstall("netflix".into()));
    // LG's own apps can't be removed from the phone, and unknown apps aren't anything.
    let (status, _) = json(
        &session,
        "uninstall",
        serde_json::json!({"id": "com.webos.app.browser"}),
    );
    assert!(status.contains("403"), "{status}");
    let (status, _) = json(&session, "open", serde_json::json!({"id": "nope"}));
    assert!(status.contains("404"), "{status}");
    // The launcher's word reaches the page.
    service.notice("Netflix was removed");
    let (_, listing) = call(&session, "GET", "apps.json", "text/plain", b"");
    assert_eq!(listing["notice"], "Netflix was removed");
    // A request without the session's token is refused.
    let parts: Vec<_> = session.url.split('/').collect();
    let mut socket = TcpStream::connect(parts[2]).unwrap();
    write!(
        socket,
        "POST /{}/hide HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: 16\r\n\r\n{{\"id\":\"netflix\"}}",
        parts[3], parts[2]
    )
    .unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 403"), "{response}");
    service.set_active(false);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn an_uploaded_package_is_shown_then_installed_from_its_staged_copy() {
    let dir = staging();
    let mut service = Service::new(true, dir.clone(), fake_install).unwrap();
    service.set_active(true);
    let session = next_session(&service);
    let bytes = ipk("com.example.player", "1.4.2", "Example Player");
    let (status, package) = call(
        &session,
        "POST",
        "upload",
        "application/octet-stream",
        &bytes,
    );
    assert!(status.contains("200"), "{status} {package}");
    assert_eq!(package["package"]["id"], "com.example.player");
    assert_eq!(package["package"]["name"], "Example Player");
    assert_eq!(package["package"]["sha256"], sha256(&bytes));
    // Install names the package the person saw; another one is refused.
    let (status, _) = json(&session, "install", serde_json::json!({"sha256": "0"}));
    assert!(status.contains("409"), "{status}");
    let (status, _) = json(
        &session,
        "install",
        serde_json::json!({"sha256": sha256(&bytes)}),
    );
    assert!(status.contains("200"), "{status}");
    assert_eq!(
        next_action(&service),
        Action::Installed("com.example.player".into(), "Example Player".into())
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let (_, listing) = call(&session, "GET", "apps.json", "text/plain", b"");
        if listing["install"]["state"] == "installed" {
            assert_eq!(listing["install"]["package"]["id"], "com.example.player");
            break;
        }
        assert!(Instant::now() < deadline, "{listing}");
        thread::sleep(Duration::from_millis(50));
    }
    // The staged copy is gone once Homebrew Channel has it.
    assert!(
        fs::read_dir(&dir).unwrap().next().is_none(),
        "staging is empty"
    );
    service.set_active(false);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_link_is_downloaded_and_shown_before_anything_installs() {
    let dir = staging();
    let bytes = ipk("org.example.linked", "3.0.0", "Linked App");
    let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let link = format!("http://{}/linked.ipk", server.local_addr().unwrap());
    let served = bytes.clone();
    thread::spawn(move || {
        let (mut stream, _) = server.accept().unwrap();
        let mut request = [0u8; 1024];
        let _ = stream.read(&mut request);
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            served.len()
        )
        .unwrap();
        stream.write_all(&served).unwrap();
    });
    let mut service = Service::new(true, dir.clone(), fake_install).unwrap();
    service.set_active(true);
    let session = next_session(&service);
    let (status, package) = json(&session, "fetch", serde_json::json!({"url": link}));
    assert!(status.contains("200"), "{status} {package}");
    assert_eq!(package["package"]["id"], "org.example.linked");
    assert_eq!(package["package"]["version"], "3.0.0");
    let (_, listing) = call(&session, "GET", "apps.json", "text/plain", b"");
    assert_eq!(listing["install"]["state"], "ready");
    // Only web links: no files, no other schemes.
    for url in [
        "file:///etc/passwd",
        "ftp://example.com/a.ipk",
        "not a link",
    ] {
        let (status, _) = json(&session, "fetch", serde_json::json!({"url": url}));
        assert!(status.contains("422"), "{url}: {status}");
    }
    service.set_active(false);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn lume_itself_too_large_files_and_unknown_routes_are_refused() {
    let dir = staging();
    let mut service = Service::new(true, dir.clone(), fake_install).unwrap();
    service.set_active(true);
    let session = next_session(&service);
    // Lume updates itself only through App updates.
    let lume = ipk(crate::platform::APP_ID, "9.9.9", "Lume");
    let (status, body) = call(
        &session,
        "POST",
        "upload",
        "application/octet-stream",
        &lume,
    );
    assert!(status.contains("422"), "{status} {body}");
    // Over the limit: refused from its length alone, before any body is read.
    let parts: Vec<_> = session.url.split('/').collect();
    let mut socket = TcpStream::connect(parts[2]).unwrap();
    write!(
        socket,
        "POST /{}/upload HTTP/1.1\r\nHost: {}\r\nX-Luma-Token: {}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
        parts[3],
        parts[2],
        parts[3],
        MAX_PACKAGE + 1
    )
    .unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 413"), "{response}");
    // The package is never served to the phone's network: Homebrew Channel reads it on loopback.
    let (status, _) = call(&session, "GET", "abc.ipk", "text/plain", b"");
    assert!(status.contains("404"), "{status}");
    service.set_active(false);
    let _ = fs::remove_dir_all(dir);
}
