use crate::file_open_target::FileOpenTarget;
use crate::substring_command::SubstringCommand;
use crate::*;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::DisclosurePolicy;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use eyre::Result;
use std::fs;
use std::sync::Arc;
use teamy_cancellation::CancellationToken;

#[test]
fn shell_hints_and_help() -> Result<()> {
    for (s, hint) in [
        ("open relative", "tutor files"),
        ("cat", "tutor files"),
        ("ls", "tutor files"),
        ("grep", "tutor search"),
    ] {
        let e = s.parse::<CloudTerrastodonShellExpression>().err().unwrap();
        assert!(format!("{e:#}").contains(hint), "{e:#}");
    }
    let expression = "tutor --help".parse::<CloudTerrastodonShellExpression>()?;
    assert_eq!(expression.single_stage()?.command, "help");
    CancellationToken::new().with_scope(|scope| {
        let output = crate::help_command::HelpCommand {
            command: vec!["tutor".into()],
            short: false,
            text: true,
        }
        .invoke(&scope)?;
        let text = output.peek_facet().unwrap().get::<String>()?;
        for topic in [
            "shell",
            "pipes",
            "core-commands",
            "context-rewriting",
            "files",
            "search",
            "capabilities",
            "azure",
            "notebooks",
        ] {
            assert!(text.contains(topic), "{text}");
        }
        Ok(())
    })
}
#[test]
fn changed_target_and_policy_writes_fail_closed() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("decision-log.ndjson");
    fs::write(&path, "before")?;
    let target = FileOpenTarget::pin(&path, FileOpenMode::Write)?;
    assert!(target.open(dir.path()).is_err());
    fs::rename(&path, dir.path().join("old"))?;
    fs::write(&path, "after")?;
    assert!(target.open(&dir.path().join("other")).is_err());
    assert_eq!(fs::read_to_string(path)?, "after");
    Ok(())
}
#[cfg(windows)]
#[test]
fn junction_and_case_resolve_to_one_identity() -> Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("root");
    let link = dir.path().join("link");
    fs::create_dir(&root)?;
    fs::write(root.join("Data"), "x")?;
    assert!(
        Command::new("cmd")
            .creation_flags(0x08000000)
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&link)
            .arg(&root)
            .status()?
            .success()
    );
    let id = |p: &std::path::Path| FileOpenTarget::pin(p, FileOpenMode::Read)?.descriptor();
    assert_eq!(
        id(&link.join("DATA"))?,
        id(&root.join("Data").canonicalize()?)?
    );
    assert!(
        FileOpenTarget::pin(&link.join("data"), FileOpenMode::Append)?
            .open(&root)
            .is_err()
    );
    Ok(())
}
#[tokio::test]
async fn scoped_file_lease_and_unicode() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let dir = tempfile::tempdir()?;
            let path = dir.path().join("sample file");
            let source = "🌱é\n".repeat(2000);
            fs::write(&path, &source)?;
            let open = format!("open '{}'", path.display());
            let parse = |s: &str| s.parse::<CloudTerrastodonShellExpression>();
            let repo = dir.path().join("checkout");
            fs::create_dir_all(repo.join(".git"))?;
            fs::write(repo.join("example"), "hello")?;
            let store = AgentApprovalStore::new(dir.path().join("config"));
            store.repos().set("local", &repo)?;
            let out = parse(r#"open $(path join $(repo show --name local) "example") | read"#)?
                .prepare(&executor)
                .await?
                .invoke_with_rule_store(&executor, &store)
                .await?;
            assert_eq!(out.peek_facet().unwrap().as_str(), Some("hello"));
            let plan = parse(&open)?.prepare(&executor).await?;
            let request =
                plan.stages()[0].to_decision_request(ExecutionOrigin::Agent, Default::default());
            assert_eq!(request.resources.len(), 1);
            assert!(matches!(
                ShellRuleEngine::with_shipped_built_ins()?
                    .evaluate_at(&request, jiff::Timestamp::now(), executor.cancellation())
                    .await?,
                OperationAuthorizationDecision::Ask(_)
            ));
            let root = dir.path().canonicalize()?;
            let engine = ShellRuleEngine::new(vec![ShellRuleEntry {
                id: "test-files".parse()?,
                expression: format!("permit --read-under '{}'", root.display()).parse()?,
            }]);
            let check = async |request: &OperationAuthorizationDecisionRequest| {
                engine
                    .evaluate_at(request, jiff::Timestamp::now(), executor.cancellation())
                    .await
            };
            assert!(matches!(
                check(&request).await?,
                OperationAuthorizationDecision::Permit(_)
            ));
            let mut sibling = request.clone();
            sibling.resources[0].id = format!(
                "{}-other/file",
                crate::file_path_normalization::identity(&dir.path().canonicalize()?)?.display()
            );
            assert!(matches!(
                check(&sibling).await?,
                OperationAuthorizationDecision::Ask(_)
            ));
            let lease = plan.invoke(&executor).await?;
            let results = ShellToolResults::default();
            let index = results.insert(lease)?;
            assert!(results.get(index)?.live_handle().is_none());
            let mut vars = ShellVariables::default();
            parse(&format!("scope push; $f = {open}; $f | read; scope pop"))?
                .prepare(&executor)
                .await?
                .invoke_with_variables_mut(&executor, &mut vars)
                .await?;
            assert_eq!(vars.depth(), 0);
            for body in [
                format!("$f = {open}; var unset f"),
                format!("scope push; $f = {open}; $f | write --text denied; scope pop"),
            ] {
                let failed = parse(&body)?
                    .prepare(&executor)
                    .await?
                    .invoke_with_variables_mut(&executor, &mut vars)
                    .await
                    .is_err();
                assert_eq!(failed, body.starts_with("scope"));
                assert_eq!(vars.depth(), 0);
                assert!(vars.get("f").is_none());
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                fs::OpenOptions::new()
                    .read(true)
                    .share_mode(0)
                    .open(&path)?;
            }
            let lease = parse(&format!("{open} --mode write"))?
                .invoke(&executor)
                .await?;
            let read = |a: ReadCommand| a.invoke(Some(lease.clone_value()), &executor);
            let hidden = lease
                .clone_value()
                .with_disclosure(DisclosurePolicy::Hidden);
            let output = SubstringCommand {
                start: 1,
                length: Some(1),
            }
            .invoke_with_executor(Some(hidden), &executor)?;
            assert!(output.provenance().has_hidden_content());
            let raw = read(ReadCommand {
                byte_offset: Some(4),
                byte_length: Some(2),
                raw: true,
                ..Default::default()
            })?;
            assert_eq!(raw.peek_facet().unwrap().get::<Vec<u8>>()?, "é".as_bytes());
            for (start, length) in [(0, Some(3)), (1, Some(2)), (5101, None)] {
                let cmd = SubstringCommand { start, length };
                let output = cmd.invoke_with_executor(Some(lease.clone_value()), &executor)?;
                let expected = cmd.invoke(
                    Some(cloud_terrastodon_app::CliOutput::facet(source.clone())),
                    executor.cancellation(),
                )?;
                assert_eq!(
                    output.peek_facet().unwrap().as_str(),
                    expected.peek_facet().unwrap().as_str()
                );
            }
            for a in [
                ReadCommand {
                    line: Some(2),
                    count: Some(1),
                    ..Default::default()
                },
                ReadCommand {
                    char_start: Some(3),
                    char_length: Some(3),
                    no_index_cache: true,
                    ..Default::default()
                },
                ReadCommand {
                    byte_offset: Some(0),
                    byte_length: Some(7),
                    as_utf8: true,
                    ..Default::default()
                },
            ] {
                assert_eq!(read(a)?.peek_facet().unwrap().as_str(), Some("🌱é\n"));
            }
            let write = WriteCommand {
                text: "updated".into(),
                truncate: true,
            };
            write.invoke(Some(lease.clone_value()), &executor)?;
            assert_eq!(
                read(Default::default())?.peek_facet().unwrap().as_str(),
                Some("updated")
            );
            fs::write(&path, "external")?;
            assert_eq!(
                read(Default::default())?.peek_facet().unwrap().as_str(),
                Some("external")
            );
            assert!(
                executor
                    .live_handles()
                    .revoke(lease.live_handle().unwrap().handle_id())
            );
            assert!(read(Default::default()).is_err());
            assert!(
                SubstringCommand {
                    start: 0,
                    length: None
                }
                .invoke_with_executor(Some(lease.clone_value()), &executor)
                .is_err()
            );
            assert!(write.invoke(Some(lease.clone_value()), &executor).is_err());
            let append = parse(&format!("{open} --mode append"))?
                .invoke(&executor)
                .await?;
            assert!(write.invoke(Some(append), &executor).is_err());
            fs::remove_file(&path)?;
            let append = parse(&format!("{open} --mode append"))?
                .invoke(&executor)
                .await?;
            WriteCommand {
                text: "new".into(),
                truncate: false,
            }
            .invoke(Some(append), &executor)?;
            assert_eq!(fs::read_to_string(path)?, "new");
            Ok(())
        })
        .await
}
