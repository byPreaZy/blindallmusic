mod common;
use common::*;
use reqwest::StatusCode;
use serde_json::json;

async fn wait_round(c: &Client, room_id: i64) -> (i64, i64) {
    for _ in 0..40 {
        let r = c
            .get(&format!("/api/v1/rooms/{room_id}/joined"))
            .await
            .expect_ok("joined");
        let rid = r.json("/round/id").as_i64();
        let tid = r.json("/track/id").as_i64();
        if let (Some(rid), Some(tid)) = (rid, tid) {
            return (rid, tid);
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    panic!("round never started for room {room_id}");
}

async fn buzzer_room(c: &Client) -> (i64, i64) {
    let (room_id, _pl, track_id) = game_fixture(c, &[]).await;
    let r = c
        .put(
            &format!("/api/v1/rooms/{room_id}/options"),
            json!({
                "tracks_by_round": 2,
                "track_duration": 30,
                "pause_between_tracks": 3,
                "pause_between_rounds": 30,
                "is_chat_active": true,
                "is_autostart": true,
                "is_random": false,
                "buzzer_mode": true
            }),
        )
        .await;
    assert!(r.status.is_success(), "options: {} {}", r.status, r.text);
    (room_id, track_id)
}

#[tokio::test]
async fn buzzer_mode_requires_pro() {
    let (owner, _) = Client::register("bz").await;
    let (room_id, _pl, _t) = game_fixture(&owner, &[]).await;
    let r = owner
        .put(
            &format!("/api/v1/rooms/{room_id}/options"),
            json!({
                "tracks_by_round": 2, "track_duration": 30, "pause_between_tracks": 3,
                "pause_between_rounds": 30, "is_chat_active": true, "is_autostart": true,
                "is_random": false, "buzzer_mode": true
            }),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "free user enabling buzzer: {}",
        r.text
    );
}

#[tokio::test]
async fn buzzer_lock_verdict_flow() {
    let admin = Client::admin().await;
    let (room_id, _track_id) = buzzer_room(&admin).await;

    let (p2, _) = Client::register("bp").await;
    visit_room(&p2, room_id).await;
    let (round, track) = wait_round(&admin, room_id).await;

    // typed answers are dead in buzzer mode: the race is the only way in
    let typed = p2
        .post(
            &format!("/api/v1/rounds/{round}/tracks/{track}/check"),
            json!({"text": "E2E Song", "words": [], "currentTime": 5.0}),
        )
        .await;
    assert_eq!(
        typed.json("/good_answers").as_array().map(|a| a.len()),
        Some(0),
        "typed input must score nothing in buzzer mode: {}",
        typed.text
    );

    // first buzz wins, second is locked out
    let b1 = p2.post_empty(&format!("/api/v1/rooms/{room_id}/buzz")).await;
    assert_eq!(b1.status, StatusCode::OK, "first buzz: {}", b1.text);
    let b2 = admin.post_empty(&format!("/api/v1/rooms/{room_id}/buzz")).await;
    assert_eq!(b2.status, StatusCode::CONFLICT, "second buzz must lose");

    // a random player cannot validate, the room controller can
    let v_forbidden = p2
        .post(
            &format!("/api/v1/rooms/{room_id}/buzz/verdict"),
            json!({"correct": true}),
        )
        .await;
    assert!(
        v_forbidden.status == StatusCode::FORBIDDEN || v_forbidden.status == StatusCode::CONFLICT,
        "player verdict must not validate: {}",
        v_forbidden.status
    );
    let v = admin
        .post(
            &format!("/api/v1/rooms/{room_id}/buzz/verdict"),
            json!({"correct": true}),
        )
        .await;
    assert_eq!(v.status, StatusCode::OK, "host verdict: {}", v.text);

    // p2 scored through the verdict (scores settle asynchronously, poll)
    let mut total = 0.0;
    for _ in 0..20 {
        let sc = admin
            .get(&format!("/api/v1/rounds/{round}/scores"))
            .await
            .expect_ok("scores");
        total = sc.json("/scores")[p2.user_id.to_string()]
            .as_f64()
            .unwrap_or(0.0);
        if total > 0.0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    }
    assert!(total > 0.0, "buzz winner must score, got {total}");
}

#[tokio::test]
async fn buzzer_rejection_excludes_and_resumes() {
    let admin = Client::admin().await;
    let (room_id, _track_id) = buzzer_room(&admin).await;

    let (p2, _) = Client::register("br").await;
    visit_room(&p2, room_id).await;
    wait_round(&admin, room_id).await;

    // wrong verdict: buzzer locked out, race reopens for the others
    let b1 = p2.post_empty(&format!("/api/v1/rooms/{room_id}/buzz")).await;
    assert_eq!(b1.status, StatusCode::OK, "first buzz: {}", b1.text);
    let v = admin
        .post(
            &format!("/api/v1/rooms/{room_id}/buzz/verdict"),
            json!({"correct": false}),
        )
        .await;
    assert_eq!(v.status, StatusCode::OK, "reject: {}", v.text);

    let again = p2.post_empty(&format!("/api/v1/rooms/{room_id}/buzz")).await;
    assert_eq!(
        again.status,
        StatusCode::CONFLICT,
        "rejected buzzer must stay locked out of the track"
    );
    let other = admin.post_empty(&format!("/api/v1/rooms/{room_id}/buzz")).await;
    assert_eq!(
        other.status,
        StatusCode::OK,
        "race must reopen for other players: {}",
        other.text
    );
}
