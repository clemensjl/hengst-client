use super::nbt::{self, Tag};
use super::ping::{ping_with, Limits};
use super::srv::{answers, pick, Answer, SrvRecord, Target, MAX_RECORDS, SECTION_ANSWER};
use super::*;
use crate::instances::{create, NewInstance};
use crate::Error;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn s(text: &str) -> Vec<u8> {
    nbt::mutf8_encode(text)
}

fn home() -> (tempfile::TempDir, Paths, String) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path());
    let inst = create(
        &paths,
        &NewInstance {
            name: "World".into(),
            game: "1.21.11".into(),
            loader: None,
        },
        1,
    )
    .unwrap();
    (dir, paths, inst.id)
}

fn addr(text: &str) -> Address {
    text.parse().unwrap()
}

/// A `servers.dat` as the game writes it, with fields the launcher does not know.
fn game_file() -> Vec<u8> {
    let entry = |name: &str, ip: &str| {
        Tag::Compound(vec![
            (s("icon"), Tag::String(s("iVBORw0KGgo="))),
            (s("name"), Tag::String(s(name))),
            (s("ip"), Tag::String(s(ip))),
            (s("acceptTextures"), Tag::Byte(1)),
            (s("futureField"), Tag::LongArray(vec![1, -2, i64::MAX])),
        ])
    };
    let root = Tag::Compound(vec![
        (
            s("servers"),
            Tag::List(
                10,
                vec![
                    entry("Home \u{0}\u{1F40E}", "192.168.1.20"),
                    entry("Hub", "play.example.org:25570"),
                ],
            ),
        ),
        (s("other"), Tag::Double(1.5f64.to_bits())),
    ]);
    nbt::write(b"", &root)
}

// --- NBT -----------------------------------------------------------------------------------

#[test]
fn nbt_round_trip_keeps_every_tag_byte_for_byte() {
    let root = Tag::Compound(vec![
        (s("b"), Tag::Byte(-1)),
        (s("s"), Tag::Short(-300)),
        (s("i"), Tag::Int(70_000)),
        (s("l"), Tag::Long(-5)),
        (s("f"), Tag::Float(f32::NAN.to_bits())),
        (s("d"), Tag::Double(0.25f64.to_bits())),
        (s("ba"), Tag::ByteArray(vec![0, 255, 7])),
        (s("str"), Tag::String(s("a\u{0}b\u{1F40E}"))),
        (s("empty"), Tag::List(0, vec![])),
        (s("list"), Tag::List(3, vec![Tag::Int(1), Tag::Int(2)])),
        (
            s("c"),
            Tag::Compound(vec![(s("x"), Tag::IntArray(vec![-1, 2]))]),
        ),
        (s("la"), Tag::LongArray(vec![i64::MIN])),
    ]);
    let bytes = nbt::write(b"root", &root);
    let (name, back) = nbt::read(&bytes).unwrap();
    assert_eq!(name, b"root");
    assert_eq!(back, root);
    assert_eq!(nbt::write(&name, &back), bytes);
}

#[test]
fn modified_utf8_encodes_nul_and_supplementary_characters_like_java() {
    assert_eq!(nbt::mutf8_encode("\u{0}"), [0xC0, 0x80]);
    // U+1F40E as a surrogate pair of two three-byte sequences.
    assert_eq!(
        nbt::mutf8_encode("\u{1F40E}"),
        [0xED, 0xA0, 0xBD, 0xED, 0xB0, 0x8E]
    );
    assert_eq!(
        nbt::mutf8_decode(&nbt::mutf8_encode("Hof \u{0}\u{1F40E}")),
        "Hof \u{0}\u{1F40E}"
    );
    // Broken input decodes, with replacement characters.
    assert!(nbt::mutf8_decode(&[0xFF, b'a']).ends_with('a'));
}

