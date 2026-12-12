//! REQ-092: the orders are a closed set. Nothing that is not one of them gets through.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use spacewise_helper::launch::{self, HelperArgs, PIPE_PREFIX};
use spacewise_helper::protocol::Scope;
use spacewise_helper::protocol::{
    self, Invalid, KIND_JSON, KIND_LISTINGS, MAX_LISTINGS, MAX_REPLY, MAX_REQUEST, Position,
    Request,
};
use spacewise_rules::elevated;
use spacewise_rules::load::load_embedded;

fn parse(text: &str) -> Result<Request, Invalid> {
    protocol::parse_request(text.as_bytes())
}

#[test]
fn the_four_orders_are_understood() {
    let orders = [
        Request::RunRule {
            rule_id: "windows-temp".to_owned(),
        },
        Request::ScanMft { volume: 'C' },
        Request::ReadUsn {
            volume: 'D',
            from: Position {
                journal_id: u64::MAX,
                next_usn: i64::MAX,
            },
        },
        Request::Quit,
    ];
    for order in orders {
        let bytes = protocol::encode_request(&order).unwrap();
        let len = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        assert_eq!(len, bytes.len() - 4);
        assert_eq!(protocol::parse_request(&bytes[4..]), Ok(order));
    }
}

#[test]
fn unknown_orders_and_extra_fields_are_refused() {
    for text in [
        "",
        "null",
        "[]",
        "{}",
        r#""Delete""#,
        r#"{"DeletePath":{"path":"C:\\Windows"}}"#,
        r#"{"RunRule":{"rule_id":"windows-temp","path":"C:\\Windows"}}"#,
        r#"{"RunRule":{"rule_id":"windows-temp","args":["/x"]}}"#,
        r#"{"RunRule":{}}"#,
        r#"{"RunRule":"windows-temp"}"#,
        r#"{"RunRule":{"rule_id":"windows-temp"},"Quit":null}"#,
        r#"{"ScanMft":{"volume":"C","path":"C:\\"}}"#,
        r#"{"ReadUsn":{"volume":"C","from":{"journal_id":1,"next_usn":2,"x":3}}}"#,
        r#"{"RunRule":{"rule_id":"windows-temp"}} x"#,
    ] {
        assert_eq!(parse(text), Err(Invalid::Unknown), "{text}");
    }
    let long = vec![b' '; MAX_REQUEST as usize + 1];
    assert_eq!(protocol::parse_request(&long), Err(Invalid::TooLong));
}

#[test]
fn only_the_compiled_elevated_rules_run() {
    let rules = load_embedded().unwrap();
    for rule in rules.active() {
        let order = serde_json::json!({ "RunRule": { "rule_id": rule.id } }).to_string();
        let expected = rule.requires_admin && elevated::action(&rule.id).is_some();
        assert_eq!(parse(&order).is_ok(), expected, "{}", rule.id);
    }
    for id in ["user-temp", "pagefile", "no-such-rule", "", r"C:\Windows"] {
        let order = serde_json::json!({ "RunRule": { "rule_id": id } }).to_string();
        assert_eq!(parse(&order), Err(Invalid::Rule), "{id}");
    }
}

#[test]
fn a_volume_is_one_capital_letter() {
    for v in ["c", "1", "\\\\", "é", ":"] {
        let order = format!(r#"{{"ScanMft":{{"volume":"{v}"}}}}"#);
        assert_eq!(parse(&order), Err(Invalid::Volume), "{v}");
    }
    assert_eq!(
        parse(r#"{"ScanMft":{"volume":"C:\\Users"}}"#),
        Err(Invalid::Unknown)
    );
    assert_eq!(
        parse(r#"{"ReadUsn":{"volume":"C","from":{"journal_id":1,"next_usn":-1}}}"#),
        Err(Invalid::Position)
    );
}

#[test]
fn answers_have_a_known_kind_and_a_bounded_length() {
    for (kind, max) in [(KIND_JSON, MAX_REPLY), (KIND_LISTINGS, MAX_LISTINGS)] {
        let ok = protocol::reply_header(kind, max);
        assert_eq!(protocol::parse_reply_header(ok).unwrap(), (kind, max));
        assert!(protocol::parse_reply_header(protocol::reply_header(kind, max + 1)).is_err());
    }
    assert!(protocol::parse_reply_header(protocol::reply_header(3, 1)).is_err());
}

#[test]
fn the_command_line_is_exact() {
    let pipe = format!("{PIPE_PREFIX}{}", "0123456789abcdef".repeat(2));
    let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        launch::parse_args(&args(&[
            "--pipe",
            &pipe,
            "--parent",
            "42",
            "--scope",
            "C:,winsxs"
        ])),
        Some(HelperArgs {
            pipe: pipe.clone(),
            parent: 42,
            scope: Scope {
                volumes: vec!['C'],
                rules: vec!["winsxs".to_owned()],
            },
        })
    );
    let short = format!("{PIPE_PREFIX}abc");
    let foreign = format!(r"\\server\pipe\spacewise-{}", "0".repeat(32));
    for bad in [
        args(&[]),
        args(&["--pipe", &pipe]),
        args(&["--parent", "42", "--pipe", &pipe]),
        args(&["--pipe", &pipe, "--parent", "42"]),
        args(&["--pipe", &pipe, "--parent", "42", "--scope", ""]),
        args(&["--pipe", &pipe, "--parent", "42", "--scope", "c:"]),
        args(&["--pipe", &pipe, "--parent", "42", "--scope", "C:,"]),
        args(&["--pipe", &pipe, "--parent", "42", "--scope", "user-temp"]),
        args(&["--pipe", &pipe, "--parent", "42", "--scope", "C:", "--rule"]),
        args(&["--pipe", &pipe, "--parent", "x", "--scope", "C:"]),
        args(&["--pipe", &short, "--parent", "42", "--scope", "C:"]),
        args(&["--pipe", &foreign, "--parent", "42", "--scope", "C:"]),
    ] {
        assert_eq!(launch::parse_args(&bad), None, "{bad:?}");
    }
}

#[test]
fn only_the_app_of_the_same_folder_is_trusted() {
    let dir = Path::new(r"C:\Users\usuario\AppData\Local\Spacewise");
    let is = |p: &str| launch::is_app_of(dir, Path::new(p));
    assert!(is(
        r"C:\Users\usuario\AppData\Local\Spacewise\Spacewise.exe"
    ));
    assert!(is(
        r"c:\users\USUARIO\appdata\local\spacewise\spacewise.EXE"
    ));
    assert!(!is(r"C:\Users\usuario\Downloads\Spacewise.exe"));
    assert!(!is(r"C:\Users\usuario\AppData\Local\Spacewise\other.exe"));
    assert!(!is(
        r"C:\Users\usuario\AppData\Local\Spacewise\x\Spacewise.exe"
    ));
}
