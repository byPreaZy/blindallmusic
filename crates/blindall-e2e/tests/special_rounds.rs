mod common;
use common::*;
use reqwest::StatusCode;
use serde_json::json;

fn options_payload(special: bool) -> serde_json::Value {
    json!({
        "tracks_by_round": 2, "track_duration": 30, "pause_between_tracks": 3,
        "pause_between_rounds": 30, "is_chat_active": true, "is_autostart": true,
        "is_random": false, "special_rounds": special
    })
}

async fn live_state(c: &Client, room_id: i64) -> serde_json::Value {
    let r = c
        .get(&format!("/api/v1/rooms/{room_id}/live-state"))
        .await
        .expect_ok("live-state");
    serde_json::from_str(&r.text).unwrap()
}

#[tokio::test]
async fn special_rounds_requires_pro() {
    let (owner, _) = Client::register("sr").await;
    let (room_id, _pl, _t) = game_fixture(&owner, &[]).await;
    let r = owner
        .put(
            &format!("/api/v1/rooms/{room_id}/options"),
            options_payload(true),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "free user enabling special rounds: {}",
        r.text
    );
}

#[tokio::test]
async fn special_rounds_option_roundtrip() {
    let admin = Client::admin().await;
    let (room_id, _pl, _t) = game_fixture(&admin, &[]).await;
    let r = admin
        .put(
            &format!("/api/v1/rooms/{room_id}/options"),
            options_payload(true),
        )
        .await;
    assert!(r.status.is_success(), "options: {} {}", r.status, r.text);

    let edit = admin
        .get(&format!("/api/v1/rooms/{room_id}/edit"))
        .await
        .expect_ok("edit");
    assert_eq!(edit.json("/room/special_rounds").as_bool(), Some(true));

    let ls = live_state(&admin, room_id).await;
    assert_eq!(ls["special_rounds"].as_bool(), Some(true));
    assert!(ls["session_standings"].is_array());
    assert_eq!(ls["podium_visible"].as_bool(), Some(false));
}

#[tokio::test]
async fn podium_toggle_requires_control() {
    let admin = Client::admin().await;
    let (room_id, _pl, _t) = game_fixture(&admin, &[]).await;

    let (outsider, _) = Client::register("so").await;
    visit_room(&outsider, room_id).await;
    let r = outsider
        .post(
            &format!("/api/v1/rooms/{room_id}/podium"),
            json!({"visible": true}),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "outsider: {}", r.text);
}

#[tokio::test]
async fn podium_toggle_shows_in_live_state() {
    let admin = Client::admin().await;
    let (room_id, _pl, _t) = game_fixture(&admin, &[]).await;

    let r = admin
        .post(
            &format!("/api/v1/rooms/{room_id}/podium"),
            json!({"visible": true}),
        )
        .await;
    assert!(r.status.is_success(), "podium on: {} {}", r.status, r.text);

    let mut visible = false;
    for _ in 0..20 {
        let ls = live_state(&admin, room_id).await;
        if ls["podium_visible"].as_bool() == Some(true) {
            visible = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    assert!(visible, "podium_visible never showed up in live-state");

    let r = admin
        .post(
            &format!("/api/v1/rooms/{room_id}/podium"),
            json!({"visible": false}),
        )
        .await;
    assert!(r.status.is_success(), "podium off: {} {}", r.status, r.text);
    for _ in 0..20 {
        let ls = live_state(&admin, room_id).await;
        if ls["podium_visible"].as_bool() == Some(false) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    panic!("podium_visible never cleared in live-state");
}