#[test]
fn nbt_refuses_broken_deep_large_and_long_input() {
    let good = game_file();
    // Cut off anywhere.
    for n in [0, 1, 3, good.len() / 2, good.len() - 1] {
        assert!(nbt::read(&good[..n]).is_err(), "cut at {n}");
    }
    // Trailing bytes.
    let mut trailing = good.clone();
    trailing.push(0);
    assert!(nbt::read(&trailing).is_err());
    // Root no compound.
    assert!(nbt::read(&[8, 0, 0, 0, 0]).is_err());
    // Unknown tag type.
    assert!(nbt::read(&[10, 0, 0, 13, 0, 1, b'x', 0]).is_err());
    // Negative and oversized array lengths.
    assert!(nbt::read(&[10, 0, 0, 7, 0, 1, b'a', 0xFF, 0xFF, 0xFF, 0xFF, 0]).is_err());
    assert!(nbt::read(&[10, 0, 0, 11, 0, 1, b'a', 0x7F, 0xFF, 0xFF, 0xFF, 0]).is_err());
    // A list of End tags that claims entries.
    assert!(nbt::read(&[10, 0, 0, 9, 0, 1, b'a', 0, 0, 0, 0, 2, 0]).is_err());

    // Depth: 16 levels pass, 17 do not.
    let nest = |levels: usize| {
        let mut t = Tag::Compound(vec![]);
        for _ in 1..levels {
            t = Tag::Compound(vec![(s("n"), t)]);
        }
        nbt::write(b"", &t)
    };
    assert!(nbt::read(&nest(nbt::MAX_DEPTH)).is_ok());
    assert!(nbt::read(&nest(nbt::MAX_DEPTH + 1)).is_err());

    // Lists and compounds with more than 1000 entries.
    let many = Tag::Compound(vec![(
        s("l"),
        Tag::List(1, vec![Tag::Byte(0); nbt::MAX_ENTRIES + 1]),
    )]);
    assert!(nbt::read(&nbt::write(b"", &many)).is_err());
    let ok = Tag::Compound(vec![(
        s("l"),
        Tag::List(1, vec![Tag::Byte(0); nbt::MAX_ENTRIES]),
    )]);
    assert!(nbt::read(&nbt::write(b"", &ok)).is_ok());
    let keys = Tag::Compound(
        (0..=nbt::MAX_ENTRIES)
            .map(|i| (s(&i.to_string()), Tag::Byte(0)))
            .collect(),
    );
    assert!(nbt::read(&nbt::write(b"", &keys)).is_err());
}

// --- servers.dat ---------------------------------------------------------------------------

#[test]
fn a_missing_servers_dat_is_an_empty_list() {
    let (_d, paths, id) = home();
    assert_eq!(list(&paths, &id).unwrap(), []);
}

#[test]
fn servers_dat_is_listed_with_clean_names_and_unknown_fields_survive_changes() {
    let (_d, paths, id) = home();
    let file = paths.instance(&id).join(SERVERS_DAT);
    std::fs::write(&file, game_file()).unwrap();
    let got = list(&paths, &id).unwrap();
    assert_eq!(got.len(), 2);
    // The NUL is a control character: dropped.
    assert_eq!(got[0].name, "Home \u{1F40E}");
    assert_eq!(got[0].address, "192.168.1.20");
    assert_eq!(got[1].address, "play.example.org:25570");

    let added = add(&paths, &id, "Local", &addr("127.0.0.1:25566")).unwrap();
    assert_eq!(added.address, "127.0.0.1:25566");
    // Adding the same address again changes nothing.
    add(&paths, &id, "Other name", &addr("127.0.0.1:25566")).unwrap();
    assert_eq!(list(&paths, &id).unwrap().len(), 3);

    let removed = remove(&paths, &id, &addr("PLAY.example.org:25570")).unwrap();
    assert_eq!(removed.name, "Hub");
    let (_, root) = nbt::read(&std::fs::read(&file).unwrap()).unwrap();
    let Tag::Compound(top) = &root else { panic!() };
    assert!(top
        .iter()
        .any(|(k, v)| k == b"other" && *v == Tag::Double(1.5f64.to_bits())));
    let Some((_, Tag::List(10, entries))) = top.iter().find(|(k, _)| k == b"servers") else {
        panic!()
    };
    assert_eq!(entries.len(), 2);
    let Tag::Compound(first) = &entries[0] else {
        panic!()
    };
    for key in ["icon", "acceptTextures", "futureField"] {
        assert!(first.iter().any(|(k, _)| *k == s(key)), "{key}");
    }
    assert!(matches!(
        remove(&paths, &id, &addr("nowhere.example")),
        Err(Error::ServerNotFound { .. })
    ));
}

#[test]
fn a_broken_or_compressed_servers_dat_is_refused_and_left_alone() {
    let (_d, paths, id) = home();
    let file = paths.instance(&id).join(SERVERS_DAT);
    for bad in [
        vec![0x1f, 0x8b, 8, 0],
        vec![10, 0, 0, 9],
        vec![0u8; nbt::MAX_BYTES + 1],
    ] {
        std::fs::write(&file, &bad).unwrap();
        assert!(matches!(
            list(&paths, &id),
            Err(Error::ServerListInvalid(_))
        ));
        assert!(add(&paths, &id, "x", &addr("example.org")).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), bad);
    }
    // `servers` of another type.
    let root = Tag::Compound(vec![(s("servers"), Tag::Int(3))]);
    std::fs::write(&file, nbt::write(b"", &root)).unwrap();
    assert!(matches!(
        list(&paths, &id),
        Err(Error::ServerListInvalid(_))
    ));
}

