use super::*;

#[test]
fn share_context_carries_the_workspace_intent_and_exact_paths() {
    let paths = vec![
        "/home/user/Documents/a b".to_string(),
        "/home/user/c".to_string(),
    ];
    let body = workspaces::encode_offer(&paths, &[]).unwrap();
    assert_eq!(body["intent"], "workspace_share");
    assert_eq!(body["paths"], serde_json::json!(paths));
}
