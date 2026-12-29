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
use std::path::Path;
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
    let other = dir.path().join("other");
    for mode in [
        FileOpenMode::Read,
        FileOpenMode::Write,
        FileOpenMode::Append,
    ] {
        assert!(FileOpenTarget::pin(&path, mode, dir.path()).is_err());
    }
    let target = FileOpenTarget::pin(&path, FileOpenMode::Write, &other)?;
    assert!(target.open(dir.path()).is_err());
    fs::rename(&path, dir.path().join("old"))?;
    fs::write(&path, "after")?;
    assert!(target.open(&other).is_err());
    assert_eq!(fs::read_to_string(path)?, "after");
    Ok(())
}
#[cfg(any(windows, unix))]
fn link_directory(root: &Path, link: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        assert!(
            Command::new("cmd")
                .creation_flags(0x08000000)
                .args(["/d", "/c", "mklink", "/J"])
                .arg(link)
                .arg(root)
                .status()?
                .success()
        );
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(root, link)?;
    Ok(())
}

#[cfg(any(windows, unix))]
#[tokio::test]
async fn context_import_pins_the_permitted_directory_and_rejects_link_escapes() -> Result<()> {
    use crate::agent_chat::AgentChatContextImportArgs;
    use crate::agent_chat::ChatContextDocument;
    use crate::agent_chat::ChatMessage;
    use cloud_terrastodon_execution::CallerPrincipal;
    use cloud_terrastodon_ollama_types::OllamaMessage;
    use cloud_terrastodon_ollama_types::OllamaMessageRole;

    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().join("config"));
    let chat_id = rules
        .chats()
        .create(
            "local".parse()?,
            "Import".into(),
            String::new(),
            ExecutionOrigin::User,
        )?
        .chat_id;
    let upload = dir.path().join("Upload Folder");
    let outside = dir.path().join("outside");
    let alias = dir.path().join("alias");
    fs::create_dir(&upload)?;
    fs::create_dir(&outside)?;
    link_directory(&upload, &alias)?;
    link_directory(&outside, &upload.join("escape"))?;
    let document = ChatContextDocument {
        source_revision: None,
        messages: vec![ChatMessage::new(
            ExecutionOrigin::User,
            OllamaMessage::new(OllamaMessageRole::User, "Imported message"),
        )],
    };
    let json = facet_json::to_string(&document)?;
    fs::write(upload.join("context.json"), &json)?;
    fs::write(outside.join("context.json"), &json)?;
    assert!(
        format!("permit --read-under '{}'", upload.join("..").display())
            .parse::<ShellRuleExpression>()
            .is_err()
    );
    #[cfg(windows)]
    let alias = dir.path().join("ALIAS");
    let expression = format!(
        "if {{ value true }} {{ permit --read-under '{}' }}",
        alias.display()
    )
    .parse::<ShellRuleExpression>()?;
    rules.enable_shell_rules(vec![expression])?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let import = async |path| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope.clone(),
                )
                .with_caller(CallerPrincipal::AgentChat {
                    chat_id: chat_id.to_string(),
                })
                .with_authorization_policy(Arc::new(rules.load()?.shell_rule_engine()?));
                AgentChatContextImportArgs { chat_id, path }
                    .invoke(&rules, executor.origin(), Some(&executor))
                    .await
            };
            #[cfg(windows)]
            let direct = upload.join("CONTEXT.JSON");
            #[cfg(unix)]
            let direct = upload.join("context.json");
            import(direct).await?;
            let error = import(alias.join("escape").join("context.json"))
                .await
                .expect_err("a link cannot extend a directory grant");
            assert!(
                format!("{error:#}").contains("Missing authorization"),
                "{error:#}"
            );
            // Neither reloading the policy nor evaluating it may transfer
            // the original grant to a new target at the same spelling.
            fs::rename(&upload, dir.path().join("former-upload"))?;
            link_directory(&outside, &upload)?;
            let redirected = import(upload.join("context.json"))
                .await
                .expect_err("a stored grant must not follow a replacement junction");
            assert!(
                format!("{redirected:#}").contains("Missing authorization"),
                "{redirected:#}"
            );
            let snapshot = rules.chats().snapshot(chat_id)?;
            assert_eq!(snapshot.edits.context_drafts.len(), 1);
            assert_eq!(
                snapshot.edits.context_drafts[0].messages[0].message.content,
                "Imported message"
            );
            eyre::Ok(())
        })
        .await
}