#[test]
fn an_unknown_instance_has_no_list() {
    let (_d, paths, _) = home();
    assert!(list(&paths, "missing").is_err());
    assert!(list(&paths, "../x").is_err());
}

#[cfg(windows)]
#[test]
fn a_running_instance_blocks_changes_but_not_reading() {
    let (_d, paths, id) = home();
    let _held =
        crate::runlock::RunLock::acquire(&crate::runlock::run_lock_path(&paths, &id).unwrap())
            .unwrap()
            .unwrap();
    assert!(list(&paths, &id).is_ok());
    assert!(matches!(
        add(&paths, &id, "x", &addr("example.org")),
        Err(Error::InstanceRunning { .. })
    ));
}

#[cfg(windows)]
#[test]
fn a_linked_servers_dat_is_not_read() {
    let (d, paths, id) = home();
    let target = d.path().join("elsewhere.dat");
    std::fs::write(&target, game_file()).unwrap();
    if std::os::windows::fs::symlink_file(&target, paths.instance(&id).join(SERVERS_DAT)).is_err() {
        // Symlinks need developer mode or admin rights.
        return;
    }
    assert!(list(&paths, &id).is_err());
}

// --- favorites -----------------------------------------------------------------------------

#[test]
fn favorites_are_added_listed_removed_and_join_copies_them_into_the_instance() {
    let (_d, paths, id) = home();
    assert_eq!(favorites(&paths).unwrap(), []);
    add_favorite(&paths, "LAN", &addr("192.168.0.5")).unwrap();
    add_favorite(&paths, "LAN again", &addr("192.168.0.5")).unwrap();
    add_favorite(&paths, "  Six  ", &addr("[::1]:25570")).unwrap();
    let all = favorites(&paths).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].name, "Six");
    assert_eq!(all[1].address, "[::1]:25570");

    // Joining a favorite puts it into servers.dat once; another address is not added.
    assert!(remember_join(&paths, &id, &addr("192.168.0.5")).unwrap());
    assert!(!remember_join(&paths, &id, &addr("192.168.0.5")).unwrap());
    assert!(!remember_join(&paths, &id, &addr("10.0.0.1")).unwrap());
    let in_game = list(&paths, &id).unwrap();
    assert_eq!(in_game.len(), 1);
    assert_eq!(in_game[0].name, "LAN");

    remove_favorite(&paths, &addr("192.168.0.5")).unwrap();
    assert_eq!(favorites(&paths).unwrap().len(), 1);
    assert!(matches!(
        remove_favorite(&paths, &addr("192.168.0.5")),
        Err(Error::ServerNotFound { .. })
    ));
}

