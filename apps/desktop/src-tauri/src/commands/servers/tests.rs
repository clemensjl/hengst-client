//! The server commands on a temp data folder. Every server is a mock on 127.0.0.1; no other
//! address is ever pinged.

use super::*;
use crate::dto::error::ErrorCode;
use crate::dto::play::GameStateDto;
use crate::dto::servers::ServerStatusDto;
use hengst_core::instances::{self, NewInstance};
use hengst_core::launch::Endpoints;
use hengst_core::paths::Paths;
use hengst_core::servers::PingResult;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type Seen<T> = Arc<Mutex<Vec<T>>>;

const ID: &str = "9.9";

struct Fx {
    _dir: tempfile::TempDir,
    state: AppState,
}

fn fixture() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("root"));
    let state = AppState::new(paths.clone(), Endpoints::default());
    let made = instances::create(
        &paths,
        &NewInstance {
            name: "Mira_K world".into(),
            game: ID.into(),
            loader: None,
        },
        1,
    )
    .unwrap();
    assert_eq!(made.id, ID);
    Fx { _dir: dir, state }
}

impl Fx {
    /// Writes the instance's `servers.dat` as the game does (uncompressed NBT).
    fn servers_dat(&self, id: &str, entries: &[(&str, &str, bool)]) {
        let file = self.state.paths.instance(id).join("servers.dat");
        std::fs::write(file, servers_dat(entries)).unwrap();
    }
}

fn nbt_str(out: &mut Vec<u8>, s: &str) {
    out.extend((s.len() as u16).to_be_bytes());
    out.extend(s.as_bytes());
}

/// A root compound with a list `servers` of compounds `name`, `ip` and (when set) `hidden`.
fn servers_dat(entries: &[(&str, &str, bool)]) -> Vec<u8> {
    let mut b = vec![10];
    nbt_str(&mut b, "");
    b.push(9);
    nbt_str(&mut b, "servers");
    b.push(10);
    b.extend((entries.len() as i32).to_be_bytes());
    for (name, ip, hidden) in entries {
        b.push(8);
        nbt_str(&mut b, "name");
        nbt_str(&mut b, name);
        b.push(8);
        nbt_str(&mut b, "ip");
        nbt_str(&mut b, ip);
        if *hidden {
            b.push(1);
            nbt_str(&mut b, "hidden");
            b.push(1);
        }
        b.push(0);
    }
    b.push(0);
    b
}

fn code<T: std::fmt::Debug>(r: Result<T, ErrorDto>) -> ErrorCode {
    r.unwrap_err().code
}

fn sink<T: Send + 'static>() -> (Seen<T>, EventSink<T>) {
    let seen: Seen<T> = Arc::default();
    let s = seen.clone();
    (seen, Arc::new(move |e| s.lock().unwrap().push(e)))
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(30), "no {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn done(seen: &Seen<PingEvent>) -> Vec<PingEvent> {
    until("done", || {
        seen.lock().unwrap().last() == Some(&PingEvent::Done)
    })
    .await;
    // Nothing follows `done`.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let all = seen.lock().unwrap().clone();
    assert_eq!(all.last(), Some(&PingEvent::Done), "{all:?}");
    all
}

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

fn png() -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend([7u8; 20]);
    png
}

fn status_json() -> String {
    serde_json::json!({
        "version": {"name": "\u{a7}cPaper 1.21.11", "protocol": 774},
        "players": {"max": 20, "online": 3, "sample": [{"name": "Steve", "id": "x"}]},
        "description": {"text": "\u{a7}aWelcome\nline two"},
        "favicon": format!("data:image/png;base64,{}", base64(&png())),
    })
    .to_string()
}

/// Counts the connections a mock has open right now and the most it had at once.
#[derive(Default)]
struct Load {
    now: AtomicUsize,
    most: AtomicUsize,
    total: AtomicUsize,
}

