use crate::{AudioClient, AudioEvent, audio::AudioDispatcher, audio_service::AudioService};
use eyre::Result;
use std::time::{Duration, Instant};

#[tokio::test]
async fn stream_cancel_during_silence_drains_accepted_batches() -> Result<()> {
    let (client, server) = vox::memory_link_pair(16);
    let service = AudioService {
        command: "fixture".into(),
        registration: "verified".into(),
        spec: vec![],
        run: |_, token, tx| {
            tx.send(AudioEvent::Batch(vec![Ok("A".into()), Err("E".into())]))?;
            let deadline = Instant::now() + Duration::from_secs(4);
            while !token.is_cancelled() {
                eyre::ensure!(Instant::now() < deadline, "cancel not delivered");
                std::thread::sleep(Duration::from_millis(5));
            }
            tx.send(AudioEvent::Batch(vec![Ok("B".into())]))?;
            Ok(())
        },
    };
    let server = tokio::spawn(async move {
        let conn = vox::acceptor_on(server)
            .on_lane(AudioDispatcher::new(service))
            .establish_connection()
            .await
            .unwrap();
        conn.closed().await;
    });
    tokio::time::timeout(Duration::from_secs(8), async {
        let client = vox::initiator_on(client)
            .establish::<AudioClient>()
            .await
            .unwrap();
        assert_eq!(client.describe().await.unwrap(), "verified");
        let (events, mut rx) = vox::channel();
        let (cancel, stop) = vox::channel();
        let request = r#"{"command":"fixture","arguments":{}}"#;
        let call = client.invoke(request.into(), events, stop);
        let read = async {
            let mut seen = vec![];
            while let Some(packet) = rx.recv().await.unwrap() {
                let mut value = None;
                packet.map(|v| value = Some(v));
                match value.unwrap() {
                    AudioEvent::Batch(rows) => {
                        seen.extend(rows);
                        if seen.len() == 2 {
                            cancel.send(true).await.unwrap();
                        }
                    }
                    AudioEvent::Cancelled => return seen,
                    event => panic!("unexpected {event:?}"),
                }
            }
            panic!("missing terminal event")
        };
        let (result, items) = tokio::join!(call, read);
        assert!(result.unwrap());
        assert_eq!(items, vec![Ok("A".into()), Err("E".into()), Ok("B".into())]);
    })
    .await?;
    server.abort();
    Ok(())
}
