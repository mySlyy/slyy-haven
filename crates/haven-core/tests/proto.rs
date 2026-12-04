//! Generated haven.v1 types (B1): behaviour Haven relies on.
use haven_core::json::parse;
use haven_core::proto::{AssistEvent, AssistEventKind, ConfigSetParams};

#[test]
fn required_nullable_must_be_present() {
    // config/set {} must not clear the Slyyd endpoint by accident.
    let absent = ConfigSetParams::from_json(&parse("{}").unwrap()).unwrap_err();
    assert_eq!(absent.path, "ConfigSetParams.slyyd");
    let null = ConfigSetParams::from_json(&parse(r#"{"slyyd":null}"#).unwrap()).unwrap();
    assert_eq!(null.slyyd, None);
    let set = ConfigSetParams::from_json(&parse(r#"{"slyyd":"vm:7443"}"#).unwrap()).unwrap();
    assert_eq!(set.slyyd.as_deref(), Some("vm:7443"));
}

#[test]
fn assist_event_round_trip_keeps_unknown_kinds() {
    let v = parse(r#"{"run_id":"r1","kind":"thinking","text":"x"}"#).unwrap();
    let e = AssistEvent::from_json(&v).unwrap();
    assert_eq!(e.kind, AssistEventKind::Unknown("thinking".into()));
    assert_eq!(AssistEvent::from_json(&e.to_json()).unwrap(), e);
}
