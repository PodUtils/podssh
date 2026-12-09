//! `podssh config import` of the exports of other programs (PuTTY,
//! MobaXterm, Remmina, mRemoteNG), each as its program wrote it. Nothing
//! connects.

mod config_import_support;

use config_import_support::{blocks, podssh, Scratch};
use std::collections::BTreeMap;

/// The exports of other programs (T-292), each as its program wrote it and
/// published under a license that this repository can hold
/// (`tests/fixtures/sessions/THIRD-PARTY.md`).
const SESSIONS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/sessions");

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{SESSIONS}/{name}")).unwrap()
}

/// Each block by its name, with its keywords.
type Hosts = BTreeMap<String, BTreeMap<String, String>>;

/// `podssh config import FORMAT FILE`: the code, the blocks and stderr.
fn import(format: &str, file: &str) -> (Option<i32>, Hosts, String, String) {
    let (code, out, err) = podssh(&["config", "import", format, file], "");
    (code, blocks(&out), out, err)
}

/// No made-up secret anywhere in what podssh printed.
fn no_secret(texts: &[&str]) {
    for text in texts {
        assert!(!text.contains("made-up"), "a secret was printed: {text}");
    }
}

#[test]
fn putty_each_real_export_and_the_template_that_is_no_host() {
    let (code, hosts, out, err) = import("putty", &format!("{SESSIONS}/putty-session.reg"));
    assert_eq!(code, Some(0), "{err}");
    let want: BTreeMap<String, String> =
        [("hostname", "127.0.0.1"), ("user", "blue")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    assert_eq!(hosts.get("John-Doe"), Some(&want), "{out}");
    assert!(out.contains("# John Doe\n") && out.contains("priv.ppk is a key of PuTTY's format"), "{out}");
    assert!(out.contains("Environment (2 variables) is not imported"), "{out}");
    assert!(err.contains("1 host from"), "{err}");
    for file in ["putty-default-jumplist.reg", "putty-utf8-bom.reg", "putty-unix"] {
        let (code, hosts, out, err) = import("putty", &format!("{SESSIONS}/{file}"));
        assert_eq!(code, Some(0), "{file}: {err}");
        assert!(hosts.is_empty() && out.contains("# Default Settings: PuTTY's template"), "{file}: {out}");
    }
    // As regedit /e writes it: UTF-16LE with its mark. No such real file was
    // found, so the real one is transcoded here.
    let text = String::from_utf8(fixture("putty-session.reg")).unwrap();
    let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let dir = Scratch::new("utf16");
    let file = dir.join("putty-session.reg");
    std::fs::write(&file, utf16).unwrap();
    let (code, again, _, err) = import("putty", &file.display().to_string());
    assert_eq!((code, again), (Some(0), hosts_of_session()), "{err}");
}

fn hosts_of_session() -> Hosts {
    import("putty", &format!("{SESSIONS}/putty-session.reg")).1
}

/// A copy of a real file with a made-up proxy password: counted, never
/// printed; an SSH proxy becomes ProxyJump; a session file of Unix takes its
/// name from the file's.
#[test]
fn putty_a_password_is_counted_and_never_printed() {
    let text = String::from_utf8(fixture("putty-session.reg")).unwrap();
    let text = text
        .replace("\"ProxyPassword\"=\"\"", "\"ProxyPassword\"=\"made-up-secret\"")
        .replace("\"ProxyMethod\"=dword:00000000", "\"ProxyMethod\"=dword:00000006")
        .replace("\"ProxyHost\"=\"proxy\"", "\"ProxyHost\"=\"bastion.example\"");
    let dir = Scratch::new("putty-secret");
    std::fs::write(dir.join("with-password.reg"), &text).unwrap();
    let (code, hosts, out, err) = import("putty", &dir.join("with-password.reg").display().to_string());
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(hosts["John-Doe"]["proxyjump"], "bastion.example:80", "{out}");
    assert!(err.contains("1 password was not imported"), "{err}");
    no_secret(&[&out, &err]);
    let unix = String::from_utf8(fixture("putty-unix/Default%20Settings")).unwrap();
    let sessions = dir.join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    std::fs::write(sessions.join("web%20server"), unix.replace("ProxyPassword=\n", "ProxyPassword=made-up-secret\n"))
        .unwrap();
    let (code, hosts, out, err) = import("putty", &sessions.display().to_string());
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(hosts["web-server"].get("hostname").map(String::as_str), Some("localhost"), "{out}");
    assert!(out.contains("# web server\n") && err.contains("1 password was not imported"), "{out}{err}");
    no_secret(&[&out, &err]);
}

#[test]
fn mobaxterm_each_session_of_the_real_export_with_its_folder() {
    let (code, hosts, out, err) = import("mobaxterm", &format!("{SESSIONS}/mobaxterm-ice.mxtsessions"));
    assert_eq!(code, Some(0), "{err}");
    let lines = String::from_utf8(fixture("mobaxterm-ice.mxtsessions")).unwrap();
    let sessions = lines.lines().filter(|l| l.contains("#MobaFont")).count();
    assert!(sessions > 5 && hosts.len() == sessions, "{} of {sessions}: {out}", hosts.len());
    for (name, block) in &hosts {
        assert_eq!(block.get("hostname").map(String::as_str), Some("localhost"), "{name}");
        assert_eq!((block["port"].as_str(), block["user"].as_str()), ("64673", "vagrant"), "{name}");
    }
    assert!(out.contains("# MONGODB-ACCOUNT (DEV) (in ice/DEV/Backing)\nHost MONGODB-ACCOUNT-DEV\n"), "{out}");
    // A copy with the section of passwords that MobaXterm.ini holds.
    let dir = Scratch::new("moba-secret");
    let file = dir.join("with-passwords.mxtsessions");
    std::fs::write(&file, format!("{lines}\r\n[Passwords]\r\nssh22:vagrant@localhost=made-up-blob\r\n")).unwrap();
    let (code, _, out, err) = import("mobaxterm", &file.display().to_string());
    assert_eq!(code, Some(0), "{err}");
    assert!(err.contains("1 password was not imported"), "{err}");
    no_secret(&[&out, &err]);
}

#[test]
fn remmina_the_real_template_and_a_profile_made_from_it() {
    let (code, hosts, out, err) = import("remmina", &format!("{SESSIONS}/remmina-ssh-template.remmina"));
    assert_eq!(code, Some(0), "{err}");
    assert!(hosts.is_empty() && out.contains("the host %Host% is a placeholder of a template"), "{out}");
    let text = String::from_utf8(fixture("remmina-ssh-template.remmina")).unwrap();
    let profile = text
        .replace("server=%Host%", "server=web.example:2222")
        .replace("username=%User%", "username=alice")
        .replace("\npassword=\n", "\npassword=.\n")
        .replace("ssh_passphrase=\n", "ssh_passphrase=made-up-blob\n");
    let dir = Scratch::new("remmina");
    std::fs::write(dir.join("group_ssh_web.remmina"), profile).unwrap();
    let (code, hosts, out, err) = import("remmina", &dir.0.display().to_string());
    assert_eq!(code, Some(0), "{err}");
    let block = &hosts["scalusSSH"];
    assert_eq!(
        (block["hostname"].as_str(), block["port"].as_str(), block["user"].as_str()),
        ("web.example", "2222", "alice")
    );
    assert!(out.contains("1 of its secrets are in the keyring"), "{out}");
    assert!(err.contains("2 passwords were not imported"), "{err}");
    no_secret(&[&out, &err]);
}

#[test]
fn remmina_directory_passes_over_files_that_are_not_profiles() {
    let raw = String::from_utf8(fixture("remmina-ssh-template.remmina")).unwrap();
    let profile = raw.replace("server=%Host%", "server=web.example");
    let (dir, other) = (Scratch::new("remmina-stray"), Scratch::new("remmina-none"));
    std::fs::write(dir.join("a.remmina"), &profile).unwrap();
    std::fs::write(dir.join("README"), "not a profile\n").unwrap();
    std::fs::write(dir.join(".a.remmina.swp"), b"\x00\xff").unwrap();
    let (code, hosts, _, err) = import("remmina", &dir.0.display().to_string());
    assert_eq!((code, hosts["scalusSSH"]["hostname"].as_str()), (Some(0), "web.example"), "{err}");
    for stray in ["README", ".a.remmina.swp"] {
        assert!(err.contains(&format!("{stray}: passed over: not a .remmina file")), "{err}");
    }
    std::fs::write(dir.join("plain"), &profile).unwrap();
    assert_eq!(import("remmina", &dir.join("plain").display().to_string()).0, Some(0));
    for (file, want, msg) in
        [("README", 66, "a directory with no .remmina file"), ("bad.remmina", 65, "no [remmina] section")]
    {
        std::fs::write(other.join(file), "not ini\n").unwrap();
        let (code, _, out, err) = import("remmina", &other.0.display().to_string());
        assert_eq!((code, out.as_str(), err.lines().count()), (Some(want), "", 1), "{file}: {err}");
        assert!(err.contains(msg), "{file}: {err}");
    }
}

/// mRemoteNG's own test files (T-327), under the GPL-2.0 by the ruling of
/// Q46 (`tests/fixtures/mremoteng/NOTICE.md`).
const MREMOTENG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/mremoteng");

/// `text` with the node named `name`, one line of the file, changed by
/// each pair of `edits` within that line.
fn node_edited(text: &str, name: &str, edits: &[(&str, &str)]) -> String {
    // The node's own start: a tunnel's name holds `Name="..."` too.
    let marker = format!("<Node Name=\"{name}\" ");
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            if !line.contains(&marker) {
                return line.to_string();
            }
            edits.iter().fold(line.to_string(), |line, (from, to)| {
                assert!(line.contains(from), "{name} has no {from}");
                line.replacen(from, to, 1)
            })
        })
        .collect();
    lines.join("\n")
}