/// A status server on 127.0.0.1 that answers every connection with `json` after `hold`.
async fn mock(json: String, hold: Duration, load: Arc<Load>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            let (json, load) = (json.clone(), load.clone());
            tokio::spawn(async move {
                load.total.fetch_add(1, Ordering::SeqCst);
                let now = load.now.fetch_add(1, Ordering::SeqCst) + 1;
                load.most.fetch_max(now, Ordering::SeqCst);
                let mut got = vec![0u8; 512];
                let _ = sock.read(&mut got).await;
                tokio::time::sleep(hold).await;
                let _ = sock.write_all(&status_packet(&json)).await;
                load.now.fetch_sub(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(50)).await;
            });
        }
    });
    format!("127.0.0.1:{port}")
}

#[tokio::test(flavor = "multi_thread")]
async fn the_instance_list_hides_hidden_entries_and_marks_unusable_addresses() {
    let fx = fixture();
    assert_eq!(list(&fx.state, ID.into()).await.unwrap(), vec![]);
    fx.servers_dat(
        ID,
        &[
            ("Home", "127.0.0.1:25565", false),
            ("Quick", "127.0.0.1:25566", true),
            ("Broken", "a b", false),
        ],
    );
    assert_eq!(
        list(&fx.state, ID.into()).await.unwrap(),
        vec![
            ServerDto {
                name: "Home".into(),
                address: "127.0.0.1:25565".into(),
                valid: true,
            },
            ServerDto {
                name: "Broken".into(),
                address: "a b".into(),
                valid: false,
            },
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_list_or_an_unknown_instance_is_refused_with_its_code() {
    let fx = fixture();
    std::fs::write(fx.state.paths.instance(ID).join("servers.dat"), b"\x0a\x00").unwrap();
    assert_eq!(
        code(list(&fx.state, ID.into()).await),
        ErrorCode::ServerListInvalid
    );
    assert_eq!(
        code(list(&fx.state, "..\\x".into()).await),
        ErrorCode::InstanceNotFound
    );
    // The favorites do not depend on an instance's list.
    assert_eq!(favorites(&fx.state).await.unwrap(), vec![]);
}

#[tokio::test(flavor = "multi_thread")]
async fn favorites_are_added_listed_and_removed() {
    let fx = fixture();
    let added = favorite_add(
        &fx.state,
        "  Home  ".into(),
        "Play.Example.org:25570".into(),
    )
    .await
    .unwrap();
    assert_eq!(
        added,
        ServerDto {
            name: "Home".into(),
            address: "play.example.org:25570".into(),
            valid: true,
        }
    );
    // The same server again is left as it is.
    favorite_add(&fx.state, "Other".into(), "play.example.org:25570".into())
        .await
        .unwrap();
    assert_eq!(favorites(&fx.state).await.unwrap(), vec![added.clone()]);
    assert_eq!(
        code(favorite_add(&fx.state, "X".into(), "a b".into()).await),
        ErrorCode::ServerAddressInvalid
    );
    assert_eq!(
        code(favorite_add(&fx.state, " ".into(), "example.org".into()).await),
        ErrorCode::InvalidInstanceName
    );
    favorite_remove(&fx.state, added.address).await.unwrap();
    assert_eq!(favorites(&fx.state).await.unwrap(), vec![]);
    assert_eq!(
        code(favorite_remove(&fx.state, "play.example.org:25570".into()).await),
        ErrorCode::ServerNotFound
    );
    assert_eq!(
        code(favorite_remove(&fx.state, "x".repeat(300)).await),
        ErrorCode::ServerAddressInvalid
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ping_answer_reaches_the_web_view_as_plain_text_with_a_checked_favicon() {
    let fx = fixture();
    let load = Arc::new(Load::default());
    let address = mock(status_json(), Duration::ZERO, load.clone()).await;
    fx.servers_dat(ID, &[("Home", &address, false)]);
    let (seen, s) = sink();
    ping(&fx.state, ID.into(), vec![address.clone()], s)
        .await
        .unwrap();
    let all = done(&seen).await;
    assert_eq!(all.len(), 2, "{all:?}");
    let PingEvent::Answered {
        address: got,
        status,
    } = &all[0]
    else {
        panic!("{all:?}");
    };
    assert_eq!(got, &address);
    assert_eq!(status.version.as_deref(), Some("Paper 1.21.11"));
    assert_eq!((status.online, status.max), (Some(3), Some(20)));
    assert_eq!(status.players, ["Steve"]);
    assert_eq!(status.motd, ["Welcome", "line two"]);
    assert_eq!(
        status.favicon.as_deref(),
        Some(format!("data:image/png;base64,{}", base64(&png())).as_str())
    );
    assert_eq!(load.total.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_favorite_is_pinged_too_and_a_closed_port_is_unreachable() {
    let fx = fixture();
    let load = Arc::new(Load::default());
    let address = mock(status_json(), Duration::ZERO, load).await;
    favorite_add(&fx.state, "Fav".into(), address.clone())
        .await
        .unwrap();
    // A port nobody listens on.
    let closed = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("127.0.0.1:{}", l.local_addr().unwrap().port())
    };
    fx.servers_dat(ID, &[("Gone", &closed, false)]);
    let (seen, s) = sink();
    ping(
        &fx.state,
        ID.into(),
        vec![address.clone(), closed.clone()],
        s,
    )
    .await
    .unwrap();
    let all = done(&seen).await;
    assert!(
        all.iter()
            .any(|e| matches!(e, PingEvent::Answered { address: a, .. } if *a == address)),
        "{all:?}"
    );
    assert!(
        all.iter().any(|e| matches!(
            e,
            PingEvent::Failed { address: a, error } if *a == closed
                && matches!(error.code, ErrorCode::ServerUnreachable | ErrorCode::ServerTimeout)
        )),
        "{all:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn addresses_outside_the_lists_are_refused_before_any_connection() {
    let fx = fixture();
    let load = Arc::new(Load::default());
    let listed = mock(status_json(), Duration::ZERO, load.clone()).await;
    let foreign = mock(status_json(), Duration::ZERO, load.clone()).await;
    fx.servers_dat(
        ID,
        &[
            ("Home", &listed, false),
            ("Quick", "127.0.0.1:1", true),
            ("Broken", "a b", false),
        ],
    );
    for addresses in [
        vec![foreign.clone()],
        vec![listed.clone(), foreign.clone()],
        // A hidden entry is not shown, so it is not pinged either.
        vec!["127.0.0.1:1".to_string()],
    ] {
        let (seen, s) = sink();
        assert_eq!(
            code(ping(&fx.state, ID.into(), addresses, s).await),
            ErrorCode::ServerNotFound
        );
        assert!(seen.lock().unwrap().is_empty());
    }
    let (_, s) = sink();
    assert_eq!(
        code(ping(&fx.state, ID.into(), vec!["a b".into()], s).await),
        ErrorCode::ServerAddressInvalid
    );
    for addresses in [vec![], vec![listed.clone(); MAX_ROUND + 1]] {
        let (_, s) = sink();
        assert_eq!(
            code(ping(&fx.state, ID.into(), addresses, s).await),
            ErrorCode::InvalidInput
        );
    }
    let (_, s) = sink();
    assert_eq!(
        code(ping(&fx.state, "missing".into(), vec![listed], s).await),
        ErrorCode::InstanceNotFound
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(load.total.load(Ordering::SeqCst), 0, "nothing was pinged");
}

#[tokio::test(flavor = "multi_thread")]
async fn at_most_four_pings_run_at_once_across_rounds() {
    let fx = fixture();
    let load = Arc::new(Load::default());
    let mut addresses = Vec::new();
    for _ in 0..10 {
        addresses.push(mock(status_json(), Duration::from_millis(300), load.clone()).await);
    }
    let entries: Vec<(&str, &str, bool)> =
        addresses.iter().map(|a| ("S", a.as_str(), false)).collect();
    fx.servers_dat(ID, &entries);
    let (first, s1) = sink();
    let (second, s2) = sink();
    ping(&fx.state, ID.into(), addresses[..5].to_vec(), s1)
        .await
        .unwrap();
    ping(&fx.state, ID.into(), addresses[5..].to_vec(), s2)
        .await
        .unwrap();
    let a = done(&first).await;
    let b = done(&second).await;
    assert_eq!(a.len() + b.len(), 12, "{a:?} {b:?}");
    assert_eq!(load.total.load(Ordering::SeqCst), 10);
    assert_eq!(load.most.load(Ordering::SeqCst), MAX_PARALLEL);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_round_pings_none_of_the_rest() {
    let fx = fixture();
    let load = Arc::new(Load::default());
    let mut addresses = Vec::new();
    for _ in 0..8 {
        addresses.push(mock(status_json(), Duration::from_millis(500), load.clone()).await);
    }
    let entries: Vec<(&str, &str, bool)> =
        addresses.iter().map(|a| ("S", a.as_str(), false)).collect();
    fx.servers_dat(ID, &entries);
    let (seen, s) = sink();
    let op = ping(&fx.state, ID.into(), addresses, s).await.unwrap();
    until("the first pings", || load.total.load(Ordering::SeqCst) > 0).await;
    assert!(ping_cancel(&fx.state, op));
    let all = done(&seen).await;
    assert!(
        load.total.load(Ordering::SeqCst) <= MAX_PARALLEL,
        "{}",
        load.total.load(Ordering::SeqCst)
    );
    assert!(all.len() <= MAX_PARALLEL + 1, "{all:?}");
    // Over: cancelling again finds nothing.
    assert!(!ping_cancel(&fx.state, op));
}

#[test]
fn a_favicon_is_passed_on_only_as_a_small_png() {
    let result = |favicon: Option<Vec<u8>>| PingResult {
        version: None,
        protocol: None,
        online: None,
        max: None,
        players: vec![],
        motd: vec![],
        favicon,
        latency_ms: 42,
        legacy: false,
    };
    let shown = status_dto(result(Some(png())));
    assert_eq!(
        shown,
        ServerStatusDto {
            version: None,
            online: None,
            max: None,
            players: vec![],
            motd: vec![],
            favicon: Some(format!("data:image/png;base64,{}", base64(&png()))),
            latency_ms: 42,
        }
    );
    assert_eq!(status_dto(result(Some(b"GIF89a".to_vec()))).favicon, None);
    let mut big = png();
    big.resize(hengst_core::servers::MAX_FAVICON_BYTES + 1, 0);
    assert_eq!(status_dto(result(Some(big))).favicon, None);
    assert_eq!(status_dto(result(None)).favicon, None);
}

#[test]
fn base64_matches_the_standard_alphabet_with_padding() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foob"), "Zm9vYg==");
    assert_eq!(base64(&[0xfb, 0xff, 0xbf]), "+/+/");
}

#[tokio::test(flavor = "multi_thread")]
async fn join_refuses_an_address_outside_the_lists_and_starts_nothing() {
    let fx = fixture();
    fx.servers_dat(
        ID,
        &[
            ("Home", "127.0.0.1:25565", false),
            ("Q", "127.0.0.1:2", true),
        ],
    );
    for address in ["127.0.0.1:25599", "127.0.0.1:2"] {
        let (seen, s) = sink();
        assert_eq!(
            code(join(&fx.state, ID.into(), address.into(), s).await),
            ErrorCode::ServerNotFound
        );
        assert!(seen.lock().unwrap().is_empty());
    }
    assert!(matches!(fx.state.game.state(), GameStateDto::Idle { .. }));
}

#[tokio::test(flavor = "multi_thread")]
async fn join_refuses_a_game_version_that_cannot_join_before_the_start() {
    let fx = fixture();
    let old = instances::create(
        &fx.state.paths,
        &NewInstance {
            name: "Old".into(),
            game: "b1.7.3".into(),
            loader: None,
        },
        2,
    )
    .unwrap();
    fx.servers_dat(&old.id, &[("Home", "127.0.0.1:25565", false)]);
    let (seen, s) = sink();
    let err = join(&fx.state, old.id.clone(), "127.0.0.1:25565".into(), s)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::JoinUnsupported);
    assert_eq!(err.params.get("game").map(String::as_str), Some("b1.7.3"));
    assert!(seen.lock().unwrap().is_empty());
    assert!(matches!(fx.state.game.state(), GameStateDto::Idle { .. }));
}
