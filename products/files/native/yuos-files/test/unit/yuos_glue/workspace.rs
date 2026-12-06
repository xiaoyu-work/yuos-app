use super::*;

#[test]
fn share_context_carries_the_workspace_intent_and_exact_paths() {
    let paths = vec![
        "/home/user/Documents/a b".to_string(),
        "/home/user/c".to_string(),
    ];
    let context = ask_yu::serialize_context(&ShareContext {
        intent: "workspace_share",
        paths: &paths,
    })
    .unwrap();
    let value: serde_json::Value = serde_json::from_str(&context).unwrap();
    assert_eq!(value["app"], "yuos-files");
    assert_eq!(value["intent"], "workspace_share");
    assert_eq!(value["paths"], serde_json::json!(paths));
}