#[test]
fn mremoteng_each_connection_of_the_real_files_in_its_folder_and_each_password_counted() {
    for (file, secrets) in [("confCons_v2_6.xml", 10), ("confCons_v2_5.xml", 15)] {
        let (code, hosts, out, err) = import("mremoteng", &format!("{MREMOTENG}/{file}"));
        assert_eq!(code, Some(0), "{file}: {err}");
        assert!(hosts.is_empty(), "{file}: no connection of these files has a host: {out}");
        assert!(out.contains("# Connection1.3 (in Folder1): no host; no Host block\n"), "{file}: {out}");
        assert!(
            out.contains("# Connection2.1.1.1 (in Folder2/Folder2.1/Folder2.1.1): RDP, no SSH; no Host block"),
            "{out}"
        );
        assert!(out.contains("# rootConnection: RDP, no SSH; no Host block"), "{file}: {out}");
        assert_eq!(out.matches(", no SSH; no Host block").count(), 11, "{file}: {out}");
        assert!(err.contains(&format!("{secrets} passwords were not imported")), "{file}: {err}");
        // No password of the file, as it is encrypted there, is printed.
        let text = String::from_utf8(std::fs::read(format!("{MREMOTENG}/{file}")).unwrap()).unwrap();
        let blobs: Vec<&str> = text.split(" Password=\"").skip(1).filter_map(|r| r.split('"').next()).collect();
        assert!(blobs.iter().filter(|b| !b.is_empty()).count() >= 10, "{file}");
        for blob in blobs.iter().filter(|b| !b.is_empty()) {
            assert!(!out.contains(blob) && !err.contains(blob), "{file}: a password was printed");
        }
    }
}

