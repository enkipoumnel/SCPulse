use scpulse_audio::PreparedTrack;
use scpulse_core::StreamProtocol;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[tokio::test]
async fn resume_at_five_seconds_requires_a_long_enough_stream() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/silence.mp3", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        // Silent MPEG-1 Layer III frames, 1152 samples per frame at 44.1 kHz.
        let mut frame = [0u8; 417];
        frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
        for count in [100, 250] {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(socket.read_u8().await.unwrap());
            }
            let data = frame.repeat(count);
            let header = format!(
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                data.len()
            );
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(&data).await.unwrap();
        }
    });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let resume = || {
        PreparedTrack::stream_at(
            client.clone(),
            url.clone(),
            StreamProtocol::Progressive,
            "audio/mpeg".into(),
            None,
            5000,
        )
    };
    assert!(matches!(resume().await, Err(e) if e.contains("before resume position")));
    resume().await.unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn cancelling_probe_closes_stalled_download() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/track.mp3", listener.local_addr().unwrap());
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let probe = tokio::spawn(PreparedTrack::stream(
        client,
        url,
        StreamProtocol::Progressive,
        "audio/mpeg".into(),
        None,
    ));
    tokio::time::timeout(Duration::from_secs(3), async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut header = Vec::new();
        while !header.ends_with(b"\r\n\r\n") {
            header.push(socket.read_u8().await.unwrap());
        }
        // Begin a response but never send enough for the decoder to start.
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8192\r\n\r\nID3")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        probe.abort();
        assert!(matches!(probe.await, Err(e) if e.is_cancelled()));
        let mut byte = [0];
        match socket.read(&mut byte).await {
            Ok(0) => {}
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => {}
            result => panic!("expected a closed download: {result:?}"),
        }
    })
    .await
    .expect("cancelled stream left a stalled connection");
}

#[tokio::test]
async fn complete_hls_preview_reports_playlist_length() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/clip.m3u8", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let mut frame = [0u8; 417];
        frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
        let manifest = b"#EXTM3U\n#EXTINF:29.754,\nsilence.mp3\n#EXT-X-ENDLIST\n";
        for data in [manifest.to_vec(), frame.repeat(1139)] {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(socket.read_u8().await.unwrap());
            }
            let header = format!(
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                data.len()
            );
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(&data).await.unwrap();
        }
    });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let track = PreparedTrack::stream(client, url, StreamProtocol::Hls, "audio/mpeg".into(), None)
        .await
        .unwrap();
    assert_eq!(track.playlist_ms, 29_754);
    server.await.unwrap();
}
