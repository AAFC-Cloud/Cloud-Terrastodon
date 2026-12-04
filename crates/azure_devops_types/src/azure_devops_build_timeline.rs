use crate::AzureDevOpsBuildTimelineId;
use crate::AzureDevOpsBuildTimelineRecord;
use crate::AzureDevOpsReferenceLinkUrl;
use arbitrary::Arbitrary;
use facet::Facet;
use jiff::Timestamp;
use uuid::Uuid;

/// A build timeline with records linked by their parent IDs.
/// [Azure DevOps Timeline API 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/timeline/get?view=azure-devops-rest-7.1#timeline)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBuildTimeline {
    pub id: AzureDevOpsBuildTimelineId,
    pub change_id: Option<i32>,
    pub last_changed_by: Option<Uuid>,
    pub last_changed_on: Option<Timestamp>,
    pub records: Vec<AzureDevOpsBuildTimelineRecord>,
    pub url: Option<AzureDevOpsReferenceLinkUrl>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildTimeline);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildTimeline);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AzureDevOpsBuildLogId;
    use crate::AzureDevOpsBuildTimelineIssueType;
    use crate::AzureDevOpsBuildTimelineResult;

    #[test]
    fn decodes_timeline_hierarchy_with_optional_logs_and_pending_work() -> eyre::Result<()> {
        let timeline: AzureDevOpsBuildTimeline = facet_json::from_str(
            r#"{
                "id":"9f5ea2d7-79ac-43cb-8720-4469df610a3b",
                "changeId":4,
                "records":[
                    {"id":"e94c5215-da54-441c-83c1-89be76fb8107","type":"Stage",
                     "name":"Validate","state":"inProgress","attempt":1,"refName":"validate",
                     "lastModified":"0001-01-01T00:00:00"},
                    {"id":"a9216270-a053-427d-9dcc-396bfa6cb625",
                     "parentId":"e94c5215-da54-441c-83c1-89be76fb8107",
                     "type":"Job","name":"Compile","state":"completed",
                     "result":"succeededWithIssues","order":1,"warningCount":1,
                     "lastModified":"2026-01-02T03:04:05Z",
                     "issues":[{"type":"warning","message":"Synthetic warning",
                                "data":{"code":"example"}}]},
                    {"id":"da07ef92-d0f3-4cf5-8f93-102f562713b9",
                     "parentId":"a9216270-a053-427d-9dcc-396bfa6cb625",
                     "type":"Task","name":"Compile example","state":"completed",
                     "result":"succeeded","log":{"id":12,"type":null}},
                    {"id":"07a4da65-48cc-4eab-81de-93e7ab0062be",
                     "parentId":"e94c5215-da54-441c-83c1-89be76fb8107",
                     "type":"Job","name":"Inspect","state":"pending","result":null,"log":null}
                ]
            }"#,
        )?;

        let [stage, job, task, pending] = timeline.records.as_slice() else {
            panic!("expected the four timeline records");
        };
        assert_eq!(job.parent_id, Some(stage.id));
        assert_eq!(task.parent_id, Some(job.id));
        assert_eq!(stage.last_modified, None);
        assert_eq!(job.last_modified, Some("2026-01-02T03:04:05Z".parse()?));
        assert_eq!(
            job.result,
            Some(AzureDevOpsBuildTimelineResult::SucceededWithIssues)
        );
        assert_eq!(
            job.issues.as_ref().unwrap()[0].r#type,
            AzureDevOpsBuildTimelineIssueType::Warning,
        );
        assert_eq!(
            task.log.as_ref().unwrap().id,
            AzureDevOpsBuildLogId::new(12)
        );
        assert_eq!(pending.result, None);
        assert_eq!(pending.log, None);
        Ok(())
    }
}
