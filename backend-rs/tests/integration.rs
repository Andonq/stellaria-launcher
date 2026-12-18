use std::io::Write;
use std::net::SocketAddr;

use axum::routing::get;
use axum::Router;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use reqwest::{multipart, Client};
use rsa::pkcs1v15::{Signature, VerifyingKey};
use rsa::pkcs8::DecodePublicKey;
use rsa::PublicKey;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use signature::Verifier;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use stellaria_backend::config::ServerConfig;
use stellaria_backend::{build_router, AppState};
use stellaria_launcher::api_client::StellariaApiClient;
use stellaria_launcher::lan_tunnel::{LanGuestTunnel, LanHostTunnel};
use stellaria_launcher::mc_engine::modpack::sync_modpack;

async fn spawn_backend() -> (String, TempDir, tokio::task::JoinHandle<()>) {
    // 2048-bit RSA keeps ephemeral test server keygen fast while verifying real PKCS#1 v1.5 signatures
    std::env::set_var("STELLARIA_RSA_BITS", "2048");
    let tmp = TempDir::new().expect("tempdir");
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local_addr");
    let base_url = format!("http://{addr}");

    let mut cfg = ServerConfig::default();
    cfg.public_url = base_url.clone();
    let state = AppState::init_with_data_dir(cfg, tmp.path().to_path_buf(), None).expect("init state");
    let app = build_router(state);
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (base_url, tmp, handle)
}

fn make_png(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..(width * height) {
        raw.extend_from_slice(&rgba);
    }
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    image::ImageEncoder::write_image(encoder, &raw, width, height, image::ExtendedColorType::Rgba8)
        .expect("encode png");
    out
}

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default();
        for (path, data) in entries {
            zw.start_file(path, opts).expect("start file");
            zw.write_all(data).expect("write zip");
        }
        zw.finish().expect("finish zip");
    }
    buf.into_inner()
}

