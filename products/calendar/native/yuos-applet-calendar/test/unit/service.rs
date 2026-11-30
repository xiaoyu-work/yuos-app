use super::*;

#[test]
fn sdk_event_preserves_every_original_presentation_field() {
    let raw = serde_json::json!({
        "id": "event-1",
        "title": "Review",
        "start": "2026-09-09",
        "end": "2026-09-10",
        "location": "Office",
    });
    let event = parse_event(&raw).unwrap();
    assert_eq!(
        event,
        CalendarEvent {
            id: "event-1".into(),
            title: "Review".into(),
            start: "2026-09-09".into(),
            end: Some("2026-09-10".into()),
            location: "Office".into(),
        }
    );
    assert_eq!(event_to_value(&event), raw);
}