#[test]
fn a_damaged_favorites_file_is_refused() {
    let (_d, paths, _) = home();
    let file = paths.root().join(FAVORITES_FILE);
    let entries: Vec<String> = (0..=1000)
        .map(|i| format!(r#"{{"name":"s{i}","address":"h{i}.example"}}"#))
        .collect();
    for bad in [
        "{".to_string(),
        r#"{"format":2,"servers":[]}"#.to_string(),
        r#"{"format":1,"servers":[{"name":"x","address":"a b"}]}"#.to_string(),
        format!(r#"{{"format":1,"servers":[{}]}}"#, entries.join(",")),
        " ".repeat(1024 * 1024 + 1),
    ] {
        std::fs::write(&file, &bad).unwrap();
        assert!(
            matches!(favorites(&paths), Err(Error::ServerListInvalid(_))),
            "{}",
            &bad[..bad.len().min(40)]
        );
        assert!(add_favorite(&paths, "x", &addr("example.org")).is_err());
    }
}

#[test]
fn names_are_checked() {
    let (_d, paths, _) = home();
    assert!(add_favorite(&paths, "", &addr("example.org")).is_err());
    assert!(add_favorite(&paths, "a\u{7}b", &addr("example.org")).is_err());
    assert!(add_favorite(&paths, &"x".repeat(65), &addr("example.org")).is_err());
}

#[test]
fn new_names_with_direction_or_invisible_characters_are_refused() {
    let (_d, paths, id) = home();
    for bad in [
        "Evil\u{202E}gnp.exe",
        "a\u{200B}b",
        "a\u{2066}b\u{2069}",
        "line\u{2028}break",
        "\u{FEFF}bom",
        "join\u{2060}er",
        "mark\u{200E}",
    ] {
        assert!(
            matches!(
                add_favorite(&paths, bad, &addr("example.org")),
                Err(Error::InvalidInstanceName(_))
            ),
            "{bad:?}"
        );
        assert!(
            matches!(
                add(&paths, &id, bad, &addr("example.org")),
                Err(Error::InvalidInstanceName(_))
            ),
            "{bad:?}"
        );
    }
    assert_eq!(favorites(&paths).unwrap(), []);
    assert_eq!(list(&paths, &id).unwrap(), []);
    // Letters of any script stay allowed.
    add_favorite(
        &paths,
        "Gr\u{fc}\u{df}e \u{65e5}\u{672c}",
        &addr("example.org"),
    )
    .unwrap();
}

#[test]
fn listed_names_lose_invisible_characters() {
    let (_d, paths, id) = home();
    // A favorites file written by an older build or by hand.
    std::fs::write(
        paths.root().join(FAVORITES_FILE),
        "{\"format\":1,\"servers\":[{\"name\":\"\u{200b}LAN\u{2060}\u{feff}\",\"address\":\"192.168.0.5\"}]}",
    )
    .unwrap();
    assert_eq!(favorites(&paths).unwrap()[0].name, "LAN");
    let root = Tag::Compound(vec![(
        s("servers"),
        Tag::List(
            10,
            vec![Tag::Compound(vec![
                (s("name"), Tag::String(s("\u{2028}Hub\u{200D}\u{2029}"))),
                (s("ip"), Tag::String(s("hub.example\u{200B}"))),
            ])],
        ),
    )]);
    std::fs::write(
        paths.instance(&id).join(SERVERS_DAT),
        nbt::write(b"", &root),
    )
    .unwrap();
    let got = list(&paths, &id).unwrap();
    assert_eq!(got[0].name, "Hub");
    assert_eq!(got[0].address, "hub.example");
}

// --- addresses -----------------------------------------------------------------------------

#[test]
fn addresses_parse_hosts_ips_and_ports_and_refuse_everything_else() {
    let ok = [
        ("example.org", "example.org", None),
        ("Play.Example.ORG.", "play.example.org", None),
        ("example.org:25570", "example.org:25570", Some(25570)),
        ("192.168.1.1", "192.168.1.1", None),
        ("10.0.0.1:1", "10.0.0.1:1", Some(1)),
        ("[::1]:25565", "[::1]:25565", Some(25565)),
        ("::1", "[::1]", None),
        ("[fe80::1]", "[fe80::1]", None),
        ("localhost", "localhost", None),
        (" lan-server ", "lan-server", None),
    ];
    for (text, shown, port) in ok {
        let a: Address = text.parse().unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(a.to_string(), shown, "{text}");
        assert_eq!(a.port, port, "{text}");
    }
    let long_label = format!("{}.org", "a".repeat(64));
    let long_name = format!("{}.org", vec!["a".repeat(60); 5].join("."));
    for bad in [
        "",
        ":25565",
        "example.org:",
        "example.org:0",
        "example.org:65536",
        "example.org:+1",
        "user@example.org",
        "example.org/path",
        "http://example.org",
        "exa mple.org",
        "-example.org",
        "example-.org",
        "exa..mple.org",
        "ex\u{0}ample.org",
        "\u{1b}[2Jexample.org",
        "b\u{fc}cher.example",
        "[::1",
        "[::1]x",
        "[example.org]:1",
        "example.org:1:2",
        "%31%32",
        "C:\\x",
        long_label.as_str(),
        long_name.as_str(),
    ] {
        assert!(
            matches!(bad.parse::<Address>(), Err(Error::ServerAddressInvalid)),
            "{bad:?}"
        );
    }
}

// --- SRV -----------------------------------------------------------------------------------

#[test]
fn srv_picks_the_lowest_priority_then_the_heaviest_valid_record() {
    let r = |priority, weight, port, target: &str| SrvRecord {
        priority,
        weight,
        port,
        target: target.into(),
    };
    assert_eq!(pick(&[]), Target::None);
    assert_eq!(
        pick(&[
            r(10, 5, 25570, "b.example.org"),
            r(5, 1, 25571, "a.example.org.")
        ]),
        Target::Host("a.example.org".into(), 25571)
    );
    assert_eq!(
        pick(&[
            r(1, 1, 1000, "light.example"),
            r(1, 9, 2000, "heavy.example")
        ]),
        Target::Host("heavy.example".into(), 2000)
    );
    // Bad targets and port 0 are skipped.
    assert_eq!(
        pick(&[
            r(0, 0, 0, "zero.example"),
            r(0, 0, 25565, "bad host"),
            r(0, 0, 25565, "user@x.example"),
            r(9, 0, 25599, "ok.example"),
        ]),
        Target::Host("ok.example".into(), 25599)
    );
    // Only the first 16 records count.
    let mut many: Vec<SrvRecord> = (0..16).map(|_| r(5, 0, 0, "x.example")).collect();
    many.push(r(1, 1, 25565, "late.example"));
    assert_eq!(pick(&many), Target::None);
}

#[test]
fn an_srv_target_of_a_single_dot_means_no_service_and_is_not_pinged() {
    let r = |target: &str| SrvRecord {
        priority: 0,
        weight: 0,
        port: 25565,
        target: target.into(),
    };
    assert_eq!(pick(&[r(".")]), Target::NoService);
    // Next to a real target the dot does not count (RFC 2782 allows it only alone).
    assert_eq!(
        pick(&[r("."), r("mc.example.org")]),
        Target::Host("mc.example.org".into(), 25565)
    );
}

#[test]
fn only_srv_answers_with_the_queried_name_count() {
    let a = |name: &str, section: u32, target: &str| Answer {
        name: name.into(),
        section,
        record: SrvRecord {
            priority: 0,
            weight: 0,
            port: 25565,
            target: target.into(),
        },
    };
    let got = answers(
        "play.example.org",
        vec![
            // Additional and authority sections: not an answer to the question.
            a("_minecraft._tcp.play.example.org", 3, "additional.example"),
            a("_minecraft._tcp.play.example.org", 2, "authority.example"),
            // Another name.
            a(
                "_minecraft._tcp.evil.example",
                SECTION_ANSWER,
                "evil.example",
            ),
            a(
                "_other._tcp.play.example.org",
                SECTION_ANSWER,
                "other.example",
            ),
            // The queried name, in any case and with or without the trailing dot.
            a(
                "_Minecraft._TCP.Play.Example.ORG.",
                SECTION_ANSWER,
                "one.example",
            ),
            a(
                "_minecraft._tcp.play.example.org",
                SECTION_ANSWER,
                "two.example",
            ),
        ],
    );
    let targets: Vec<&str> = got.iter().map(|r| r.target.as_str()).collect();
    assert_eq!(targets, ["one.example", "two.example"]);
    // At most 16 of them.
    let many = (0..40)
        .map(|i| {
            a(
                "_minecraft._tcp.play.example.org",
                SECTION_ANSWER,
                &format!("h{i}.example"),
            )
        })
        .collect();
    assert_eq!(answers("play.example.org", many).len(), MAX_RECORDS);
}

// --- join ----------------------------------------------------------------------------------

#[test]
fn join_arguments_follow_the_game_version() {
    let quick = |game: &str, a: &str| join_args(game, &addr(a)).unwrap();
    assert_eq!(
        quick("1.21.11", "example.org"),
        ["--quickPlayMultiplayer", "example.org"]
    );
    assert_eq!(
        quick("1.20", "example.org:25570"),
        ["--quickPlayMultiplayer", "example.org:25570"]
    );
    assert_eq!(
        quick("26.1", "[::1]:25565"),
        ["--quickPlayMultiplayer", "[::1]:25565"]
    );
    assert_eq!(
        quick("23w14a", "example.org"),
        ["--quickPlayMultiplayer", "example.org"]
    );
    assert_eq!(
        quick("1.20.5-rc1", "example.org"),
        ["--quickPlayMultiplayer", "example.org"]
    );
    assert_eq!(
        quick("1.19.4", "example.org"),
        ["--server", "example.org", "--port", "25565"]
    );
    assert_eq!(
        quick("23w13a", "10.0.0.1:1"),
        ["--server", "10.0.0.1", "--port", "1"]
    );
    assert_eq!(
        quick("1.8.9", "[::1]"),
        ["--server", "::1", "--port", "25565"]
    );
    assert_eq!(
        quick("1.14 Pre-Release 1", "example.org"),
        ["--server", "example.org", "--port", "25565"]
    );
    for odd in ["b1.7.3", "rd-132211", "", "x"] {
        assert!(
            matches!(
                join_args(odd, &addr("example.org")),
                Err(Error::JoinUnsupported { .. })
            ),
            "{odd}"
        );
    }
}

// --- ping ----------------------------------------------------------------------------------

const QUICK: Limits = Limits {
    connect: Duration::from_millis(1500),
    answer: Duration::from_millis(1500),
};

fn varint(mut v: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return out;
        }
        out.push(b | 0x80);
    }
}

fn status_packet(json: &str) -> Vec<u8> {
    let mut body = vec![0];
    body.extend(varint(json.len() as u32));
    body.extend(json.as_bytes());
    let mut p = varint(body.len() as u32);
    p.extend(body);
    p
}

/// A one-shot server on 127.0.0.1 that reads what the client sends first, answers with `reply`
/// and, with `pong`, echoes the ping packet. Returns the address and what the client sent.
async fn serve(reply: Vec<u8>, pong: bool) -> (Address, tokio::task::JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut got = vec![0u8; 512];
        let n = sock.read(&mut got).await.unwrap_or(0);
        got.truncate(n);
        let _ = sock.write_all(&reply).await;
        if pong {
            let mut ping = [0u8; 10];
            if sock.read_exact(&mut ping).await.is_ok() {
                let _ = sock.write_all(&ping).await;
            }
        }
        // Keep the socket open a little so the client sees no early close.
        tokio::time::sleep(Duration::from_millis(100)).await;
        got
    });
    (addr(&format!("127.0.0.1:{port}")), task)
}

