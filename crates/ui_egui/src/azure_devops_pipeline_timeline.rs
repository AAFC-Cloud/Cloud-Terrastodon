use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimeline;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimelineRecord;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimelineRecordId;
use std::collections::HashMap;
use std::sync::Arc;

/// Indexes the service's flat, potentially out-of-order records for the run tree.
#[derive(Debug)]
pub(crate) struct AzureDevOpsPipelineTimeline {
    timeline: Arc<AzureDevOpsBuildTimeline>,
    by_id: HashMap<AzureDevOpsBuildTimelineRecordId, usize>,
    children: HashMap<Option<AzureDevOpsBuildTimelineRecordId>, Vec<usize>>,
}

impl AzureDevOpsPipelineTimeline {
    pub fn new(timeline: Arc<AzureDevOpsBuildTimeline>) -> Self {
        let mut by_id = HashMap::new();
        for (index, record) in timeline.records.iter().enumerate() {
            by_id.entry(record.id).or_insert(index);
        }

        let mut children: HashMap<_, Vec<_>> = HashMap::new();
        for (index, record) in timeline.records.iter().enumerate() {
            if by_id.get(&record.id) != Some(&index) {
                continue;
            }
            let parent = record
                .parent_id
                .filter(|parent| *parent != record.id && by_id.contains_key(parent));
            children.entry(parent).or_default().push(index);
        }
        for children in children.values_mut() {
            children
                .sort_by_key(|&index| (timeline.records[index].order.unwrap_or(i32::MAX), index));
        }
        Self {
            timeline,
            by_id,
            children,
        }
    }

    pub fn record(
        &self,
        id: AzureDevOpsBuildTimelineRecordId,
    ) -> Option<&AzureDevOpsBuildTimelineRecord> {
        self.by_id
            .get(&id)
            .map(|&index| &self.timeline.records[index])
    }

    pub fn children(
        &self,
        parent: Option<AzureDevOpsBuildTimelineRecordId>,
    ) -> impl ExactSizeIterator<Item = &AzureDevOpsBuildTimelineRecord> {
        self.children
            .get(&parent)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|&index| &self.timeline.records[index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_run_outline_links_out_of_order_children_and_preserves_orphans() -> eyre::Result<()>
    {
        let timeline = facet_json::from_str(
            r#"{
                "id": "00000000-0000-0000-0000-000000000001",
                "records": [
                    {"id":"00000000-0000-0000-0000-000000000005","parentId":"00000000-0000-0000-0000-000000000003","name":"Finish","type":"Task","state":"completed","order":2},
                    {"id":"00000000-0000-0000-0000-000000000002","name":"Deploy","type":"Stage","state":"completed","order":0},
                    {"id":"00000000-0000-0000-0000-000000000004","parentId":"00000000-0000-0000-0000-000000000003","name":"Start","type":"Task","state":"completed","order":1},
                    {"id":"00000000-0000-0000-0000-000000000003","parentId":"00000000-0000-0000-0000-000000000002","name":"Example","type":"Job","state":"completed"},
                    {"id":"00000000-0000-0000-0000-000000000006","parentId":"00000000-0000-0000-0000-000000000007","name":"Detached","type":"Job","state":"pending"}
                ]
            }"#,
        )?;
        let timeline = AzureDevOpsPipelineTimeline::new(Arc::new(timeline));
        let roots: Vec<_> = timeline.children(None).collect();
        assert_eq!(
            roots
                .iter()
                .map(|record| record.name.as_str())
                .collect::<Vec<_>>(),
            ["Deploy", "Detached"]
        );
        let job = timeline.children(Some(roots[0].id)).next().unwrap();
        assert_eq!(job.name, "Example");
        assert_eq!(
            timeline
                .children(Some(job.id))
                .map(|record| record.name.as_str())
                .collect::<Vec<_>>(),
            ["Start", "Finish"]
        );
        Ok(())
    }
}
