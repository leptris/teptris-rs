use teptris::{loads, loads_with, LoadOptions};

#[test]
fn default_accepts_the_1_1_extensions() {
    assert!(loads(b"s = \"\\e\"\n").is_ok());
    assert!(loads(b"s = \"\\x41\"\n").is_ok());
    assert!(loads(b"t = 07:32\n").is_ok());
    assert!(loads(b"x = { a = 1, }\n").is_ok());
    assert!(loads(b"x = { a = 1,\n  b = 2 }\n").is_ok());
}

#[test]
fn strict_rejects_the_1_1_extensions() {
    let strict = LoadOptions::strict_toml_1_0(true);
    for src in [
        &b"s = \"\\e\"\n"[..],
        &b"s = \"\\x41\"\n"[..],
        &b"t = 07:32\n"[..],
        &b"x = { a = 1, }\n"[..],
        &b"x = { a = 1,\n  b = 2 }\n"[..],
    ] {
        assert!(
            loads_with(src, &strict).is_err(),
            "strict must reject {:?}",
            String::from_utf8_lossy(src)
        );
        assert!(loads(src).is_ok());
    }
}

#[test]
fn strict_accepts_toml_1_0_and_default_is_permissive() {
    let strict = LoadOptions::strict_toml_1_0(true);
    let doc = b"a = 1\ns = \"ok\"\n[t]\nb = 2\n";
    assert_eq!(loads_with(doc, &strict).unwrap(), loads(doc).unwrap());
    assert!(!LoadOptions::default().strict);
    assert!(LoadOptions::strict_toml_1_0(true).strict);
}
