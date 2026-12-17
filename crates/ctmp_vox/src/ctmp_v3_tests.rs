use crate::{CtmpClient, CtmpService, CtmpServiceDispatcher, Rx, Tx, dispatch};
use cloud_terrastodon_ctmp::{
    Command, Contract, CtmpCallRequest, CtmpControlMessage as Control, CtmpStreamEvent as Event,
    ModDescriptor, Output, Thing,
};
use eyre::Result;
use std::time::Duration;
#[derive(Clone)]
struct Fixture;
impl CtmpService for Fixture {
    async fn describe(&self) -> String {
        "verified".into()
    }
    async fn invoke(
        &self,
        request: CtmpCallRequest,
        events: Tx<Event>,
        control: Rx<Control>,
    ) -> bool {
        let mut cmd = Command::new("fixture", &[]);
        cmd.supports_pause = true;
        cmd.controls.insert("gain".into(), "core::bool".into());
        cmd.contract = Some(Contract {
            input: "core::bool".into(),
            output: Output::Stream("core::bool".into()),
            effects: vec![],
        });
        let d = ModDescriptor {
            id: "fixture".into(),
            commands: vec![cmd],
            things: [("core::bool".into(), Thing::Scalar("bool".into()))].into(),
        };
        dispatch(&d, request, events, control, async |_, tx, mut controls| {
            tx.send(Event::Item(Ok("true".into()))).await?;
            assert_eq!(controls.recv().await, Some(Control::Pause));
            assert!(
                matches!(controls.recv().await,Some(Control::Command{name,..}) if name=="gain")
            );
            assert_eq!(controls.recv().await, Some(Control::Resume));
            assert!(matches!(
                controls.recv().await,
                Some(Control::Cancel { .. })
            ));
            tx.send(Event::Item(Ok("false".into()))).await?;
            Ok(None)
        })
        .await
    }
}
#[tokio::test]
async fn drains_on_cancel() -> Result<()> {
    let (client, server) = vox::memory_link_pair(16);
    let server = tokio::spawn(async move {
        let conn = vox::acceptor_on(server)
            .on_lane(CtmpServiceDispatcher::new(Fixture))
            .establish_connection()
            .await
            .unwrap();
        conn.closed().await;
    });
    tokio::time::timeout(Duration::from_secs(8), async {
        let client = vox::initiator_on(client)
            .establish::<CtmpClient>()
            .await
            .unwrap();
        assert_eq!(client.describe().await.unwrap(), "verified");
        let (events, mut rx) = vox::channel();
        let (cancel, stop) = vox::channel();
        let request = CtmpCallRequest {
            command_path: vec!["fixture".into()],
            arguments_json: "true".into(),
            pipeline_input_json: None,
            streaming: true,
        };
        let call = client.invoke(request, events, stop);
        let read = async {
            let mut seen = vec![];
            while let Some(packet) = rx.recv().await.unwrap() {
                let mut value = None;
                packet.map(|v| value = Some(v));
                match value.unwrap() {
                    Event::Item(Ok(rows)) => {
                        seen.push(rows);
                        if seen.len() == 1 {
                            cancel.send(Control::Pause).await.unwrap();
                            cancel
                                .send(Control::Command {
                                    name: "gain".into(),
                                    arguments_json: "false".into(),
                                })
                                .await
                                .unwrap();
                            cancel.send(Control::Resume).await.unwrap();
                            cancel.send(Control::Cancel { reason: None }).await.unwrap();
                        }
                    }
                    Event::Cancelled { .. } => return seen,
                    event => panic!("unexpected {event:?}"),
                }
            }
            panic!("missing terminal event")
        };
        let (result, items) = tokio::join!(call, read);
        assert!(result.unwrap());
        assert_eq!(items, vec!["true", "false"]);
    })
    .await?;
    server.abort();
    Ok(())
}
