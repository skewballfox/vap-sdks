//! Contracts that cannot work are refused when they are compiled, with a message that names the field or method.

use coap_calls_build::{Builder, Containers};

fn compile(name: &str, containers: Containers, body: &str) -> Result<(), String> {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let head = "syntax = \"proto3\";\npackage t;\nimport \"buf/validate/validate.proto\";\nimport \"calls/v1alpha1/delivery.proto\";\n";
    std::fs::write(dir.join("t.proto"), format!("{head}{body}")).unwrap();
    Builder::new(containers).include(&dir).compile(&["t.proto"], dir.join("t.rs")).map_err(|e| e.to_string())
}

#[test]
fn every_field_needs_a_size_without_a_heap() {
    let m = "message M { string a = 1; repeated uint32 b = 2; bytes c = 3; map<uint32, uint32> d = 4;
        string characters = 5 [(buf.validate.field).string.max_len = 9]; uint32 fine = 6; M2 also_fine = 7; }
        message M2 { bytes x = 1 [(buf.validate.field).bytes.len = 16]; }";
    let e = compile("sizes", Containers::Heapless, m).unwrap_err();
    for f in [".t.M.a:", ".t.M.b:", ".t.M.c:", ".t.M.d:", ".t.M.characters:"] {
        assert!(e.contains(f), "{f} is not in {e}");
    }
    assert_eq!(e.lines().count(), 5, "{e}");
    compile("sizes-alloc", Containers::Alloc, m).unwrap();
}

#[test]
fn options_must_fit_the_method() {
    let service = |options: &str, up: &str| {
        format!("message M {{}} service S {{ rpc Go({up} M) returns (M) {{ option {options}; }} }}")
    };
    let live = "(calls.v1alpha1.request_delivery) = DELIVERY_LIVE";
    let twice = "idempotency_level = IDEMPOTENT";
    compile("live", Containers::Heapless, &service(live, "stream")).unwrap();
    compile("twice", Containers::Heapless, &service(twice, "")).unwrap();
    for (name, options, up) in [("not-live", live, ""), ("not-twice", twice, "stream")] {
        let e = compile(name, Containers::Heapless, &service(options, up)).unwrap_err();
        assert!(e.contains("/t.S/Go"), "{e}");
    }
}