fn png_data_url() -> String {
    use base64::Engine;
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend([0u8; 20]);
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

#[tokio::test]
async fn ping_reads_a_modern_answer_as_plain_text() {
    let json = serde_json::json!({
        "version": {"name": "\u{a7}cPaper 1.21.11\u{1b}[31m", "protocol": 774},
        "players": {"max": 100, "online": 3, "sample": [
            {"name": "Steve", "id": "x"}, {"name": "\u{a7}aEvil\u{202e}", "id": "y"}
        ]},
        "description": {"text": "Welcome ", "extra": [
            {"text": "\u{a7}lhome\u{0}"}, {"text": "\nline two\nline three"}
        ]},
        "favicon": png_data_url(),
    })
    .to_string();
    let (a, sent) = serve(status_packet(&json), true).await;
    let r = ping_with(&a, QUICK).await.unwrap();
    assert!(!r.legacy);
    assert_eq!(r.version.as_deref(), Some("Paper 1.21.11[31m"));
    assert_eq!(r.protocol, Some(774));
    assert_eq!((r.online, r.max), (Some(3), Some(100)));
    assert_eq!(r.players, ["Steve", "Evil"]);
    assert_eq!(r.motd, ["Welcome home", "line two"]);
    assert!(r.favicon.as_ref().unwrap().starts_with(b"\x89PNG"));
    // Handshake for 127.0.0.1 and the port, next state 1, then the status request.
    let sent = sent.await.unwrap();
    assert_eq!(sent[1], 0x00);
    assert!(sent.windows(9).any(|w| w == b"127.0.0.1"));
    assert!(sent.ends_with(&[1, 0]), "{sent:?}");
}

#[tokio::test]
async fn ping_works_without_pong_and_with_a_plain_text_description() {
    let json = r#"{"description":"Just text","players":{"max":-5,"online":99999999999}}"#;
    let (a, _) = serve(status_packet(json), false).await;
    let r = ping_with(&a, QUICK).await.unwrap();
    assert_eq!(r.motd, ["Just text"]);
    assert_eq!(r.max, Some(0));
    assert_eq!(r.online, Some(u32::MAX));
    assert_eq!(r.version, None);
}

#[tokio::test]
async fn a_bad_favicon_is_dropped_not_fatal() {
    use base64::Engine;
    let big = base64::engine::general_purpose::STANDARD
        .encode([b"\x89PNG\r\n\x1a\n".as_slice(), &vec![0u8; 64 * 1024]].concat());
    for favicon in [
        "data:image/jpeg;base64,AAAA".to_string(),
        "data:image/png;base64,AAAA".to_string(),
        "data:image/png;base64,***".to_string(),
        format!("data:image/png;base64,{big}"),
        "https://example.org/x.png".to_string(),
    ] {
        let json = serde_json::json!({"description": "x", "favicon": favicon}).to_string();
        let (a, _) = serve(status_packet(&json), false).await;
        let r = ping_with(&a, QUICK).await.unwrap();
        assert_eq!(r.favicon, None, "{}", &favicon[..favicon.len().min(40)]);
    }
}

#[tokio::test]
async fn ping_refuses_too_large_broken_and_slow_answers() {
    // Declared length over 256 KiB.
    let (a, _) = serve(varint(256 * 1024 + 1), false).await;
    assert!(matches!(
        ping_with(&a, QUICK).await,
        Err(Error::ServerAnswerTooLarge)
    ));
    // A VarInt with six continuation bytes.
    let (a, _) = serve(vec![0xff; 6], false).await;
    assert!(matches!(
        ping_with(&a, QUICK).await,
        Err(Error::ServerAnswerInvalid(_))
    ));
    // Wrong packet id, a string longer than the packet, no JSON.
    let (a, _) = serve(vec![2, 5, 0], false).await;
    assert!(matches!(
        ping_with(&a, QUICK).await,
        Err(Error::ServerAnswerInvalid(_))
    ));
    let (a, _) = serve(vec![3, 0, 50, b'{'], false).await;
    assert!(matches!(
        ping_with(&a, QUICK).await,
        Err(Error::ServerAnswerInvalid(_))
    ));
    let (a, _) = serve(status_packet("not json"), false).await;
    assert!(matches!(
        ping_with(&a, QUICK).await,
        Err(Error::ServerAnswerInvalid(_))
    ));

    // A server that accepts and never answers.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let hold = tokio::spawn(async move {
        let (sock, _) = listener.accept().await.unwrap();
        tokio::time::sleep(Duration::from_secs(5)).await;
        drop(sock);
    });
    let started = std::time::Instant::now();
    let r = ping_with(&addr(&format!("127.0.0.1:{port}")), QUICK).await;
    assert!(matches!(r, Err(Error::ServerTimeout)), "{r:?}");
    assert!(started.elapsed() < Duration::from_secs(4));
    hold.abort();
}