#[cfg(windows)]
#[test]
fn junction_and_case_resolve_to_one_identity() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("root");
    let link = dir.path().join("link");
    fs::create_dir(&root)?;
    fs::write(root.join("Data"), "x")?;
    link_directory(&root, &link)?;
    let store = dir.path().join("store");
    let id = |p: &Path| FileOpenTarget::pin(p, FileOpenMode::Read, &store)?.descriptor();
    assert_eq!(
        id(&link.join("DATA"))?,
        id(&root.join("Data").canonicalize()?)?
    );
    assert!(FileOpenTarget::pin(&link.join("data"), FileOpenMode::Append, &root).is_err());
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
                revision: None,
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
            assert!(executor.revoke_owned_handle(lease.live_handle().unwrap().handle_id()));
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

#[tokio::test]
async fn create_new_refuses_existing_files_and_prevents_toctou_clobber() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let dir = tempfile::tempdir()?;
            let store = dir.path().join("config");
            let new_file = dir.path().join("fresh.txt");

            let created = format!(
                "open --mode create-new '{}' | write --text 'hello'",
                new_file.display()
            )
            .parse::<CloudTerrastodonShellExpression>()?
            .prepare(&executor)
            .await?
            .invoke(&executor)
            .await?;
            assert_eq!(created.peek_facet().unwrap().get::<usize>()?, &5);
            assert_eq!(fs::read_to_string(&new_file)?, "hello");

            // Pinning an existing file in create-new mode must fail immediately.
            let existing_err = FileOpenTarget::pin(&new_file, FileOpenMode::CreateNew, &store)
                .err()
                .expect("create-new must reject existing file");
            assert!(
                format!("{existing_err:#}")
                    .contains("Refusing to overwrite existing file in create-new mode"),
                "{existing_err:#}"
            );

            // Pinning before a concurrent creator writes the file must still fail atomically on open().
            let raced = dir.path().join("raced.txt");
            let pinned = FileOpenTarget::pin(&raced, FileOpenMode::CreateNew, &store)?;
            fs::write(&raced, "do not clobber")?;
            assert!(
                pinned.open(&store).is_err(),
                "atomic CREATE_NEW must fail if the file appears after pinning"
            );
            assert_eq!(fs::read_to_string(&raced)?, "do not clobber");

            // Protected config store remains inaccessible in create-new mode too.
            fs::create_dir_all(&store)?;
            assert!(
                FileOpenTarget::pin(&store.join("new.txt"), FileOpenMode::CreateNew, &store)
                    .is_err()
            );
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn permit_create_new_under_and_name_prefix_scopes_end_to_end() -> Result<()> {
    use cloud_terrastodon_execution::CallerPrincipal;
    use cloud_terrastodon_execution::ResourceCapabilityRight as Right;

    let dir = tempfile::tempdir()?;
    let store = AgentApprovalStore::new(dir.path().join("config"));
    let out = dir.path().join("output");
    let other = dir.path().join("other");
    let nested = out.join("cttranscript");
    fs::create_dir_all(&nested)?;
    fs::create_dir_all(&other)?;
    #[cfg(any(windows, unix))]
    {
        link_directory(&other, &out.join("escape"))?;
    }

    let rule_source = format!(
        "if {{ $request | is Execution }} {{ permit --create-new-under '{}' --name-prefix \"cttranscript\" }}",
        out.display()
    );
    let rule: ShellRuleExpression = rule_source.parse()?;
    store.enable_shell_rules(vec![rule])?;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let engine: Arc<dyn cloud_terrastodon_execution::OperationAuthorizationPolicy> =
                Arc::new(store.load()?.shell_rule_engine()?);
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_caller(CallerPrincipal::AnonymousAgent)
            .with_authorization_policy(Arc::clone(&engine));

            let prepare_in_store = async |source: &str, exec: &CloudTerrastodonExecutor| {
                source
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_in(
                        exec,
                        None,
                        None,
                        None,
                        CloudTerrastodonShellContext::agent_chat(false, true),
                        &store,
                    )
                    .await
            };

            // Preflight permits BOTH open --mode create-new and piped write on matching prefix.
            let target_a = out.join("cttranscript-a.txt");
            let pipeline = format!(
                "open --mode create-new '{}' | write --text 'ok'",
                target_a.display()
            );
            let preflight = SafetyPreflightArgs {
                expression: pipeline.clone(),
            }
            .invoke(&executor, None, &store)
            .await?;
            let report = preflight
                .peek_facet()
                .unwrap()
                .get::<SafetyPreflightReport>()?;
            assert_eq!(report.stages.len(), 2);
            assert!(
                report
                    .stages
                    .iter()
                    .all(|stage| stage.decision == "Permit"),
                "expected both create-new open and piped write to permit in preflight: {report:#?}"
            );

            // End-to-end execution succeeds and writes the file.
            let written = prepare_in_store(&pipeline, &executor)
                .await?
                .invoke_with_rule_store(&executor, &store)
                .await?;
            assert_eq!(written.peek_facet().unwrap().get::<usize>()?, &2);
            assert_eq!(fs::read_to_string(&target_a)?, "ok");

            // Also verify AgentChat caller permits Stage 1 + Stage 2 end-to-end.
            let chat_executor = executor.clone().with_caller(CallerPrincipal::AgentChat {
                chat_id: "chat-1".to_owned(),
            });
            let target_b = out.join("cttranscript-b.txt");
            prepare_in_store(
                &format!(
                    "open --mode create-new '{}' | write --text 'chat-ok'",
                    target_b.display()
                ),
                &chat_executor,
            )
            .await?
            .invoke_with_rule_store(&chat_executor, &store)
            .await?;
            assert_eq!(fs::read_to_string(&target_b)?, "chat-ok");

            // Trying to create-new an existing file fails before overwrite.
            let existing =
                prepare_in_store(&format!("open --mode create-new '{}'", target_a.display()), &executor)
                    .await;
            assert!(existing.is_err());

            // Non-create-new modes, wrong prefixes, traversal, nested wrong filename,
            // outside dir, and junction escapes must all abstain (-> Ask).
            let mut blocked_cases = vec![
                format!("open --mode write '{}'", out.join("cttranscript-w.txt").display()),
                format!("open --mode append '{}'", out.join("cttranscript-ap.txt").display()),
                format!("open --mode read '{}'", target_a.display()),
                format!("open --mode create-new '{}'", out.join("other.txt").display()),
                format!(
                    "open --mode create-new '{}'",
                    nested.join("..").join("other.txt").display()
                ),
                format!(
                    "open --mode create-new '{}'",
                    nested.join("sub.txt").display()
                ),
                format!(
                    "open --mode create-new '{}'",
                    other.join("cttranscript-out.txt").display()
                ),
            ];
            #[cfg(any(windows, unix))]
            blocked_cases.push(format!(
                "open --mode create-new '{}'",
                out.join("escape").join("cttranscript-esc.txt").display()
            ));

            for source in blocked_cases {
                let report = SafetyPreflightArgs {
                    expression: source.clone(),
                }
                .invoke(&executor, None, &store)
                .await?;
                let report = report
                    .peek_facet()
                    .unwrap()
                    .get::<SafetyPreflightReport>()?;
                assert_eq!(
                    report.stages[0].decision, "Ask",
                    "expected abstain/ask for `{source}`, got: {report:#?}"
                );
            }

            // Verify lease descriptor preserves CreateNew right on Stage 1.
            let target_c = out.join("cttranscript-c.txt");
            let stage_one = prepare_in_store(
                &format!("open --mode create-new '{}'", target_c.display()),
                &executor,
            )
            .await?
            .invoke_with_rule_store(&executor, &store)
            .await?;
            let handle = stage_one.live_handle().expect("expected leased handle");
            assert!(handle.descriptor().rights.contains(&Right::CreateNew));

            // Verify `is --starts-with` / `is --ends-with` inside rules as well.
            let prefix_rule_engine = ShellRuleEngine::new(vec![ShellRuleEntry {
                revision: None,
                id: "match-open-prefix".parse()?,
                expression: format!(
                    r#"if {{ $request | is Execution }} {{ if {{ $request.operation | is --starts-with "cloud_terrastodon_shell::" }} {{ if {{ $request.operation | is --ends-with "OpenCommand" }} {{ permit --read-under '{}' }} }} }}"#,
                    out.display()
                )
                .parse()?,
            }]);
            let plan = format!("open '{}'", target_a.display())
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare(&CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    executor.cancellation().clone(),
                ))
                .await?;
            let req =
                plan.stages()[0].to_decision_request(ExecutionOrigin::Agent, Default::default());
            assert!(matches!(
                prefix_rule_engine
                    .evaluate_at(&req, jiff::Timestamp::now(), executor.cancellation())
                    .await?,
                OperationAuthorizationDecision::Permit(_)
            ));

            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn files_list_respects_filters_recursion_protection_and_read_under() -> Result<()> {
    use cloud_terrastodon_execution::CallerPrincipal;

    let dir = tempfile::tempdir()?;
    let store = AgentApprovalStore::new(dir.path().join("config"));
    let media = dir.path().join("media");
    let sub = media.join("nested");
    let outside = dir.path().join("outside");
    fs::create_dir_all(&sub)?;
    fs::create_dir_all(&outside)?;
    fs::write(media.join("clip.mp4"), "1234")?;
    fs::write(media.join("CLIP2.MP4"), "123456")?;
    fs::write(media.join("notes.txt"), "hello")?;
    fs::write(sub.join("deep.mp4"), "deep")?;
    fs::write(sub.join("readme.md"), "doc")?;
    fs::write(outside.join("secret.mp4"), "nope")?;
    #[cfg(any(windows, unix))]
    {
        link_directory(&outside, &media.join("escape"))?;
    }

    let repo = dir.path().join("checkout");
    fs::create_dir_all(repo.join(".git"))?;
    fs::write(repo.join("Cargo.toml"), "[package]")?;
    store.repos().set("local", &repo)?;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let human = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope.clone(),
            );

            // Non-recursive list returns immediate files and subdir, never escaping via links.
            let flat_out = format!("files list '{}'", media.display())
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare_notebook_with_variables_in(&human, None, false, &store)
                .await?
                .invoke_with_rule_store(&human, &store)
                .await?;
            let flat = flat_out.peek_facet().unwrap().get::<Vec<FileListEntry>>()?;
            let flat_names: Vec<&str> = flat.iter().map(|entry| entry.name.as_str()).collect();
            assert!(flat_names.contains(&"clip.mp4"), "{flat_names:?}");
            assert!(flat_names.contains(&"CLIP2.MP4"), "{flat_names:?}");
            assert!(flat_names.contains(&"notes.txt"), "{flat_names:?}");
            assert!(flat_names.contains(&"nested"), "{flat_names:?}");
            assert!(!flat_names.contains(&"deep.mp4"), "{flat_names:?}");
            assert!(!flat_names.contains(&"escape"), "{flat_names:?}");
            assert!(!flat_names.contains(&"secret.mp4"), "{flat_names:?}");

            // Extension filter works with or without leading dot and matches case-insensitively.
            for flag in ["mp4", ".mp4"] {
                let filtered = format!("files list '{}' --extension {flag}", media.display())
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables_in(&human, None, false, &store)
                    .await?
                    .invoke_with_rule_store(&human, &store)
                    .await?;
                let rows = filtered.peek_facet().unwrap().get::<Vec<FileListEntry>>()?;
                let names: Vec<&str> = rows.iter().map(|entry| entry.name.as_str()).collect();
                assert_eq!(rows.len(), 2, "{names:?}");
                assert!(names.contains(&"clip.mp4"));
                assert!(names.contains(&"CLIP2.MP4"));
                assert!(rows.iter().all(|entry| !entry.is_dir));
            }

            // Recursive list descends into real subdirs without following links outside root.
            let recursive_out =
                format!("files list '{}' --recursive --extension mp4", media.display())
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables_in(&human, None, false, &store)
                    .await?
                    .invoke_with_rule_store(&human, &store)
                    .await?;
            let recursive = recursive_out
                .peek_facet()
                .unwrap()
                .get::<Vec<FileListEntry>>()?;
            let rec_names: Vec<&str> = recursive.iter().map(|entry| entry.name.as_str()).collect();
            assert_eq!(recursive.len(), 3, "{rec_names:?}");
            assert!(rec_names.contains(&"deep.mp4"));
            assert!(!rec_names.contains(&"secret.mp4"));

            // Path substitution $(repo show ...) works with `files list`.
            let repo_out = "files list $(repo show --name local)"
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare_notebook_with_variables_in(&human, None, false, &store)
                .await?
                .invoke_with_rule_store(&human, &store)
                .await?;
            let repo_entries = repo_out.peek_facet().unwrap().get::<Vec<FileListEntry>>()?;
            assert!(
                repo_entries.iter().any(|entry| entry.name == "Cargo.toml"),
                "{repo_entries:?}"
            );

            // Listing the CT approval store directory is forbidden.
            assert!(
                format!("files list '{}'", store.directory().display())
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables_in(&human, None, false, &store)
                    .await
                    .is_err()
            );

            // Agent authorization via `permit --read-under <DIR>` permits `files list <DIR>`
            // and subdirectories, rejects outside directories, and rejects `--name-prefix` rules
            // for whole-directory listing.
            store.enable_shell_rules(vec![
                format!(
                    "if {{ $request | is Execution }} {{ permit --read-under '{}' }}",
                    media.display()
                )
                .parse()?,
            ])?;
            let agent = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope.clone(),
            )
            .with_caller(CallerPrincipal::AnonymousAgent)
            .with_authorization_policy(Arc::new(store.load()?.shell_rule_engine()?));

            let permitted = format!("files list '{}'", media.display())
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare_in(
                    &agent,
                    None,
                    None,
                    None,
                    CloudTerrastodonShellContext::agent_chat(false, true),
                    &store,
                )
                .await?
                .invoke_with_rule_store(&agent, &store)
                .await?;
            assert!(
                !permitted
                    .peek_facet()
                    .unwrap()
                    .get::<Vec<FileListEntry>>()?
                    .is_empty()
            );

            let outside_report = SafetyPreflightArgs {
                expression: format!("files list '{}'", outside.display()),
            }
            .invoke(&agent, None, &store)
            .await?;
            assert_eq!(
                outside_report
                    .peek_facet()
                    .unwrap()
                    .get::<SafetyPreflightReport>()?
                    .stages[0]
                    .decision,
                "Ask"
            );

            let prefix_engine = Arc::new(ShellRuleEngine::new(vec![ShellRuleEntry {
                revision: None,
                id: "read-prefix-only".parse()?,
                expression: format!(
                    "if {{ $request | is Execution }} {{ permit --read-under '{}' --name-prefix \"clip\" }}",
                    media.display()
                )
                .parse()?,
            }]));
            let prefix_agent = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_caller(CallerPrincipal::AnonymousAgent)
            .with_authorization_policy(prefix_engine);
            let dir_report = SafetyPreflightArgs {
                expression: format!("files list '{}'", media.display()),
            }
            .invoke(&prefix_agent, None, &store)
            .await?;
            assert_eq!(
                dir_report
                    .peek_facet()
                    .unwrap()
                    .get::<SafetyPreflightReport>()?
                    .stages[0]
                    .decision,
                "Ask"
            );
            let file_report = SafetyPreflightArgs {
                expression: format!("open '{}'", media.join("clip.mp4").display()),
            }
            .invoke(&prefix_agent, None, &store)
            .await?;
            assert_eq!(
                file_report
                    .peek_facet()
                    .unwrap()
                    .get::<SafetyPreflightReport>()?
                    .stages[0]
                    .decision,
                "Permit"
            );
            let other_file_report = SafetyPreflightArgs {
                expression: format!("open '{}'", media.join("notes.txt").display()),
            }
            .invoke(&prefix_agent, None, &store)
            .await?;
            assert_eq!(
                other_file_report
                    .peek_facet()
                    .unwrap()
                    .get::<SafetyPreflightReport>()?
                    .stages[0]
                    .decision,
                "Ask"
            );

            // Tutor files documents the new capabilities.
            let tutor = TutorCommand {
                topic: TutorTopic::Files,
            }
            .invoke();
            let text = tutor.peek_facet().unwrap().get::<String>()?;
            for needle in [
                "files list",
                "--mode create-new",
                "--create-new-under",
                "--name-prefix",
            ] {
                assert!(text.contains(needle), "missing {needle:?} in tutor files: {text}");
            }

            eyre::Ok(())
        })
        .await
}