/// A copy of the real file with made-up values: hosts on two connections,
/// one the other's tunnel, a user inherited through two folders, and a
/// password that is counted and never printed.
#[test]
fn mremoteng_a_copy_with_hosts_a_tunnel_and_an_inherited_user() {
    let text = String::from_utf8(std::fs::read(format!("{MREMOTENG}/confCons_v2_6.xml")).unwrap()).unwrap();
    let text = node_edited(
        &text,
        "Connection1.3",
        &[
            ("Hostname=\"\"", "Hostname=\"web.example\" SSHTunnelConnectionName=\"rootConnection\""),
            ("Port=\"22\"", "Port=\"2222\""),
        ],
    );
    let text = node_edited(
        &text,
        "rootConnection",
        &[
            ("Hostname=\"\"", "Hostname=\"bastion.example\""),
            ("Protocol=\"RDP\"", "Protocol=\"SSH2\""),
            ("Port=\"3389\"", "Port=\"22\""),
        ],
    );
    let text = node_edited(
        &text,
        "InheritUsernameConnection",
        &[
            ("Hostname=\"\"", "Hostname=\"inherit.example\""),
            ("Protocol=\"RDP\"", "Protocol=\"SSH2\""),
            ("Port=\"3389\"", "Port=\"22\""),
        ],
    );
    // On the SSH connection, whose block would hold a note.
    let text = node_edited(&text, "Connection1.3", &[(" Password=\"", " Password=\"made-up-secret")]);
    let dir = Scratch::new("mremoteng");
    let file = dir.join("confCons.xml");
    std::fs::write(&file, text).unwrap();
    let (code, hosts, out, err) = import("mremoteng", &file.display().to_string());
    assert_eq!(code, Some(0), "{err}");
    let web = &hosts["Connection1.3"];
    assert_eq!(
        (web["hostname"].as_str(), web["port"].as_str(), web["user"].as_str(), web["proxyjump"].as_str()),
        ("web.example", "2222", "userFolder1", "root@bastion.example")
    );
    assert_eq!(hosts["rootConnection"]["user"], "root");
    assert_eq!(hosts["InheritUsernameConnection"]["user"], "userFolder2", "from Folder2, through Folder2.2");
    assert!(out.contains("# Connection1.3 (in Folder1)\nHost Connection1.3\n"), "{out}");
    assert!(err.contains("3 hosts from") && err.contains("10 passwords were not imported"), "{err}");
    no_secret(&[&out, &err]);
}

#[test]
fn mremoteng_a_file_encrypted_whole_is_refused_by_name() {
    let (code, hosts, out, err) = import("mremoteng", &format!("{MREMOTENG}/confCons_v2_6_fullencryption.xml"));
    assert_eq!(code, Some(65), "{err}");
    assert!(hosts.is_empty() && out.is_empty(), "{out}");
    assert!(err.contains("FullFileEncryption") && err.contains("export the connections"), "{err}");
}