#[tokio::test]
async fn a_closed_port_is_unreachable() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    // Windows retries a refused connection for about two seconds before it reports it.
    let limits = Limits {
        connect: Duration::from_secs(5),
        ..QUICK
    };
    let r = ping_with(&addr(&format!("127.0.0.1:{port}")), limits).await;
    assert!(matches!(r, Err(Error::ServerUnreachable)), "{r:?}");
}

#[tokio::test]
async fn old_servers_answer_the_legacy_ping() {
    // The modern handshake gets a kick packet and a closed connection; the legacy ping is
    // answered in the 1.4 to 1.6 format.
    let utf16 = |text: &str| -> Vec<u8> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut out = vec![0xff];
        out.extend((units.len() as u16).to_be_bytes());
        for u in units {
            out.extend(u.to_be_bytes());
        }
        out
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let mut seen = Vec::new();
        for _ in 0..2 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut first = [0u8; 2];
            sock.read_exact(&mut first).await.unwrap();
            seen.push(first);
            let reply = if first == [0xfe, 0x01] {
                utf16("\u{a7}1\u{0}78\u{0}1.6.4\u{0}\u{a7}aOld \u{1b}times\u{0}2\u{0}20")
            } else {
                utf16("Outdated client")
            };
            sock.write_all(&reply).await.unwrap();
        }
        seen
    });
    let r = ping_with(&addr(&format!("127.0.0.1:{port}")), QUICK)
        .await
        .unwrap();
    assert!(r.legacy);
    assert_eq!(r.version.as_deref(), Some("1.6.4"));
    assert_eq!(r.protocol, Some(78));
    assert_eq!(r.motd, ["Old times"]);
    assert_eq!((r.online, r.max), (Some(2), Some(20)));
    assert_eq!(server.await.unwrap()[1], [0xfe, 0x01]);
}

