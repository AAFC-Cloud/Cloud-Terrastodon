use crate::scope_cost::cost_grouping_bucket::CostGroupingBucket;
use crate::scope_cost::cost_period_key::CostPeriodKey;

/// Cache key identifying a loaded Cost Management usage query for a scope.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(crate) struct CostAnalysisQueryKey {
    pub period: CostPeriodKey,
    pub grouping_bucket: CostGroupingBucket,
}
