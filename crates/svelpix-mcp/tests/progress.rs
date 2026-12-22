use std::time::Duration;

use rmcp::model::{
    CallToolRequest, CallToolRequestParams, ProgressNotificationParam, ServerResult,
};
use rmcp::service::{NotificationContext, PeerRequestOptions};
use rmcp::{ClientHandler, RoleClient, ServiceExt};
use serde_json::json;
use svelpix_codecs::{ChromaSampling, JpegEncodeParams, QuantTables, encode_jpeg, synthetic};
use svelpix_mcp::{McpConfig, SvelpixServer};
use tokio::sync::mpsc;

struct ProgressClient(mpsc::UnboundedSender<ProgressNotificationParam>);

impl ClientHandler for ProgressClient {
    async fn on_progress(
        &self,
        params: ProgressNotificationParam,
        _: NotificationContext<RoleClient>,
    ) {
        let _ = self.0.send(params);
    }
}

#[tokio::test]
async fn optimize_reports_progress_through_completion() {
    tokio::time::timeout(Duration::from_secs(30), async {
        const FILES: u32 = 3;
        let temp = tempfile::tempdir().expect("temp folder");
        let input = temp.path().join("input");
        let output = temp.path().join("output");
        std::fs::create_dir(&input).expect("input folder");
        std::fs::create_dir(&output).expect("output folder");
        let jpeg = encode_jpeg(
            &synthetic::photo_like(64, 48),
            &JpegEncodeParams {
                quality: 95,
                sampling: ChromaSampling { h: 2, v: 2 },
                tables: QuantTables::AnnexK,
                progressive: false,
            },
        )
        .expect("encode fixture");
        for i in 0..FILES {
            std::fs::write(input.join(format!("{i}.jpg")), &jpeg).expect("write fixture");
        }

        let server = SvelpixServer::new(&McpConfig {
            allow_read: vec![input.clone()],
            allow_write: vec![output.clone()],
            history: None,
            ..Default::default()
        })
        .expect("server");
        let (server_io, client_io) = tokio::io::duplex(8192);
        let (tx, mut notifications) = mpsc::unbounded_channel();
        let (server, client) =
            tokio::join!(server.serve(server_io), ProgressClient(tx).serve(client_io));
        let server = server.expect("serve");
        let client = client.expect("connect");
        let args = json!({
            "paths": [input],
            "output_dir": output,
            "wait_seconds": 10
        });
        let params = CallToolRequestParams::new("optimize_images")
            .with_arguments(args.as_object().expect("tool arguments").clone());
        // rmcp writes this request handle's token to _meta.progressToken.
        let handle = client
            .send_cancellable_request(
                CallToolRequest::new(params).into(),
                PeerRequestOptions::default(),
            )
            .await
            .expect("send optimize_images");
        let token = handle.progress_token.clone();
        let ServerResult::CallToolResult(result) =
            handle.await_response().await.expect("tool response")
        else {
            panic!("expected optimize_images result");
        };
        assert_ne!(result.is_error, Some(true), "{result:?}");
        let job = result.structured_content.expect("job status");
        assert_eq!(job["state"], "completed");
        assert_eq!(job["summary"]["discovered"], FILES);
        assert_eq!(job["summary"]["processed"], FILES);

        let total = f64::from(FILES);
        let mut previous = 0.0;
        loop {
            let update = tokio::time::timeout(Duration::from_secs(2), notifications.recv())
                .await
                .expect("expected progress through the final file")
                .expect("progress channel closed");
            assert_eq!(update.progress_token, token);
            assert!((previous..=total).contains(&update.progress), "{update:?}");
            if let Some(reported_total) = update.total {
                assert_eq!(reported_total, total);
                assert_eq!(update.progress, reported_total);
                break;
            }
            previous = update.progress;
        }
        client.cancel().await.expect("disconnect");
        server.waiting().await.expect("server stopped");
    })
    .await
    .expect("MCP progress integration timed out");
}