// --- ping limits ---------------------------------------------------------------------------

use super::ping::{flatten, COMPONENT_CHARS, COMPONENT_DEPTH};

#[test]
fn chat_components_are_collected_up_to_the_character_limit_and_the_depth_limit() {
    // Wide: many nodes, the text stops at exactly the limit.
    let wide = serde_json::json!({"text": "", "extra": vec![serde_json::json!({"text": "ab\u{e4}"}); 5000]});
    let mut out = String::new();
    flatten(&wide, 0, &mut out);
    assert_eq!(out.chars().count(), COMPONENT_CHARS);
    // One long string alone is cut at the limit too.
    let long = serde_json::Value::String("x".repeat(COMPONENT_CHARS * 3));
    let mut out = String::new();
    flatten(&serde_json::json!(["a", long]), 0, &mut out);
    assert_eq!(out.chars().count(), COMPONENT_CHARS);
    assert!(out.starts_with('a'));

    // Deep: every level adds its letter, levels past the limit are left out.
    let nest = |levels: usize| {
        let mut v = serde_json::json!({"text": "z"});
        for _ in 1..levels {
            v = serde_json::json!({"text": "z", "extra": v});
        }
        v
    };
    let mut out = String::new();
    flatten(&nest(COMPONENT_DEPTH + 1), 0, &mut out);
    assert_eq!(out.len(), COMPONENT_DEPTH + 1);
    let mut out = String::new();
    flatten(&nest(COMPONENT_DEPTH + 10), 0, &mut out);
    assert_eq!(out.len(), COMPONENT_DEPTH + 1, "deeper levels are not read");
}