#[tokio::test]
async fn yggdrasil_and_textures_flow() {
    let (base_url, _tmp, server_task) = spawn_backend().await;
    let client = Client::new();

    // 1. Health endpoint
    let health: Value = client
        .get(format!("{base_url}/api/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["status"], "ok");
    assert_eq!(health["require_invite"], true);

    // 2. Invite-gated registration
    let r_no_inv = client
        .post(format!("{base_url}/api/auth/register"))
        .json(&json!({ "username": "NoInviteUser", "password": "secret123" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r_no_inv.status().as_u16(), 400);

    let r_reg = client
        .post(format!("{base_url}/api/auth/register"))
        .json(&json!({
            "username": "SpaceSteve",
            "password": "secret123",
            "invite_code": "STELLARIA-START"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r_reg.status().as_u16(), 200);
    let reg_json: Value = r_reg.json().await.unwrap();
    let token = reg_json["access_token"].as_str().unwrap().to_string();
    assert_eq!(reg_json["user"]["username"], "SpaceSteve");

    // 3. Skin upload (64x64 slim) + cape validation (64x64 invalid, 64x32 valid)
    let skin_png = make_png(64, 64, [0x3b, 0xe2, 0xf5, 0xff]);
    let form_skin = multipart::Form::new()
        .text("model", "slim")
        .part(
            "file",
            multipart::Part::bytes(skin_png.clone())
                .file_name("skin.png")
                .mime_str("image/png")
                .unwrap(),
        );
    let r_skin = client
        .post(format!("{base_url}/api/skins/upload"))
        .bearer_auth(&token)
        .multipart(form_skin)
        .send()
        .await
        .unwrap();
    assert_eq!(r_skin.status().as_u16(), 200);
    let skin_user: Value = r_skin.json().await.unwrap();
    assert_eq!(skin_user["user"]["skin_model"], "slim");
    let skin_url = skin_user["user"]["skin_url"].as_str().unwrap().to_string();

    let r_bad_cape = client
        .post(format!("{base_url}/api/capes/upload"))
        .bearer_auth(&token)
        .multipart(
            multipart::Form::new().part(
                "file",
                multipart::Part::bytes(make_png(64, 64, [255, 0, 0, 255]))
                    .file_name("bad_cape.png")
                    .mime_str("image/png")
                    .unwrap(),
            ),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(r_bad_cape.status().as_u16(), 400);

    let cape_png = make_png(64, 32, [0x9f, 0x70, 0xff, 0xff]);
    let r_good_cape = client
        .post(format!("{base_url}/api/capes/upload"))
        .bearer_auth(&token)
        .multipart(
            multipart::Form::new().part(
                "file",
                multipart::Part::bytes(cape_png.clone())
                    .file_name("cape.png")
                    .mime_str("image/png")
                    .unwrap(),
            ),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(r_good_cape.status().as_u16(), 200);

    let r_tex = client
        .get(format!("{base_url}{skin_url}"))
        .send()
        .await
        .unwrap();
    assert_eq!(r_tex.status().as_u16(), 200);
    assert_eq!(r_tex.bytes().await.unwrap().as_ref(), skin_png.as_slice());

    // 4. Yggdrasil root + auth + session join/hasJoined + RSA PKCS#1 v1.5 SHA-1 signature check
    let ygg_root: Value = client
        .get(format!("{base_url}/api/yggdrasil"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let pub_pem = ygg_root["signaturePublickey"].as_str().unwrap();

    let ygg_auth: Value = client
        .post(format!("{base_url}/api/yggdrasil/authserver/authenticate"))
        .json(&json!({ "username": "SpaceSteve", "password": "secret123" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let ygg_at = ygg_auth["accessToken"].as_str().unwrap().to_string();
    let ygg_ct = ygg_auth["clientToken"].as_str().unwrap().to_string();
    let profile_id = ygg_auth["selectedProfile"]["id"].as_str().unwrap().to_string();

    let r_val = client
        .post(format!("{base_url}/api/yggdrasil/authserver/validate"))
        .json(&json!({ "accessToken": ygg_at, "clientToken": ygg_ct }))
        .send()
        .await
        .unwrap();
    assert_eq!(r_val.status().as_u16(), 204);

    let server_id = "testserverhash1234";
    let r_join = client
        .post(format!("{base_url}/api/yggdrasil/sessionserver/session/minecraft/join"))
        .json(&json!({
            "accessToken": ygg_at,
            "selectedProfile": profile_id,
            "serverId": server_id,
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r_join.status().as_u16(), 204);

    let r_hj = client
        .get(format!(
            "{base_url}/api/yggdrasil/sessionserver/session/minecraft/hasJoined"
        ))
        .query(&[("username", "SpaceSteve"), ("serverId", server_id)])
        .send()
        .await
        .unwrap();
    assert_eq!(r_hj.status().as_u16(), 200);
    let hj: Value = r_hj.json().await.unwrap();
    let prop = &hj["properties"][0];
    assert_eq!(prop["name"], "textures");
    let value_b64 = prop["value"].as_str().unwrap();
    let sig_b64 = prop["signature"].as_str().unwrap();

    // Decode textures JSON
    let decoded = STANDARD.decode(value_b64).unwrap();
    let textures_payload: Value = serde_json::from_slice(&decoded).unwrap();
    assert_eq!(textures_payload["profileName"], "SpaceSteve");
    assert_eq!(
        textures_payload["textures"]["SKIN"]["metadata"]["model"],
        "slim"
    );
    assert!(textures_payload["textures"]["CAPE"]["url"]
        .as_str()
        .unwrap()
        .contains("/textures/"));

    // Verify RSA signature with VerifyingKey<Sha1>
    let pub_key = PublicKey::from_public_key_pem(pub_pem).expect("parse SPKI PEM");
    let verifying_key = VerifyingKey::<Sha1>::new(pub_key);
    let sig_bytes = STANDARD.decode(sig_b64).unwrap();
    let sig = Signature::try_from(sig_bytes.as_slice()).unwrap();
    verifying_key
        .verify(value_b64.as_bytes(), &sig)
        .expect("RSA SHA-1 signature must verify");

    server_task.abort();
}

#[tokio::test]
async fn modpacks_zip_mrpack_and_incremental_sync() {
    let launcher_tmp = TempDir::new().expect("launcher tempdir");
    std::env::set_var("STELLARIA_LAUNCHER_DATA_DIR", launcher_tmp.path());

    let (base_url, _tmp, server_task) = spawn_backend().await;
    let client = Client::new();

    // 1. Admin login
    let r_adm = client
        .post(format!("{base_url}/api/admin/login"))
        .json(&json!({ "username": "admin", "password": "stellaria" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r_adm.status().as_u16(), 200);
    let adm_json: Value = r_adm.json().await.unwrap();
    let adm_token = adm_json["access_token"].as_str().unwrap().to_string();

    // 2. Create custom pack + upload/get/delete icon
    let r_create = client
        .post(format!("{base_url}/api/admin/modpacks"))
        .bearer_auth(&adm_token)
        .json(&json!({
            "slug": "cosmos-pack",
            "name": "Cosmos Pack",
            "mc_version": "1.20.1",
            "loader": "fabric",
            "is_published": true
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r_create.status().as_u16(), 200);
    let pack_json: Value = r_create.json().await.unwrap();
    let pack_id = pack_json["modpack"]["id"].as_str().unwrap().to_string();

    let icon_png = make_png(32, 32, [0xfd, 0xe0, 0x47, 0xff]);
    let r_up_icon = client
        .post(format!("{base_url}/api/admin/modpacks/{pack_id}/icon"))
        .bearer_auth(&adm_token)
        .multipart(
            multipart::Form::new().part(
                "file",
                multipart::Part::bytes(icon_png)
                    .file_name("icon.png")
                    .mime_str("image/png")
                    .unwrap(),
            ),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(r_up_icon.status().as_u16(), 200);
    assert_eq!(
        client
            .get(format!("{base_url}/api/modpacks/{pack_id}/icon"))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        200
    );
    assert_eq!(
        client
            .delete(format!("{base_url}/api/admin/modpacks/{pack_id}/icon"))
            .bearer_auth(&adm_token)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        200
    );

    // 3. Upload ZIP wrapped in a single folder -> prefix should be stripped automatically
    let zip_bytes = make_zip(&[
        ("WrappedFolder/mods/example.jar", b"mod-jar-v1"),
        ("WrappedFolder/config/settings.toml", b"enabled = true\n"),
    ]);
    let r_zip = client
        .post(format!("{base_url}/api/admin/modpacks/{pack_id}/upload-zip"))
        .bearer_auth(&adm_token)
        .multipart(
            multipart::Form::new()
                .text("replace", "true")
                .part(
                    "file",
                    multipart::Part::bytes(zip_bytes)
                        .file_name("pack.zip")
                        .mime_str("application/zip")
                        .unwrap(),
                ),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(r_zip.status().as_u16(), 200);
    let zip_res: Value = r_zip.json().await.unwrap();
    assert_eq!(zip_res["extracted_count"], 2);

    // 4. Register player & run real launcher sync_modpack
    let r_reg = client
        .post(format!("{base_url}/api/auth/register"))
        .json(&json!({
            "username": "SyncTester",
            "password": "pw1234",
            "invite_code": "STELLARIA-START"
        }))
        .send()
        .await
        .unwrap();
    let player_token = r_reg.json::<Value>().await.unwrap()["access_token"]
        .as_str()
        .unwrap()
        .to_string();

    let api = StellariaApiClient::new(&base_url, &player_token);
    let sync1 = sync_modpack(&api, &pack_id, None).await.unwrap();
    assert_eq!(sync1.downloaded_count, 2);
    assert_eq!(
        std::fs::read(sync1.instance_dir.join("mods/example.jar")).unwrap(),
        b"mod-jar-v1"
    );

    // Add player save -> must never be removed by sync updates
    std::fs::create_dir_all(sync1.instance_dir.join("saves/world")).unwrap();
    std::fs::write(
        sync1.instance_dir.join("saves/world/level.dat"),
        b"KEEP_MY_WORLD",
    )
    .unwrap();

    // Repeat sync with no changes -> 0 downloads
    let sync_repeat = sync_modpack(&api, &pack_id, None).await.unwrap();
    assert_eq!(sync_repeat.downloaded_count, 0);

    // Path traversal rejection
    let r_trav = client
        .get(format!("{base_url}/api/modpacks/{pack_id}/files/..%2F..%2Fsecret"))
        .bearer_auth(&player_token)
        .send()
        .await
        .unwrap();
    assert!(r_trav.status().as_u16() == 400 || r_trav.status().as_u16() == 404);

    // Update pack: delete example.jar and upload .mrpack pointing to local mock CDN
    let cdn_bytes = b"cdn-fabric-mod-v2".to_vec();
    let cdn_sha1 = hex::encode(Sha1::digest(&cdn_bytes));
    let cdn_len = cdn_bytes.len();
    let cdn_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let cdn_addr = cdn_listener.local_addr().unwrap();
    let cdn_router = Router::new().route(
        "/mod2.jar",
        get(move || {
            let data = cdn_bytes.clone();
            async move { data }
        }),
    );
    let cdn_task = tokio::spawn(async move {
        let _ = axum::serve(cdn_listener, cdn_router).await;
    });

    let mr_index = json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": "2.0.0",
        "name": "MR Test",
        "dependencies": { "minecraft": "1.20.1", "fabric-loader": "0.15.11" },
        "files": [{
            "path": "mods/mod2.jar",
            "hashes": { "sha1": cdn_sha1 },
            "env": { "client": "required" },
            "downloads": [format!("http://{cdn_addr}/mod2.jar")],
            "fileSize": cdn_len
        }]
    });
    let mr_bytes = make_zip(&[
        ("modrinth.index.json", mr_index.to_string().as_bytes()),
        ("overrides/config/mr.cfg", b"v=2\n"),
    ]);
    let r_mr = client
        .post(format!("{base_url}/api/admin/modpacks/{pack_id}/upload-zip"))
        .bearer_auth(&adm_token)
        .multipart(
            multipart::Form::new()
                .text("replace", "true")
                .part(
                    "file",
                    multipart::Part::bytes(mr_bytes)
                        .file_name("pack.mrpack")
                        .mime_str("application/zip")
                        .unwrap(),
                ),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(r_mr.status().as_u16(), 200);

    let sync2 = sync_modpack(&api, &pack_id, None).await.unwrap();
    assert!(!sync2.instance_dir.join("mods/example.jar").exists());
    assert_eq!(
        std::fs::read(sync2.instance_dir.join("mods/mod2.jar")).unwrap(),
        b"cdn-fabric-mod-v2"
    );
    assert_eq!(
        std::fs::read(sync2.instance_dir.join("config/mr.cfg")).unwrap(),
        b"v=2\n"
    );
    assert_eq!(
        std::fs::read(sync2.instance_dir.join("saves/world/level.dat")).unwrap(),
        b"KEEP_MY_WORLD"
    );

    cdn_task.abort();
    server_task.abort();
}

#[tokio::test]
async fn lan_websocket_relay_concurrent_guests() {
    let (base_url, _tmp, server_task) = spawn_backend().await;
    let client = Client::new();

    // Register host + two guests
    let mut tokens = Vec::new();
    for uname in ["LanHost", "LanGuest1", "LanGuest2"] {
        let res: Value = client
            .post(format!("{base_url}/api/auth/register"))
            .json(&json!({
                "username": uname,
                "password": "pw1234",
                "invite_code": "STELLARIA-START"
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        tokens.push(res["access_token"].as_str().unwrap().to_string());
    }

    // Create room
    let room_res: Value = client
        .post(format!("{base_url}/api/rooms"))
        .bearer_auth(&tokens[0])
        .json(&json!({ "name": "Orbital World", "max_players": 4 }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let room_id = room_res["room"]["room_id"].as_str().unwrap().to_string();

    // Local TCP echo server mimicking Minecraft LAN server
    let echo_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let echo_port = echo_listener.local_addr().unwrap().port();
    let echo_task = tokio::spawn(async move {
        while let Ok((mut sock, _)) = echo_listener.accept().await {
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                while let Ok(n) = sock.read(&mut buf).await {
                    if n == 0 || sock.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            });
        }
    });

    // Connect host tunnel
    let mut host_tunnel = LanHostTunnel::new(&base_url, &room_id, &tokens[0], echo_port);
    host_tunnel.start().await.expect("host tunnel start");

    // Verify room is visible once host connects
    let mut active_rooms = Vec::new();
    for _ in 0..20 {
        let list: Value = client
            .get(format!("{base_url}/api/rooms"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        active_rooms = list["rooms"].as_array().unwrap().clone();
        if !active_rooms.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert_eq!(active_rooms.len(), 1);

    // Connect 2 guests concurrently and echo 32 KB payloads through the WS multiplex relay
    let mut guest1 = LanGuestTunnel::new(&base_url, &room_id, &tokens[1]).with_broadcast(false);
    let mut guest2 = LanGuestTunnel::new(&base_url, &room_id, &tokens[2]).with_broadcast(false);
    let g1_port = guest1.start().await.expect("guest1 start");
    let g2_port = guest2.start().await.expect("guest2 start");

    let send_and_verify = |port: u16, seed: u8| async move {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let payload: Vec<u8> = (0..32768).map(|i| seed.wrapping_add(i as u8)).collect();
        s.write_all(&payload).await.unwrap();
        let mut recv = vec![0u8; payload.len()];
        s.read_exact(&mut recv).await.unwrap();
        assert_eq!(recv, payload);
    };

    tokio::join!(send_and_verify(g1_port, 17), send_and_verify(g2_port, 93));

    guest1.stop().await;
    guest2.stop().await;
    host_tunnel.stop().await;
    echo_task.abort();
    server_task.abort();
}

#[tokio::test]
async fn chunked_zip_upload_retry_job_polling_and_manifest_cache() {
    let (base_url, tmp, server_task) = spawn_backend().await;
    let client = Client::new();

    let adm_json: Value = client
        .post(format!("{base_url}/api/admin/login"))
        .json(&json!({ "username": "admin", "password": "stellaria" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let adm_token = adm_json["access_token"].as_str().unwrap().to_string();

    let pack_json: Value = client
        .post(format!("{base_url}/api/admin/modpacks"))
        .bearer_auth(&adm_token)
        .json(&json!({
            "slug": "chunked-pack",
            "name": "Chunked Pack",
            "mc_version": "1.20.1",
            "loader": "forge",
            "is_published": true
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let pack_id = pack_json["modpack"]["id"].as_str().unwrap().to_string();

    let jar_payload: Vec<u8> = (0..16384).map(|i| (i % 251) as u8).collect();
    let zip_bytes = make_zip(&[
        ("mods/chunked.jar", &jar_payload),
        ("config/main.toml", b"difficulty = 2\n"),
    ]);

    let init_res: Value = client
        .post(format!("{base_url}/api/admin/modpacks/{pack_id}/upload-zip/init"))
        .bearer_auth(&adm_token)
        .json(&json!({
            "filename": "LOTA.zip",
            "total_size": zip_bytes.len(),
            "replace": true
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let upload_id = init_res["upload_id"].as_str().unwrap().to_string();

    let split1 = zip_bytes.len() / 3;
    let split2 = (zip_bytes.len() * 2) / 3;
    let chunks = [
        (0usize, &zip_bytes[..split1]),
        (0usize, &zip_bytes[..split1]), // idempotent retry of chunk 0
        (split1, &zip_bytes[split1..split2]),
        (split2, &zip_bytes[split2..]),
    ];

    for (offset, slice) in chunks {
        let r = client
            .put(format!(
                "{base_url}/api/admin/modpacks/{pack_id}/upload-zip/{upload_id}/chunk?offset={offset}"
            ))
            .bearer_auth(&adm_token)
            .body(slice.to_vec())
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
    }

    let comp_res: Value = client
        .post(format!(
            "{base_url}/api/admin/modpacks/{pack_id}/upload-zip/{upload_id}/complete"
        ))
        .bearer_auth(&adm_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let job_id = comp_res["job_id"].as_str().unwrap().to_string();

    let mut job_done: Option<Value> = None;
    for _ in 0..50 {
        let job: Value = client
            .get(format!(
                "{base_url}/api/admin/modpacks/{pack_id}/upload-zip/jobs/{job_id}"
            ))
            .bearer_auth(&adm_token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if job["status"] == "done" {
            job_done = Some(job);
            break;
        }
        assert_ne!(job["status"], "error", "job failed: {job}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let job = job_done.expect("chunked upload job should complete");
    assert_eq!(job["extracted_count"], 2);
    assert_eq!(job["modpack"]["revision"], 2);

    // Manifest cache file must be populated on disk
    let cache_path = tmp
        .path()
        .join("modpacks")
        .join(&pack_id)
        .join("local_manifest_cache.json");
    assert!(cache_path.is_file(), "local_manifest_cache.json missing");

    // Streaming file download must include Content-Length and exact bytes
    let dl = client
        .get(format!(
            "{base_url}/api/modpacks/{pack_id}/files/mods/chunked.jar"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(dl.status().as_u16(), 200);
    assert_eq!(
        dl.headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok()),
        Some(jar_payload.len().to_string().as_str())
    );
    assert_eq!(dl.bytes().await.unwrap().as_ref(), jar_payload.as_slice());

    server_task.abort();
}

#[tokio::test]
async fn nested_instance_and_flat_jar_zip_extraction() {
    let (base_url, _tmp, server_task) = spawn_backend().await;
    let client = Client::new();

    let adm_json: Value = client
        .post(format!("{base_url}/api/admin/login"))
        .json(&json!({ "username": "admin", "password": "stellaria" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let adm_token = adm_json["access_token"].as_str().unwrap().to_string();

    let pack_json: Value = client
        .post(format!("{base_url}/api/admin/modpacks"))
        .bearer_auth(&adm_token)
        .json(&json!({
            "slug": "nested-pack",
            "name": "Nested Pack",
            "mc_version": "1.20.1",
            "loader": "forge",
            "is_published": true
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let pack_id = pack_json["modpack"]["id"].as_str().unwrap().to_string();

    // 1. Two-level wrapper (LOTA/.minecraft/...) + sibling instance.cfg + __MACOSX junk
    let nested_zip = make_zip(&[
        ("LOTA/.minecraft/mods/a.jar", b"mod-a"),
        ("LOTA/.minecraft/config/a.toml", b"flag = true\n"),
        ("LOTA/instance.cfg", b"name=LOTA\n"),
        ("LOTA/__MACOSX/._a.jar", b"junk"),
    ]);
    let r1 = client
        .post(format!("{base_url}/api/admin/modpacks/{pack_id}/upload-zip"))
        .bearer_auth(&adm_token)
        .multipart(
            multipart::Form::new()
                .text("replace", "true")
                .part(
                    "file",
                    multipart::Part::bytes(nested_zip)
                        .file_name("LOTA.zip")
                        .mime_str("application/zip")
                        .unwrap(),
                ),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(r1.status().as_u16(), 200);
    let r1_json: Value = r1.json().await.unwrap();
    assert_eq!(r1_json["extracted_count"], 2);

    let mf1: Value = client
        .get(format!("{base_url}/api/modpacks/{pack_id}/manifest"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let paths1: Vec<&str> = mf1["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths1, vec!["config/a.toml", "mods/a.jar"]);

    // 2. Flat folder of .jar mods (LOTA/some_mod.jar) with replace=true
    let flat_zip = make_zip(&[
        ("LOTA/some_mod.jar", b"flat-mod"),
        ("LOTA/README.txt", b"notes"),
    ]);
    let r2 = client
        .post(format!("{base_url}/api/admin/modpacks/{pack_id}/upload-zip"))
        .bearer_auth(&adm_token)
        .multipart(
            multipart::Form::new()
                .text("replace", "true")
                .part(
                    "file",
                    multipart::Part::bytes(flat_zip)
                        .file_name("LOTA-mods.zip")
                        .mime_str("application/zip")
                        .unwrap(),
                ),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(r2.status().as_u16(), 200);
    let r2_json: Value = r2.json().await.unwrap();
    assert_eq!(r2_json["extracted_count"], 1);

    let mf2: Value = client
        .get(format!("{base_url}/api/modpacks/{pack_id}/manifest"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let paths2: Vec<&str> = mf2["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths2, vec!["mods/some_mod.jar"]);

    server_task.abort();
}