#[tokio::test]
async fn a_status_with_a_huge_component_tree_is_read_quickly_and_cut() {
    // About 250 KiB of tiny nodes, wide and nested.
    let node = r#"{"text":"a","extra":[{"text":"b"}]},"#;
    let inner = node.repeat(200 * 1024 / node.len());
    let json = format!(
        "{{\"description\":{{\"text\":\"\",\"extra\":[{}{{\"text\":\"\u{2028}\u{200b}\u{feff}end\"}}]}}}}",
        inner
    );
    assert!(json.len() < super::MAX_ANSWER_BYTES);
    let (a, _) = serve(status_packet(&json), false).await;
    let started = std::time::Instant::now();
    let r = ping_with(&a, QUICK).await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(r.motd.len(), 1);
    assert_eq!(r.motd[0].chars().count(), 128);
    assert!(r.motd[0].starts_with("abab"));
}

#[tokio::test]
async fn invisible_characters_are_dropped_from_the_motd_and_names() {
    let json = serde_json::json!({
        "version": {"name": "\u{feff}Paper\u{200b}", "protocol": 1},
        "players": {"max": 1, "online": 1, "sample": [{"name": "\u{2060}Ste\u{200d}ve", "id": "x"}]},
        "description": "\u{200b}Hello\u{2028}World\u{2029}",
    })
    .to_string();
    let (a, _) = serve(status_packet(&json), false).await;
    let r = ping_with(&a, QUICK).await.unwrap();
    assert_eq!(r.version.as_deref(), Some("Paper"));
    assert_eq!(r.players, ["Steve"]);
    assert_eq!(r.motd, ["HelloWorld"]);
}

#[tokio::test]
async fn favicons_at_the_size_limit_pass_and_overlong_strings_are_not_decoded() {
    use base64::Engine;
    let at_limit = [
        b"\x89PNG\r\n\x1a\n".as_slice(),
        &vec![7u8; super::MAX_FAVICON_BYTES - 8],
    ]
    .concat();
    let ok = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&at_limit)
    );
    // Valid Base64 far over the length limit (about 200 KiB of text).
    let huge = format!("data:image/png;base64,{}", "A".repeat(200 * 1024));
    for (favicon, want) in [(ok, Some(at_limit.len())), (huge, None)] {
        let json = serde_json::json!({"description": "x", "favicon": favicon}).to_string();
        let (a, _) = serve(status_packet(&json), false).await;
        let r = ping_with(&a, QUICK).await.unwrap();
        assert_eq!(r.favicon.map(|f| f.len()), want);
        assert_eq!(r.motd, ["x"]);
    }
}

#[tokio::test]
async fn a_trickling_answer_is_stopped_by_the_overall_time_limit() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let reply = status_packet(r#"{"description":"slow"}"#);
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut got = [0u8; 512];
        let _ = sock.read(&mut got).await;
        // One byte every 150 ms: every single read is quick, the whole answer is not.
        for b in reply {
            if sock.write_all(&[b]).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    });
    let limits = Limits {
        connect: Duration::from_millis(500),
        answer: Duration::from_millis(500),
    };
    let started = std::time::Instant::now();
    let r = ping_with(&addr(&format!("127.0.0.1:{port}")), limits).await;
    assert!(matches!(r, Err(Error::ServerTimeout)), "{r:?}");
    assert!(started.elapsed() < Duration::from_secs(2));
    server.abort();
}

#[tokio::test]
async fn a_legacy_answer_of_the_largest_length_is_read_and_cut() {
    // 0xFFFF UTF-16 units: the 1.4 to 1.6 format with a very long MOTD.
    let head = "\u{a7}1\u{0}78\u{0}1.6.4\u{0}";
    let tail = "\u{0}2\u{0}20";
    let fill = 0xFFFF - head.encode_utf16().count() - tail.encode_utf16().count();
    let text = format!("{head}{}{tail}", "m".repeat(fill));
    let units: Vec<u16> = text.encode_utf16().collect();
    assert_eq!(units.len(), 0xFFFF);
    let mut reply = vec![0xff];
    reply.extend((units.len() as u16).to_be_bytes());
    for u in units {
        reply.extend(u.to_be_bytes());
    }
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut first = [0u8; 2];
            sock.read_exact(&mut first).await.unwrap();
            if first == [0xfe, 0x01] {
                sock.write_all(&reply).await.unwrap();
            } else {
                sock.write_all(&[0xff, 0, 1, 0, b'x']).await.unwrap();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    });
    let r = ping_with(&addr(&format!("127.0.0.1:{port}")), QUICK)
        .await
        .unwrap();
    assert!(r.legacy);
    assert_eq!(r.motd[0].chars().count(), 128);
    assert_eq!((r.online, r.max), (Some(2), Some(20)));
    server.await.unwrap();
}
